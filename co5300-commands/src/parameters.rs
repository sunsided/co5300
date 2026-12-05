//! Commands with a single parameter byte, and the queries that read them back.
//!
//! Each type is the parameter byte of its write command and implements
//! [`Command`](hardware_commands::Command) with that opcode; where the datasheet documents a
//! read command with the same layout, a parameterless `Read*` [`Query`](hardware_commands::Query) answers with the type.
//! Bit names and defaults follow the datasheet's command descriptions (section 7.5) and
//! command list (section 7.4). Bits the datasheet marks as "don't care" or `0` are padding
//! and stay `0`.

use crate::types::{AclMode, EnhancementLevel, Page, PixelFormat};
use bitfield_struct::bitfield;

/// [`TEON`](crate::Opcode::TEON) (35h), datasheet section 7.5.28.
///
/// Turns on the tearing effect output on the `TE` pin. Default `0x00`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TearingEffectOn {
    #[bits(7)]
    __: u8,

    /// `M`: `false` outputs V-blanking only (mode 1); `true` outputs V- and H-blanking
    /// (mode 2).
    #[bits(1, access = RW)]
    pub m: bool,
}

parameter_command!(TearingEffectOn, TEON);

/// [`MADCTL`](crate::Opcode::MADCTL) (36h), datasheet section 7.5.29.
///
/// The direction in which the frame memory is written and the color order. Default `0x00`.
/// Read back with [`ReadMadctl`].
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Madctl {
    /// `MY`: rows are written in decreasing order.
    #[bits(1, access = RW)]
    pub my: bool,

    /// `MX`: columns are written in decreasing order.
    #[bits(1, access = RW)]
    pub mx: bool,

    #[bits(2)]
    __: u8,

    /// `RGB`: `false` RGB, `true` BGR order.
    #[bits(1, access = RW)]
    pub bgr: bool,

    #[bits(3)]
    __: u8,
}

parameter_command!(Madctl, MADCTL);

/// [`COLMOD`](crate::Opcode::COLMOD) (3Ah), datasheet section 7.5.32.
///
/// The pixel format of the image data. Default `0x77` (24 bits per pixel).
/// Read back with [`ReadColmod`].
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Colmod {
    /// `SPI_IFPF_SEL`: `false` the SPI interface uses [`ifpf`](Self::ifpf), `true` it uses
    /// [`vipf`](Self::vipf).
    #[bits(1, access = RW)]
    pub spi_ifpf_sel: bool,

    /// `VIPF[2:0]`: the alternative pixel format, selected by
    /// [`spi_ifpf_sel`](Self::spi_ifpf_sel).
    #[bits(3, access = RW, default = PixelFormat::Rgb888)]
    pub vipf: PixelFormat,

    #[bits(1)]
    __: u8,

    /// `IFPF[2:0]`: the control interface pixel format.
    #[bits(3, access = RW, default = PixelFormat::Rgb888)]
    pub ifpf: PixelFormat,
}

parameter_command!(Colmod, COLMOD);

impl Colmod {
    /// Selects the same format in both `VIPF` and `IFPF`, as `0x55` for RGB565, so the format
    /// applies whichever field the interface uses.
    #[must_use]
    pub const fn uniform(format: PixelFormat) -> Self {
        Self::new().with_vipf(format).with_ifpf(format)
    }

    /// The format the SPI interface uses, as selected by `SPI_IFPF_SEL`.
    #[must_use]
    pub const fn spi_format(&self) -> PixelFormat {
        if self.spi_ifpf_sel() {
            self.vipf()
        } else {
            self.ifpf()
        }
    }
}

/// [`DSTBON`](crate::Opcode::DSTBON) (4Fh), datasheet section 7.5.37.
///
/// Leaving deep standby needs a low pulse of more than 3 ms on `RESX`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DeepStandby {
    #[bits(7)]
    __: u8,

    /// `DSTB`: enter deep standby.
    #[bits(1, access = RW)]
    pub dstb: bool,
}

parameter_command!(DeepStandby, DSTBON);

/// [`WRDISBV`](crate::Opcode::WRDISBV) (51h), datasheet section 7.5.38.
///
/// Display brightness: `0x00` is 0 %, `0xFF` is 100 %. Default `0x00`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Brightness {
    /// `DBV[7:0]`.
    #[bits(8, access = RW)]
    pub dbv: u8,
}

parameter_command!(Brightness, WRDISBV);

/// [`WRCTRLD`](crate::Opcode::WRCTRLD) (53h), datasheet section 7.5.40.
///
/// Brightness control. Default `0x28` (`BCTRL` and `DD` set).
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct CtrlDisplay {
    #[bits(2)]
    __: u8,

    /// `BCTRL` (`BC_EN`): the brightness value `DBV` is used.
    #[bits(1, access = RW, default = true)]
    pub bctrl: bool,

    #[bits(1)]
    __: u8,

    /// `DD` (`DIM_EN`): dimming is applied when `BCTRL` changes.
    #[bits(1, access = RW, default = true)]
    pub dd: bool,

    #[bits(3)]
    __: u8,
}

parameter_command!(CtrlDisplay, WRCTRLD);

/// [`WRACL`](crate::Opcode::WRACL) (55h), datasheet section 7.5.42.
///
/// Auto current limit. Default `0x00` (off).
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AclControl {
    #[bits(6)]
    __: u8,

    /// `ACL[1:0]`.
    #[bits(2, access = RW, default = AclMode::Off)]
    pub acl: AclMode,
}

parameter_command!(AclControl, WRACL);

