//! # Chipone CO5300 command-level model
//!
//! A model of the CO5300 that executes commands and keeps a frame memory, used in two
//! places:
//!
//! - behind fake `embedded-hal` buses ([`FakeSpi`], [`FakeDc`], [`FakeReset`],
//!   [`FakeDelay`]) in host tests of the `co5300` driver, and
//! - wrapped into a [Wokwi](https://wokwi.com) custom chip with a frame buffer
//!   (`sim/wokwi-chip`).
//!
//! The model implements, following the datasheet V0.01:
//!
//! - both SPI framings: 4-wire SPI with the `D/CX` pin (command byte low, data high;
//!   section 4.2) and single-line SPI with the `02h` instruction and the
//!   `{00h, CMD, 00h}` address (section 5.2.2), selected with [`Protocol`];
//! - the frame memory: `CASET`/`RASET` windows with their alignment rule (sections 7.5.21,
//!   7.5.22), `RAMWR` from the window origin and `RAMWRC` continuing (7.5.23, 7.5.33), and
//!   the RGB565, RGB666 and RGB888 pixel formats of `COLMOD` (7.5.32, 5.2.2);
//! - `MADCTL` mirroring and BGR order (7.5.29);
//! - the display state: sleep, display on/off, all pixels on/off, inversion, idle mode,
//!   deep standby, and the brightness, ACL, HBM, SRE and tearing effect settings;
//! - reset by the `RESX` pin (at least 10 µs low) or `SWRESET`, restoring the defaults;
//! - the datasheet's waits, reported as [`Violation`]s: 5 ms after reset, `SWRESET`,
//!   `SLPIN` and `SLPOUT`; 120 ms from reset to `SLPOUT`; 60 ms from `SLPOUT` to `DISPON`;
//!   120 ms from `SLPOUT` to `SLPIN`.
//!
//! ## Not modelled
//!
//! Reads, the manufacturer command pages and their passwords, partial mode, the tearing
//! effect signal itself, the packed pixel formats (RGB111, RGB332, gray), the Dual and Quad
//! SPI modes, and MIPI-DSI.
//!
//! ## Assumptions
//!
//! The datasheet leaves these points open; the model behaves as follows:
//!
//! - The panel shows frame memory column `c` and row `r` at `(c, r)`; with `MX` or `MY` set
//!   it shows them at `width - 1 - c` or `height - 1 - r`. Writes outside the panel are
//!   dropped.
//! - A memory write that runs past the end of the window wraps to the window origin.
//! - Brightness does not change the [`visible_pixel`](Co5300Model::visible_pixel) colors.
//! - Idle mode shows each channel's MSB as full or no intensity.
//! - In 4-wire mode, `CSX` may go high between a command and its parameters.
//! - A `RESX` pulse shorter than 10 µs does not reset the chip (the datasheet rejects
//!   pulses below 5 µs and calls 5–10 µs "reset start").
//! - Unknown commands (including the manufacturer pages) are accepted and ignored.

#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

mod bus;
mod pixel;
mod state;

pub use bus::{FakeDc, FakeDelay, FakeReset, FakeSpi};

use alloc::vec;
use alloc::vec::Vec;
use co5300_commands::{
    AclControl, AddressRange, Colmod, ColorEnhance, CtrlDisplay, Madctl, Opcode, QspiInstruction,
    TearingEffectOn,
};
use state::State;

/// One millisecond in nanoseconds.
#[cfg(test)]
const MS: u64 = 1_000_000;

/// The wait after a reset, `SWRESET`, `SLPIN` or `SLPOUT` before the next command (5 ms).
const COMMAND_WAIT_NS: u64 = 5_000_000;

/// The wait from a reset to `SLPOUT`, and from `SLPOUT` to `SLPIN` (120 ms).
const LONG_WAIT_NS: u64 = 120_000_000;

/// The wait from `SLPOUT` to `DISPON` (60 ms).
const DISPLAY_ON_WAIT_NS: u64 = 60_000_000;

