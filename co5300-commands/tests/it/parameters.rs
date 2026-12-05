//! The parameter bytes of the commands and the queries that read them back.

use co5300_commands::prelude::*;
use co5300_commands::*;

#[test]
fn defaults_match_datasheet() {
    assert_eq!(u8::from(TearingEffectOn::new()), 0x00);
    assert_eq!(u8::from(Madctl::new()), 0x00);
    assert_eq!(u8::from(Colmod::new()), 0x77);
    assert_eq!(u8::from(DeepStandby::new()), 0x00);
    assert_eq!(u8::from(Brightness::new()), 0x00);
    assert_eq!(u8::from(CtrlDisplay::new()), 0x28);
    assert_eq!(u8::from(AclControl::new()), 0x00);
    assert_eq!(u8::from(ColorEnhance::new()), 0x00);
    assert_eq!(u8::from(HbmBrightness::new()), 0x00);
    assert_eq!(u8::from(HbmControl::new()), 0x00);
    assert_eq!(u8::from(SpiMode::new()), 0x00);
    assert_eq!(u8::from(CommandPage::new()), 0x00);
    assert_eq!(u8::from(DisplayPowerMode::new()), 0x08);
}

#[test]
fn bit_positions() {
    assert_eq!(u8::from(TearingEffectOn::new().with_m(true)), 0x01);
    assert_eq!(u8::from(Madctl::new().with_my(true)), 0x80);
    assert_eq!(u8::from(Madctl::new().with_mx(true)), 0x40);
    assert_eq!(u8::from(Madctl::new().with_bgr(true)), 0x08);
    assert_eq!(u8::from(Colmod::uniform(PixelFormat::Rgb565)), 0x55);
    assert_eq!(u8::from(Colmod::uniform(PixelFormat::Rgb666)), 0x66);
    assert_eq!(
        u8::from(Colmod::new().with_spi_ifpf_sel(true)),
        0xF7,
        "SPI_IFPF_SEL is bit 7"
    );
    assert_eq!(u8::from(DeepStandby::new().with_dstb(true)), 0x01);
    assert_eq!(u8::from(CtrlDisplay::new().with_dd(false)), 0x20);
    assert_eq!(u8::from(AclControl::new().with_acl(AclMode::On)), 0x03);
    assert_eq!(
        u8::from(
            ColorEnhance::new()
                .with_enable(true)
                .with_level(EnhancementLevel::High)
        ),
        0x06
    );
    assert_eq!(u8::from(HbmControl::new().with_hbm_en(true)), 0x02);
    assert_eq!(u8::from(SpiMode::new().with_spi_wram(true)), 0x80);
    assert_eq!(
        u8::from(CommandPage::new().with_page(Page::Extension)),
        0x20
    );
}

#[test]
fn display_power_mode_bits() {
    let dpm = DisplayPowerMode::from(0b1001_1100);
    assert!(dpm.bston() && dpm.slpout() && dpm.noron() && dpm.dispon());
    assert!(!dpm.idmon() && !dpm.ptlon());
}

#[test]
fn spi_format_follows_select_bit() {
    let colmod = Colmod::new()
        .with_vipf(PixelFormat::Rgb565)
        .with_ifpf(PixelFormat::Rgb888);
    assert_eq!(colmod.spi_format(), PixelFormat::Rgb888);
    assert_eq!(
        colmod.with_spi_ifpf_sel(true).spi_format(),
        PixelFormat::Rgb565
    );
}

#[test]
fn opcodes() {
    assert_eq!(Madctl::OPCODE, 0x36);
    assert_eq!(Colmod::OPCODE, 0x3A);
    assert_eq!(Brightness::OPCODE, 0x51);
    assert_eq!(SpiMode::OPCODE, 0xC4);
    assert_eq!(ReadMadctl::OPCODE, 0x0B);
    assert_eq!(ReadColmod::OPCODE, 0x0C);
    assert_eq!(ReadBrightness::OPCODE, 0x52);
    assert_eq!(ReadDisplayPowerMode::OPCODE, 0x0A);
    assert_eq!(ReadCommandPage::OPCODE, 0xFF);
}

#[test]
fn parameters_round_trip_through_queries() {
    let madctl = Madctl::new().with_mx(true).with_bgr(true);
    assert_eq!(madctl.to_bits(), [0x48]);
    assert_eq!(ReadMadctl::decode(&madctl.to_bits()), Ok(madctl));
    assert_eq!(
        ReadBrightness::decode(&[0x80]),
        Ok(Brightness::new().with_dbv(0x80))
    );
    assert_eq!(
        ReadDisplayPowerMode::decode(&[0x9C]),
        Ok(DisplayPowerMode::from(0x9C))
    );
}
