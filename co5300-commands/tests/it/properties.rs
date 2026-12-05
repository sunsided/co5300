//! Property tests of the parameter encodings: every byte and every address range survives
//! the trip through `ToBits` and the matching query or `FromBits`.

use co5300_commands::prelude::*;
use co5300_commands::{
    AclControl, AddressRange, Brightness, Colmod, ColorEnhance, ColumnAddress, CommandPage,
    CtrlDisplay, HbmBrightness, MAX_ADDRESS, Madctl, ReadAclControl, ReadBrightness, ReadColmod,
    ReadColorEnhance, ReadCommandPage, ReadCtrlDisplay, ReadHbmBrightness, ReadMadctl, RowAddress,
};
use proptest::prelude::*;

/// Asserts that the query `Q` decodes the parameter byte `byte` into a value that encodes
/// back to `byte`.
fn assert_query_round_trip<Q>(byte: u8) -> Result<(), TestCaseError>
where
    Q: Query<Raw = [u8; 1]>,
    Q::Response: ToBits<Target = [u8; 1]>,
{
    let Ok(value) = Q::decode(&[byte]) else {
        return Err(TestCaseError::fail("a one-byte response must decode"));
    };

    prop_assert_eq!(value.to_bits(), [byte]);
    Ok(())
}

proptest! {
    /// Each query decodes any byte into its value type without loss.
    #[test]
    fn queries_keep_every_bit(byte in any::<u8>()) {
        assert_query_round_trip::<ReadMadctl>(byte)?;
        assert_query_round_trip::<ReadColmod>(byte)?;
        assert_query_round_trip::<ReadBrightness>(byte)?;
        assert_query_round_trip::<ReadCtrlDisplay>(byte)?;
        assert_query_round_trip::<ReadAclControl>(byte)?;
        assert_query_round_trip::<ReadColorEnhance>(byte)?;
        assert_query_round_trip::<ReadHbmBrightness>(byte)?;
        assert_query_round_trip::<ReadCommandPage>(byte)?;
    }

    /// The write commands send their value as the one parameter byte.
    #[test]
    fn parameters_are_the_value(byte in any::<u8>()) {
        prop_assert_eq!(Madctl::from(byte).to_bits(), [byte]);
        prop_assert_eq!(Colmod::from(byte).to_bits(), [byte]);
        prop_assert_eq!(Brightness::from(byte).to_bits(), [byte]);
        prop_assert_eq!(CtrlDisplay::from(byte).to_bits(), [byte]);
        prop_assert_eq!(AclControl::from(byte).to_bits(), [byte]);
        prop_assert_eq!(ColorEnhance::from(byte).to_bits(), [byte]);
        prop_assert_eq!(HbmBrightness::from(byte).to_bits(), [byte]);
        prop_assert_eq!(CommandPage::from(byte).to_bits(), [byte]);
    }

    /// A 10-bit range survives the trip through the `CASET`/`RASET` parameter bytes.
    #[test]
    fn address_range_round_trip(start in 0..=MAX_ADDRESS, end in 0..=MAX_ADDRESS) {
        let range = AddressRange::new(start, end);
        prop_assert_eq!(AddressRange::from_bits(range.to_bits()), range);
        prop_assert_eq!(ColumnAddress(range).to_bits(), range.to_bits());
        prop_assert_eq!(RowAddress(range).to_bits(), range.to_bits());
    }

    /// `is_valid` is exactly the datasheet rule: start ≤ end ≤ 3FFh, even start, even length.
    #[test]
    fn validity_is_the_datasheet_rule(start in any::<u16>(), end in any::<u16>()) {
        let range = AddressRange::new(start, end);
        // The length `end - start + 1` is even when the difference is odd.
        let length_even = end.checked_sub(start).is_some_and(|difference| difference & 1 == 1);
        let rule = length_even && end <= MAX_ADDRESS && start & 1 == 0;
        prop_assert_eq!(range.is_valid(), rule);
    }
}
