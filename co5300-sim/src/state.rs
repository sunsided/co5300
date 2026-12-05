//! The command state and settings of the chip.

use co5300_commands::{
    AclControl, AddressRange, Brightness, Colmod, ColorEnhance, CommandPage, CtrlDisplay,
    DeepStandby, HbmBrightness, HbmControl, Madctl, Opcode, SpiMode, TearingEffectOn,
};

/// The command state and settings of the chip; everything a reset restores.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent mode of the datasheet, not a state machine"
)]
pub(crate) struct State {
    /// Sleep In mode (`SLPIN`); the reset default.
    pub(crate) sleeping: bool,
    /// The display is on (`DISPON`).
    pub(crate) display_on: bool,
    /// Idle mode (`IDMON`).
    pub(crate) idle: bool,
    /// Display inversion (`INVON`).
    pub(crate) inverted: bool,
    /// All pixels on (`ALLPON`, `Some(true)`) or off (`ALLPOFF`, `Some(false)`).
    pub(crate) all_pixels: Option<bool>,
    /// Deep standby (`DSTBON`).
    pub(crate) deep_standby: bool,
    /// The pixel format (`COLMOD`).
    pub(crate) colmod: Colmod,
    /// The memory access control (`MADCTL`).
    pub(crate) madctl: Madctl,
    /// The display brightness (`WRDISBV`).
    pub(crate) brightness: Brightness,
    /// The brightness control (`WRCTRLD`).
    pub(crate) ctrl_display: CtrlDisplay,
    /// The auto current limit (`WRACL`).
    pub(crate) acl: AclControl,
    /// The sunlight readable enhancement (58h).
    pub(crate) enhance: ColorEnhance,
    /// The HBM brightness (`WRHBMDISBV`).
    pub(crate) hbm_brightness: HbmBrightness,
    /// The HBM mode (66h).
    pub(crate) hbm: HbmControl,
    /// The tearing effect output, `None` when off (`TEOFF`).
    pub(crate) tearing_effect: Option<TearingEffectOn>,
    /// The tearing effect scan line (`STESL`).
    pub(crate) tear_scanline: u16,
    /// The command page (`FEh`).
    pub(crate) page: CommandPage,
    /// The SPI mode (`C4h`).
    pub(crate) spi_mode: SpiMode,
    /// The column range (`CASET`).
    pub(crate) columns: AddressRange,
    /// The row range (`RASET`).
    pub(crate) rows: AddressRange,
}

impl Default for State {
    fn default() -> Self {
        Self {
            sleeping: true,
            display_on: false,
            idle: false,
            inverted: false,
            all_pixels: None,
            deep_standby: false,
            colmod: Colmod::new(),
            madctl: Madctl::new(),
            brightness: Brightness::new(),
            ctrl_display: CtrlDisplay::new(),
            acl: AclControl::new(),
            enhance: ColorEnhance::new(),
            hbm_brightness: HbmBrightness::new(),
            hbm: HbmControl::new(),
            tearing_effect: None,
            tear_scanline: 0,
            page: CommandPage::new(),
            spi_mode: SpiMode::new(),
            columns: AddressRange::DEFAULT,
            rows: AddressRange::DEFAULT,
        }
    }
}

impl State {
    /// Applies a parameterless display mode command. Returns whether `command` is one.
    pub(crate) fn apply_mode(&mut self, command: Opcode) -> bool {
        match command {
            Opcode::NORON => self.all_pixels = None,
            Opcode::INVOFF => self.inverted = false,
            Opcode::INVON => self.inverted = true,
            Opcode::ALLPOFF => self.all_pixels = Some(false),
            Opcode::ALLPON => self.all_pixels = Some(true),
            Opcode::DISPOFF => self.display_on = false,
            Opcode::DISPON => self.display_on = true,
            Opcode::TEOFF => self.tearing_effect = None,
            Opcode::IDMOFF => self.idle = false,
            Opcode::IDMON => self.idle = true,
            _ => return false,
        }

        true
    }

    /// Applies a command with one parameter byte `value`. Returns whether `command` is one
    /// that the model keeps.
    pub(crate) fn apply_setting(&mut self, command: Opcode, value: u8) -> bool {
        match command {
            Opcode::TEON => self.tearing_effect = Some(TearingEffectOn::from(value)),
            Opcode::MADCTL => self.madctl = Madctl::from(value),
            Opcode::COLMOD => self.colmod = Colmod::from(value),
            Opcode::DSTBON => self.deep_standby = DeepStandby::from(value).dstb(),
            Opcode::WRDISBV => self.brightness = Brightness::from(value),
            Opcode::WRCTRLD => self.ctrl_display = CtrlDisplay::from(value),
            Opcode::WRACL => self.acl = AclControl::from(value),
            Opcode::WRIMGEHCCTR => self.enhance = ColorEnhance::from(value),
            Opcode::WRHBMDISBV => self.hbm_brightness = HbmBrightness::from(value),
            Opcode::HBMCTL => self.hbm = HbmControl::from(value),
            Opcode::SETSPIMODE => self.spi_mode = SpiMode::from(value),
            Opcode::PAGESEL => self.page = CommandPage::from(value),
            _ => return false,
        }

        true
    }
}
