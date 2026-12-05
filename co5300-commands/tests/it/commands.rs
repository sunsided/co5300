//! The command codes, the address range commands and the Quad-SPI instructions.

use co5300_commands::prelude::*;
use co5300_commands::{
    AddressRange, ColumnAddress, Opcode, QspiInstruction, RowAddress, qspi_address,
};

#[test]
fn command_round_trip() {
    for code in 0..=u8::MAX {
        if let Some(cmd) = Opcode::from_code(code) {
            assert_eq!(cmd.code(), code);
        }
    }
    assert_eq!(Opcode::from_code(0x2C), Some(Opcode::RAMWR));
    assert_eq!(Opcode::from_code(0x01), Some(Opcode::SWRESET));
    assert_eq!(Opcode::from_code(0x02), None);
}

#[test]
fn address_range_params() {
    let range = AddressRange::new(6, 0x1DD);
    assert_eq!(range.to_params(), [0x00, 0x06, 0x01, 0xDD]);
    assert_eq!(AddressRange::from_params(range.to_params()), range);
    assert_eq!(AddressRange::DEFAULT.to_params(), [0x00, 0x00, 0x01, 0xC5]);
}

#[test]
fn address_commands() {
    let range = AddressRange::new(6, 0x1DD);
    assert_eq!(ColumnAddress::OPCODE, 0x2A);
    assert_eq!(RowAddress::OPCODE, 0x2B);
    assert_eq!(ColumnAddress(range).to_bits(), range.to_params());
    assert_eq!(AddressRange::from_bits(RowAddress(range).to_bits()), range);
}

#[test]
fn address_range_validity() {
    assert!(AddressRange::new(0, 1).is_valid());
    assert!(AddressRange::new(2, 409).is_valid());
    assert!(!AddressRange::new(1, 2).is_valid(), "odd start");
    assert!(!AddressRange::new(0, 2).is_valid(), "odd length");
    assert!(!AddressRange::new(4, 1).is_valid(), "start after end");
    assert!(
        !AddressRange::new(0, 0x400 - 1 + 2).is_valid(),
        "beyond 10 bits"
    );
    assert_eq!(AddressRange::new(2, 409).len(), 408);
}

#[test]
fn qspi_codes() {
    assert_eq!(qspi_address(0x2C), 0x00_2C_00);
    assert_eq!(qspi_address(0x3C), 0x00_3C_00);
    for code in 0..=u8::MAX {
        if let Some(i) = QspiInstruction::from_code(code) {
            assert_eq!(i.code(), code);
        }
    }
}