/// The shortest `RESX` low pulse that resets the chip (10 µs).
const RESET_PULSE_NS: u64 = 10_000;

/// The shortest `RESX` low pulse that leaves deep standby (3 ms, section 7.5.37).
const DEEP_STANDBY_PULSE_NS: u64 = 3_000_000;

/// The SPI framing the model decodes.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Protocol {
    /// 4-wire SPI: the `D/CX` pin separates the command byte (low) from data (high).
    DcPin,
    /// Single-line SPI: each transfer is `02h`, `{00h, CMD, 00h}`, then data.
    Framed,
}

/// A rule of the datasheet the host broke.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A command arrived before the wait after a reset, `SWRESET`, `SLPIN` or `SLPOUT`.
    TooSoon {
        /// The command code.
        command: u8,
    },
    /// `SLPOUT` arrived within 120 ms of a reset.
    SleepOutAfterReset,
    /// `DISPON` arrived within 60 ms of `SLPOUT`.
    DisplayOnAfterSleepOut,
    /// `SLPIN` arrived within 120 ms of `SLPOUT`.
    SleepInAfterSleepOut,
    /// A `CASET` or `RASET` range that breaks the alignment rule.
    InvalidWindow {
        /// The command code.
        command: u8,
        /// The range.
        range: AddressRange,
    },
    /// A command with fewer parameter bytes than it needs.
    MissingParameters {
        /// The command code.
        command: u8,
    },
    /// A framed transfer with an unknown instruction or a malformed address.
    InvalidFrame,
    /// Pixel data in a format the model does not decode.
    UnsupportedFormat,
}

/// A rectangle of panel pixels, inclusive.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Region {
    /// The first column.
    pub x0: u16,
    /// The first row.
    pub y0: u16,
    /// The last column.
    pub x1: u16,
    /// The last row.
    pub y1: u16,
}

impl Region {
    /// A region of the single pixel `(x, y)`.
    fn pixel(x: u16, y: u16) -> Self {
        Self {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        }
    }

    /// Grows the region to contain `(x, y)`.
    fn include(&mut self, x: u16, y: u16) {
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }
}

/// A command-level model of the CO5300 with its frame memory.
#[derive(Debug, Clone)]
pub struct Co5300Model {
    /// The panel width in pixels.
    width: u16,
    /// The panel height in pixels.
    height: u16,
    /// The frame memory as `0x00RRGGBB`, one entry per panel pixel.
    memory: Vec<u32>,
    /// The settings a reset restores.
    state: State,

    /// The SPI framing.
    protocol: Protocol,
    /// The level of the `D/CX` pin.
    dc: bool,
    /// The current command and its parameter bytes so far.
    command: Option<u8>,
    /// The parameter bytes of the current command so far.
    params: Vec<u8>,
    /// The bytes of a framed transfer's header seen so far.
    header: Vec<u8>,
    /// The write position, in frame memory columns and rows.
    cursor: (u16, u16),
    /// The bytes of an incomplete pixel.
    pending: Vec<u8>,

    /// The model time in nanoseconds.
    now_ns: u64,
    /// When `RESX` went low, while it is low.
    reset_low_since: Option<u64>,
    /// No command before this time.
    busy_until: u64,
    /// No `SLPOUT` before this time.
    sleep_out_from: u64,
    /// No `DISPON` before this time.
    display_on_from: u64,
    /// No `SLPIN` before this time.
    sleep_in_from: u64,

    /// The command codes received so far.
    log: Vec<u8>,
    /// The datasheet rules broken so far.
    violations: Vec<Violation>,
    /// The panel area whose visible pixels changed since the last [`Co5300Model::take_dirty`].
    dirty: Option<Region>,
}

