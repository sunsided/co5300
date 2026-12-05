//! Kani proof harnesses. Built only under `cargo kani`.
//!
//! The harnesses cover every input of the conversions that a bus or a caller can reach: any
//! command code, any range and any four parameter bytes.

use crate::{AddressRange, MAX_ADDRESS, Opcode, QspiInstruction, qspi_address};

/// A command code that `from_code` accepts converts back to the same code.
#[kani::proof]
fn command_codes_round_trip() {
    let code: u8 = kani::any();
    if let Some(command) = Opcode::from_code(code) {
        assert_eq!(command.code(), code, "the command keeps its code");
    }

    if let Some(instruction) = QspiInstruction::from_code(code) {
        assert_eq!(instruction.code(), code, "the instruction keeps its code");
    }

    assert_eq!(
        qspi_address(code) >> 8,
        u32::from(code),
        "the address carries the code"
    );
}

/// Any four parameter bytes decode into a 10-bit range that encodes back to the bytes with
/// bits 15 to 10 cleared.
#[kani::proof]
fn address_range_params_round_trip() {
    let params: [u8; 4] = kani::any();
    let range = AddressRange::from_params(params);
    assert!(
        range.start <= MAX_ADDRESS && range.end <= MAX_ADDRESS,
        "10-bit range"
    );

    let [sh, sl, eh, el] = params;
    assert_eq!(
        range.to_params(),
        [sh & 0x03, sl, eh & 0x03, el],
        "high bits cleared"
    );
}

/// A valid range is inside the 10-bit space and has an even start and an even length, and
/// `len` never overflows.
#[kani::proof]
fn valid_ranges_follow_the_datasheet() {
    let range = AddressRange::new(kani::any(), kani::any());
    let len = range.len();
    assert!(len >= 1, "a range holds at least one address");

    if range.is_valid() {
        assert!(range.end <= MAX_ADDRESS, "inside the 10-bit space");
        assert!(
            range.start % 2 == 0 && len % 2 == 0,
            "even start and length"
        );
        assert_eq!(
            u32::from(range.start) + u32::from(len) - 1,
            u32::from(range.end),
            "len"
        );
    }
}