/// [`WRIMGEHCCTR`](crate::Opcode::WRIMGEHCCTR) (58h), datasheet section 7.5.44.
///
/// Sunlight readable enhancement (SRE). Default `0x00` (off).
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ColorEnhance {
    #[bits(5)]
    __: u8,

    /// `SLR_EN`: enables sunlight readable enhancement.
    #[bits(1, access = RW)]
    pub enable: bool,

    /// `SLR_LEVEL[1:0]`.
    #[bits(2, access = RW, default = EnhancementLevel::Low)]
    pub level: EnhancementLevel,
}

parameter_command!(ColorEnhance, WRIMGEHCCTR);

/// [`WRHBMDISBV`](crate::Opcode::WRHBMDISBV) (63h), datasheet section 7.5.46.
///
/// Brightness in HBM (high brightness) mode: `0x00` is 0 %, `0xFF` is 100 %. Default `0x00`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct HbmBrightness {
    /// `DBV_HBM[7:0]`.
    #[bits(8, access = RW)]
    pub dbv: u8,
}

parameter_command!(HbmBrightness, WRHBMDISBV);

/// [`HBMCTL`](crate::Opcode::HBMCTL) (66h), datasheet section 7.5.49.
///
/// Enters or leaves HBM mode. Default `0x00`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct HbmControl {
    #[bits(6)]
    __: u8,

    /// `HBM_EN`: HBM mode enabled.
    #[bits(1, access = RW)]
    pub hbm_en: bool,

    #[bits(1)]
    __: u8,
}

parameter_command!(HbmControl, HBMCTL);

/// [`SETSPIMODE`](crate::Opcode::SETSPIMODE) (C4h), datasheet section 7.5.57.
///
/// Default `0x00`.
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct SpiMode {
    /// `SPI_WRAM`: SPI write to SRAM enabled.
    #[bits(1, access = RW)]
    pub spi_wram: bool,

    #[bits(7)]
    __: u8,
}

parameter_command!(SpiMode, SETSPIMODE);

/// [`PAGESEL`](crate::Opcode::PAGESEL) (`FEh`), datasheet section 7.5.61.
///
/// Selects the command page. Default `0x00` (`CMD1`). Read back with [`ReadCommandPage`].
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct CommandPage {
    /// `CMD_Page_Selection[3:0]`.
    #[bits(4, access = RW, default = Page::User)]
    pub page: Page,

    #[bits(4)]
    __: u8,
}

parameter_command!(CommandPage, PAGESEL);

/// [`RDDPM`](crate::Opcode::RDDPM) (0Ah), datasheet sections 7.4 and 7.5.5. Read-only.
///
/// The display power mode, the response of [`ReadDisplayPowerMode`]. Default `0x08`
/// (`NORON`).
#[bitfield(u8, order = Msb)]
#[derive(PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DisplayPowerMode {
    /// `BSTON`: booster on.
    #[bits(1, access = RO)]
    pub bston: bool,

    /// `IDMON`: Idle mode on.
    #[bits(1, access = RO)]
    pub idmon: bool,

    /// `PTLON`: Partial mode on.
    #[bits(1, access = RO)]
    pub ptlon: bool,

    /// `SLPOUT`: Sleep Out mode.
    #[bits(1, access = RO)]
    pub slpout: bool,

    /// `NORON`: Normal Display mode on.
    #[bits(1, access = RO, default = true)]
    pub noron: bool,

    /// `DISPON`: display on.
    #[bits(1, access = RO)]
    pub dispon: bool,

    #[bits(2)]
    __: u8,
}

response!(DisplayPowerMode);

query!(
    /// [`RDDPM`](crate::Opcode::RDDPM) (0Ah), datasheet section 7.5.5: reads the
    /// [`DisplayPowerMode`].
    ReadDisplayPowerMode,
    RDDPM,
    DisplayPowerMode
);

query!(
    /// [`RDDMADCTR`](crate::Opcode::RDDMADCTR) (0Bh), datasheet section 7.5.6: reads the [`Madctl`].
    ReadMadctl,
    RDDMADCTR,
    Madctl
);

query!(
    /// [`RDDCOLMOD`](crate::Opcode::RDDCOLMOD) (0Ch), datasheet section 7.5.7: reads the [`Colmod`].
    ReadColmod,
    RDDCOLMOD,
    Colmod
);

query!(
    /// [`RDDISBV`](crate::Opcode::RDDISBV) (52h), datasheet section 7.5.39: reads the [`Brightness`].
    ReadBrightness,
    RDDISBV,
    Brightness
);

query!(
    /// [`RDCTRLD`](crate::Opcode::RDCTRLD) (54h), datasheet section 7.5.41: reads the
    /// [`CtrlDisplay`]. The response also carries `BL` in bit 2, kept but not named.
    ReadCtrlDisplay,
    RDCTRLD,
    CtrlDisplay
);

query!(
    /// [`RDACL`](crate::Opcode::RDACL) (56h), datasheet section 7.5.43: reads the [`AclControl`].
    ReadAclControl,
    RDACL,
    AclControl
);

query!(
    /// [`RDIMGEHCCTR`](crate::Opcode::RDIMGEHCCTR) (59h), datasheet section 7.5.45: reads the
    /// [`ColorEnhance`].
    ReadColorEnhance,
    RDIMGEHCCTR,
    ColorEnhance
);

query!(
    /// [`RDHBMDISBV`](crate::Opcode::RDHBMDISBV) (65h), datasheet section 7.5.48: reads the
    /// [`HbmBrightness`].
    ReadHbmBrightness,
    RDHBMDISBV,
    HbmBrightness
);

query!(
    /// [`PAGESTATUS`](crate::Opcode::PAGESTATUS) (`FFh`), datasheet section 7.5.62: reads the
    /// [`CommandPage`].
    ReadCommandPage,
    PAGESTATUS,
    CommandPage
);