impl Co5300Model {
    /// Creates a model of a `width` × `height` panel, freshly powered on and reset, with
    /// the 4-wire SPI protocol.
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            // u16 x u16 < 2^32, so this never saturates where `usize` has 32 bits or more.
            memory: vec![0; usize::from(width).saturating_mul(usize::from(height))],
            state: State::default(),
            protocol: Protocol::DcPin,
            dc: true,
            command: None,
            params: Vec::new(),
            header: Vec::new(),
            cursor: (0, 0),
            pending: Vec::new(),
            now_ns: 0,
            reset_low_since: None,
            // Created as if `RESX` was just released (section 6.6, note 5).
            busy_until: COMMAND_WAIT_NS,
            sleep_out_from: LONG_WAIT_NS,
            display_on_from: 0,
            sleep_in_from: 0,
            log: Vec::new(),
            violations: Vec::new(),
            dirty: None,
        }
    }

    /// Selects the SPI framing.
    #[must_use]
    pub fn with_protocol(mut self, protocol: Protocol) -> Self {
        self.protocol = protocol;
        self
    }

    /// The panel width in pixels.
    #[must_use]
    pub fn width(&self) -> u16 {
        self.width
    }

    /// The panel height in pixels.
    #[must_use]
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Restores the defaults, as `SWRESET` or a `RESX` pulse does. The frame memory keeps
    /// its contents.
    pub fn reset(&mut self) {
        self.state = State::default();
        self.command = None;
        self.params.clear();
        self.pending.clear();
        self.busy_until = self.now_ns.saturating_add(COMMAND_WAIT_NS);
        self.sleep_out_from = self.now_ns.saturating_add(LONG_WAIT_NS);
        self.mark_all_dirty();
    }

    /// Sets the level of the active-low `RESX` pin.
    pub fn set_reset_pin(&mut self, high: bool) {
        match (high, self.reset_low_since) {
            (false, None) => self.reset_low_since = Some(self.now_ns),
            (true, Some(since)) => {
                self.reset_low_since = None;
                let low_ns = self.now_ns.saturating_sub(since);
                let needed = if self.state.deep_standby {
                    DEEP_STANDBY_PULSE_NS
                } else {
                    RESET_PULSE_NS
                };

                if low_ns >= needed {
                    self.reset();
                }
            }
            _ => {}
        }
    }

    /// Sets the level of the `D/CX` pin: low selects a command, high data.
    pub fn set_dc_pin(&mut self, high: bool) {
        self.dc = high;
    }

    /// Advances the model's time. The time saturates at `u64::MAX` nanoseconds.
    pub fn advance_ns(&mut self, ns: u64) {
        self.now_ns = self.now_ns.saturating_add(ns);
    }

    /// The command codes received so far, in order.
    #[must_use]
    pub fn commands(&self) -> &[u8] {
        &self.log
    }

    /// The datasheet rules broken so far.
    #[must_use]
    pub fn violations(&self) -> &[Violation] {
        &self.violations
    }

    /// Clears the [`commands`](Self::commands) and [`violations`](Self::violations) logs,
    /// so a long-running host that never reads them keeps a flat memory footprint.
    pub fn clear_log(&mut self) {
        self.log.clear();
        self.violations.clear();
    }

    /// The pixel in frame memory at panel position `(x, y)`, as `0x00RRGGBB`; `0` outside
    /// the panel.
    #[must_use]
    pub fn pixel(&self, x: u16, y: u16) -> u32 {
        self.index(x, y)
            .and_then(|i| self.memory.get(i))
            .copied()
            .unwrap_or_default()
    }

    /// The color the panel shows at `(x, y)`, as `0x00RRGGBB`: black while asleep, off or
    /// in deep standby, then all-pixels mode, inversion and idle mode applied.
    #[must_use]
    pub fn visible_pixel(&self, x: u16, y: u16) -> u32 {
        let s = &self.state;

        if s.sleeping || !s.display_on || s.deep_standby {
            return 0;
        }

        match s.all_pixels {
            Some(true) => return 0xFF_FF_FF,
            Some(false) => return 0,
            None => {}
        }

        let mut color = self.pixel(x, y);

        if s.inverted {
            color = !color & 0xFF_FF_FF;
        }

        if s.idle {
            color = pixel::idle(color);
        }

        color
    }

    /// Returns and clears the panel area whose visible pixels changed.
    pub fn take_dirty(&mut self) -> Option<Region> {
        self.dirty.take()
    }

    /// Whether the chip is in Sleep In mode.
    #[must_use]
    pub fn is_sleeping(&self) -> bool {
        self.state.sleeping
    }

    /// Whether the display is on (`DISPON`).
    #[must_use]
    pub fn is_display_on(&self) -> bool {
        self.state.display_on
    }

    /// Whether Idle mode is on.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.state.idle
    }

    /// Whether the chip is in deep standby.
    #[must_use]
    pub fn is_deep_standby(&self) -> bool {
        self.state.deep_standby
    }

    /// The `COLMOD` setting.
    #[must_use]
    pub fn colmod(&self) -> Colmod {
        self.state.colmod
    }

    /// The `MADCTL` setting.
    #[must_use]
    pub fn madctl(&self) -> Madctl {
        self.state.madctl
    }

    /// The display brightness (`WRDISBV`).
    #[must_use]
    pub fn brightness(&self) -> u8 {
        self.state.brightness.dbv()
    }

    /// The brightness control (`WRCTRLD`).
    #[must_use]
    pub fn ctrl_display(&self) -> CtrlDisplay {
        self.state.ctrl_display
    }

    /// The ACL setting.
    #[must_use]
    pub fn acl(&self) -> AclControl {
        self.state.acl
    }

    /// The sunlight readable enhancement setting.
    #[must_use]
    pub fn color_enhance(&self) -> ColorEnhance {
        self.state.enhance
    }

    /// The HBM brightness and whether HBM mode is on.
    #[must_use]
    pub fn hbm(&self) -> (u8, bool) {
        (self.state.hbm_brightness.dbv(), self.state.hbm.hbm_en())
    }

    /// The tearing effect output setting, `None` when off, and the scan line.
    #[must_use]
    pub fn tearing_effect(&self) -> (Option<TearingEffectOn>, u16) {
        (self.state.tearing_effect, self.state.tear_scanline)
    }

    /// Whether SPI writes to the frame memory are enabled (`SetSPIMode`, C4h).
    #[must_use]
    pub fn spi_ram_write(&self) -> bool {
        self.state.spi_mode.spi_wram()
    }

    /// The memory window (`CASET`, `RASET`).
    #[must_use]
    pub fn window(&self) -> (AddressRange, AddressRange) {
        (self.state.columns, self.state.rows)
    }

    /// Starts an SPI transaction (`CSX` low).
    pub fn spi_select(&mut self) {
        self.header.clear();
    }

    /// Receives one SPI byte.
    pub fn spi_byte(&mut self, byte: u8) {
        if self.reset_low_since.is_some() || self.state.deep_standby {
            return;
        }

        match self.protocol {
            Protocol::DcPin if !self.dc => self.begin(byte),
            Protocol::DcPin => self.data(byte),
            Protocol::Framed if self.header.len() < 4 => self.header_byte(byte),
            Protocol::Framed => {
                if self.command.is_some() {
                    self.data(byte);
                }
            }
        }
    }

    /// Ends an SPI transaction (`CSX` high).
    pub fn spi_deselect(&mut self) {
        // A framed transfer carries exactly one command.
        if self.protocol == Protocol::Framed {
            if (1..4).contains(&self.header.len()) {
                self.violations.push(Violation::InvalidFrame);
            }

            self.finish();
        }
    }

    /// Executes a command with all its parameter bytes, as a whole transfer would.
    pub fn execute(&mut self, command: u8, params: &[u8]) {
        self.begin(command);
        for &byte in params {
            self.data(byte);
        }

        self.finish();
    }

    /// The frame memory index of panel position `(x, y)`, or `None` outside the panel.
    fn index(&self, x: u16, y: u16) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }

        usize::from(y)
            .checked_mul(usize::from(self.width))?
            .checked_add(usize::from(x))
    }

    /// Receives a byte of a framed transfer's 4-byte header; the fourth byte starts the
    /// command `{00h, CMD, 00h}` of a write instruction.
    fn header_byte(&mut self, byte: u8) {
        self.header.push(byte);

        match *self.header.as_slice() {
            [instruction, 0, command, 0] if instruction == QspiInstruction::Write.code() => {
                self.begin(command);
            }
            [_, _, _, _] => self.violations.push(Violation::InvalidFrame),
            _ => {}
        }
    }

    /// Starts a new command; finishes the previous one.
    fn begin(&mut self, command: u8) {
        self.finish();
        self.log.push(command);
        self.check_timing(command);
        self.command = Some(command);
        self.params.clear();
        self.pending.clear();

        if command == Opcode::RAMWR.code() {
            self.cursor = (self.state.columns.start, self.state.rows.start);
        }

        if expected_params(command) == Some(0) {
            self.apply();
        }
    }

    /// Receives a parameter or pixel byte of the current command.
    fn data(&mut self, byte: u8) {
        let Some(command) = self.command else {
            return;
        };

        if command == Opcode::RAMWR.code() || command == Opcode::RAMWRC.code() {
            self.memory_byte(byte);
            return;
        }

        self.params.push(byte);

        if expected_params(command) == Some(self.params.len()) {
            self.apply();
        }
    }

    /// Ends the current command, applying it if it still waits for parameters.
    fn finish(&mut self) {
        if self.command.is_some() {
            self.apply();
        }
    }

    /// Records a [`Violation`] if `command` breaks one of the datasheet's waits.
    fn check_timing(&mut self, command: u8) {
        let now = self.now_ns;

        if now < self.busy_until {
            self.violations.push(Violation::TooSoon { command });
        }

        if command == Opcode::SLPOUT.code() && now < self.sleep_out_from {
            self.violations.push(Violation::SleepOutAfterReset);
        }

        if command == Opcode::DISPON.code() && now < self.display_on_from {
            self.violations.push(Violation::DisplayOnAfterSleepOut);
        }

        if command == Opcode::SLPIN.code() && now < self.sleep_in_from {
            self.violations.push(Violation::SleepInAfterSleepOut);
        }
    }

    /// Executes the current command with its parameters and clears it.
    fn apply(&mut self) {
        let Some(code) = self.command.take() else {
            return;
        };

        let params = core::mem::take(&mut self.params);

        if expected_params(code).is_some_and(|expected| params.len() < expected) {
            self.violations
                .push(Violation::MissingParameters { command: code });
            return;
        }

        let Some(command) = Opcode::from_code(code) else {
            return;
        };

        if command == Opcode::SWRESET {
            self.reset();
        } else if self.run(command, &params) {
            self.mark_all_dirty();
        }
    }

    /// Runs a known command other than `SWRESET` with all its parameters. Returns whether
    /// the visible pixels may change.
    fn run(&mut self, command: Opcode, params: &[u8]) -> bool {
        match command {
            Opcode::SLPIN => {
                self.state.sleeping = true;
                self.busy_until = self.now_ns.saturating_add(COMMAND_WAIT_NS);
                true
            }
            Opcode::SLPOUT => {
                self.sleep_out();
                true
            }
            Opcode::CASET | Opcode::RASET => {
                self.set_range(command, params);
                false
            }
            Opcode::STESL => {
                if let Some(&line) = params.first_chunk::<2>() {
                    self.state.tear_scanline = u16::from_be_bytes(line);
                }

                false
            }
            _ => {
                let first = params.first().copied().unwrap_or_default();
                self.state.apply_mode(command) || self.state.apply_setting(command, first)
            }
        }
    }

    /// Leaves Sleep In mode and starts the waits that follow `SLPOUT`.
    fn sleep_out(&mut self) {
        let now = self.now_ns;
        self.state.sleeping = false;
        self.busy_until = now.saturating_add(COMMAND_WAIT_NS);
        self.display_on_from = now.saturating_add(DISPLAY_ON_WAIT_NS);
        self.sleep_in_from = now.saturating_add(LONG_WAIT_NS);
    }

    /// Sets the column (`CASET`) or row (`RASET`) range from four parameter bytes and
    /// reports a range that breaks the alignment rule.
    fn set_range(&mut self, command: Opcode, params: &[u8]) {
        let Some(&bytes) = params.first_chunk::<4>() else {
            return;
        };

        let range = AddressRange::from_params(bytes);

        if !range.is_valid() {
            self.violations.push(Violation::InvalidWindow {
                command: command.code(),
                range,
            });
        }

        if command == Opcode::CASET {
            self.state.columns = range;
        } else {
            self.state.rows = range;
        }
    }

    /// Receives a byte of pixel data.
    fn memory_byte(&mut self, byte: u8) {
        let format = self.state.colmod.spi_format();
        let Some(size) = format.bytes_per_pixel() else {
            if self.pending.is_empty() {
                self.violations.push(Violation::UnsupportedFormat);
                self.pending.push(byte);
            }
            return;
        };

        self.pending.push(byte);

        if self.pending.len() < size {
            return;
        }

        let bytes = core::mem::take(&mut self.pending);
        if let Some(color) = pixel::decode(format, &bytes, self.state.madctl.bgr()) {
            self.store(color);
        }
    }

    /// Stores a pixel at the cursor and advances it through the window.
    fn store(&mut self, color: u32) {
        let (column, row) = self.cursor;

        if let Some((x, y)) = self.panel_position(column, row) {
            self.write_memory(x, y, color);
        }

        self.advance_cursor();
    }

    /// The panel position of frame memory `(column, row)` after `MADCTL` mirroring, or
    /// `None` if it falls outside the panel.
    fn panel_position(&self, column: u16, row: u16) -> Option<(u16, u16)> {
        let madctl = self.state.madctl;
        let x = if madctl.mx() {
            mirror(self.width, column)?
        } else {
            column
        };
        let y = if madctl.my() {
            mirror(self.height, row)?
        } else {
            row
        };

        (x < self.width && y < self.height).then_some((x, y))
    }

    /// Writes a pixel of the panel and marks it dirty if it changed.
    fn write_memory(&mut self, x: u16, y: u16, color: u32) {
        let Some(cell) = self.index(x, y).and_then(|i| self.memory.get_mut(i)) else {
            return;
        };

        if *cell == color {
            return;
        }

        *cell = color;
        match &mut self.dirty {
            Some(region) => region.include(x, y),
            None => self.dirty = Some(Region::pixel(x, y)),
        }
    }

    /// Moves the cursor to the next pixel of the window, wrapping to the window origin.
    fn advance_cursor(&mut self) {
        let (column, row) = self.cursor;
        let (columns, rows) = (self.state.columns, self.state.rows);

        // The window ends at 3FFh at most, so the increments do not saturate.
        self.cursor = if column >= columns.end {
            let next = if row >= rows.end {
                rows.start
            } else {
                row.saturating_add(1)
            };
            (columns.start, next)
        } else {
            (column.saturating_add(1), row)
        };
    }

    /// Marks the whole panel dirty.
    fn mark_all_dirty(&mut self) {
        if let (Some(x1), Some(y1)) = (self.width.checked_sub(1), self.height.checked_sub(1)) {
            self.dirty = Some(Region {
                x0: 0,
                y0: 0,
                x1,
                y1,
            });
        }
    }
}

/// Mirrors `position` within `size` lines: `size - 1 - position`, or `None` past the end.
fn mirror(size: u16, position: u16) -> Option<u16> {
    size.checked_sub(position)?.checked_sub(1)
}

/// The number of parameter bytes a command takes, if the model knows the command.
fn expected_params(command: u8) -> Option<usize> {
    use Opcode::{
        ALLPOFF, ALLPON, CASET, COLMOD, COLOPT, DISPOFF, DISPON, DSTBON, HBMCTL, IDMOFF, IDMON,
        INVOFF, INVON, MADCTL, NOP, NORON, PAGESEL, PTLAR, PTLAR_H, PTLON, RASET, SETDISPMODE,
        SETSPIMODE, SLPIN, SLPOUT, STESL, SWRESET, TEOFF, TEON, WRACL, WRCTRLD, WRDISBV,
        WRHBMDISBV, WRIMGEHCCTR,
    };

    Some(match Opcode::from_code(command)? {
        NOP | SWRESET | SLPIN | SLPOUT | PTLON | NORON | INVOFF | INVON | ALLPOFF | ALLPON
        | DISPOFF | DISPON | TEOFF | IDMOFF | IDMON => 0,
        CASET | RASET | PTLAR | PTLAR_H => 4,
        STESL => 2,
        TEON | MADCTL | COLMOD | DSTBON | WRDISBV | WRCTRLD | WRACL | WRIMGEHCCTR | WRHBMDISBV
        | HBMCTL | SETSPIMODE | PAGESEL | SETDISPMODE | COLOPT => 1,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(model: &mut Co5300Model) {
        model.advance_ns(120 * MS);
        model.execute(0x11, &[]);
        model.advance_ns(60 * MS);
        model.execute(0x3A, &[0x55]);
        model.execute(0x29, &[]);
    }

    #[test]
    fn clear_log_empties_commands_and_violations() {
        let mut model = Co5300Model::new(4, 4);
        // SLPOUT right after reset breaks the 120 ms rule.
        model.execute(0x11, &[]);
        assert_ne!(model.commands(), []);
        assert_ne!(model.violations(), []);

        model.clear_log();
        assert_eq!(model.commands(), []);
        assert_eq!(model.violations(), []);
    }

    #[test]
    fn defaults() {
        let model = Co5300Model::new(8, 8);
        assert!(model.is_sleeping());
        assert!(!model.is_display_on());
        assert_eq!(u8::from(model.colmod()), 0x77);
        assert_eq!(
            model.window(),
            (AddressRange::DEFAULT, AddressRange::DEFAULT)
        );
        assert_eq!(model.visible_pixel(0, 0), 0);
    }

    #[test]
    fn rgb565_window_write_and_continue() {
        let mut model = Co5300Model::new(8, 8);
        ready(&mut model);
        model.execute(0x2A, &[0, 2, 0, 3]);
        model.execute(0x2B, &[0, 4, 0, 5]);
        model.execute(0x2C, &[0xF8, 0x00, 0x07, 0xE0]);
        model.execute(0x3C, &[0x00, 0x1F, 0xFF, 0xFF]);
        assert_eq!(model.pixel(2, 4), 0x00FF_0000);
        assert_eq!(model.pixel(3, 4), 0x0000_FF00);
        assert_eq!(model.pixel(2, 5), 0x0000_00FF);
        assert_eq!(model.pixel(3, 5), 0x00FF_FFFF);
        assert_eq!(model.visible_pixel(2, 4), 0x00FF_0000);
        assert!(model.violations().is_empty(), "{:?}", model.violations());
    }

    #[test]
    fn rgb888_and_666() {
        let mut model = Co5300Model::new(4, 4);
        ready(&mut model);
        model.execute(0x3A, &[0x77]);
        model.execute(0x2A, &[0, 0, 0, 1]);
        model.execute(0x2B, &[0, 0, 0, 1]);
        model.execute(0x2C, &[0x12, 0x34, 0x56]);
        assert_eq!(model.pixel(0, 0), 0x0012_3456);
        model.execute(0x3A, &[0x66]);
        model.execute(0x2C, &[0xFC, 0x00, 0x80]);
        assert_eq!(model.pixel(0, 0), 0x00FF_0082);
    }

    #[test]
    fn unaligned_window_is_reported() {
        let mut model = Co5300Model::new(8, 8);
        ready(&mut model);
        model.execute(0x2A, &[0, 1, 0, 2]);
        assert_eq!(
            model.violations(),
            [Violation::InvalidWindow {
                command: 0x2A,
                range: AddressRange::new(1, 2)
            }]
        );
    }

    #[test]
    fn timing_rules() {
        let mut model = Co5300Model::new(4, 4);
        model.execute(0x11, &[]);
        model.execute(0x29, &[]);
        assert_eq!(
            model.violations(),
            [
                Violation::TooSoon { command: 0x11 },
                Violation::SleepOutAfterReset,
                Violation::TooSoon { command: 0x29 },
                Violation::DisplayOnAfterSleepOut,
            ]
        );
    }

    #[test]
    fn display_modes() {
        let mut model = Co5300Model::new(2, 2);
        ready(&mut model);
        model.execute(0x2C, &[0x80, 0x00]);
        let color = model.pixel(0, 0);
        assert_eq!(model.visible_pixel(0, 0), color);
        model.execute(0x21, &[]);
        assert_eq!(model.visible_pixel(0, 0), !color & 0x00FF_FFFF);
        model.execute(0x20, &[]);
        model.execute(0x39, &[]);
        assert_eq!(model.visible_pixel(0, 0), 0x00FF_0000);
        model.execute(0x23, &[]);
        assert_eq!(model.visible_pixel(0, 0), 0x00FF_FFFF);
        model.execute(0x13, &[]);
        model.execute(0x28, &[]);
        assert_eq!(model.visible_pixel(0, 0), 0);
    }

    #[test]
    fn madctl_mirrors_and_swaps() {
        let mut model = Co5300Model::new(4, 4);
        ready(&mut model);
        model.execute(0x36, &[0xC8]);
        model.execute(0x2A, &[0, 0, 0, 1]);
        model.execute(0x2B, &[0, 0, 0, 1]);
        model.execute(0x2C, &[0xF8, 0x00]);
        assert_eq!(model.pixel(3, 3), 0x0000_00FF);
    }

    #[test]
    fn reset_pin_needs_10_us() {
        let mut model = Co5300Model::new(4, 4);
        ready(&mut model);
        model.set_reset_pin(false);
        model.advance_ns(5_000);
        model.set_reset_pin(true);
        assert!(model.is_display_on());
        model.set_reset_pin(false);
        model.advance_ns(10_000);
        model.set_reset_pin(true);
        assert!(!model.is_display_on());
        assert!(model.is_sleeping());
    }

    #[test]
    fn deep_standby_ignores_bus_until_long_reset() {
        let mut model = Co5300Model::new(4, 4);
        ready(&mut model);
        model.execute(0x4F, &[0x01]);
        assert!(model.is_deep_standby());
        model.spi_select();
        model.set_dc_pin(false);
        model.spi_byte(0x28);
        model.spi_deselect();
        assert!(model.is_display_on(), "commands are ignored");
        model.set_reset_pin(false);
        model.advance_ns(MS);
        model.set_reset_pin(true);
        assert!(model.is_deep_standby());
        model.set_reset_pin(false);
        model.advance_ns(4 * MS);
        model.set_reset_pin(true);
        assert!(!model.is_deep_standby());
    }

    #[test]
    fn framed_protocol() {
        let mut model = Co5300Model::new(4, 4).with_protocol(Protocol::Framed);
        model.advance_ns(120 * MS);
        for transfer in [
            &[0x02, 0x00, 0x11, 0x00][..],
            &[0x02, 0x00, 0x3A, 0x00, 0x55],
            &[0x02, 0x00, 0x2A, 0x00, 0, 0, 0, 1],
            &[0x02, 0x00, 0x2B, 0x00, 0, 0, 0, 1],
            &[0x02, 0x00, 0x2C, 0x00, 0x07, 0xE0],
        ] {
            model.spi_select();
            for &byte in transfer {
                model.spi_byte(byte);
            }
            model.spi_deselect();
            model.advance_ns(10 * MS);
        }
        assert_eq!(model.pixel(0, 0), 0x0000_FF00);
        assert_eq!(model.commands(), [0x11, 0x3A, 0x2A, 0x2B, 0x2C]);

        model.spi_select();
        for byte in [0x32, 0x00, 0x2C, 0x00] {
            model.spi_byte(byte);
        }
        model.spi_deselect();
        assert_eq!(model.violations(), [Violation::InvalidFrame]);
    }
}
