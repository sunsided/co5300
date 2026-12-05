//! Fuzzes the driver and the chip model with arbitrary geometry, windows and commands.
//!
//! The input sets the panel size, the frame memory offset and a window, then sends raw
//! commands with arbitrary parameter bytes. Neither the driver nor the model may panic.
//! `set_window` must accept a window exactly when `Config::window` does, and an accepted
//! window must reach the model as a valid `CASET`/`RASET` pair.

#![no_main]

use co5300::{Co5300, Config, Error, SpiInterface};
use co5300_sim::{Co5300Model, FakeDc, FakeSpi, Violation};
use core::cell::RefCell;
use libfuzzer_sys::fuzz_target;

/// The largest panel side the target builds a model for, to bound the frame buffer.
const MAX_SIDE: u16 = 64;

/// Reads a big-endian `u16` from the front of `input`, or 0 when it runs out.
fn take_u16(input: &mut &[u8]) -> u16 {
    let Some((bytes, rest)) = input.split_first_chunk::<2>() else {
        *input = &[];
        return 0;
    };
    *input = rest;
    u16::from_be_bytes(*bytes)
}

/// Sets the window from the input and checks it against `Config::window`.
fn check_window(display: &mut Co5300<SpiInterface<FakeSpi<'_>, FakeDc<'_>>>, input: &mut &[u8]) {
    let (x, y) = (take_u16(input), take_u16(input));
    let (width, height) = (take_u16(input), take_u16(input));
    let expected = display.config().window(x, y, width, height);

    match display.set_window(x, y, width, height) {
        Ok(()) => assert!(
            expected.is_some(),
            "accepted a window that `window` rejects"
        ),
        Err(Error::InvalidWindow) => assert!(expected.is_none(), "rejected a valid window"),
        Err(error) => panic!("unexpected error {error:?}"),
    }
}

/// Sends the rest of the input as raw commands: a code, a length byte, then parameters.
fn send_commands(display: &mut Co5300<SpiInterface<FakeSpi<'_>, FakeDc<'_>>>, mut input: &[u8]) {
    while let Some((&code, rest)) = input.split_first() {
        let Some((&length, rest)) = rest.split_first() else {
            return;
        };
        let (params, rest) = rest.split_at(usize::from(length).min(rest.len()));
        // The model may report a datasheet violation, but the fake bus never fails.
        display.write_command(code, params).unwrap();
        input = rest;
    }
}

fuzz_target!(|input: &[u8]| {
    let mut input = input;
    let width = take_u16(&mut input) % MAX_SIDE + 1;
    let height = take_u16(&mut input) % MAX_SIDE + 1;
    let (column_offset, row_offset) = (take_u16(&mut input), take_u16(&mut input));

    let model = RefCell::new(Co5300Model::new(width, height));
    let iface = SpiInterface::new(FakeSpi::new(&model), FakeDc::new(&model));
    let config = Config::new(width, height).with_offset(column_offset, row_offset);
    let mut display = Co5300::new(iface, config);

    check_window(&mut display, &mut input);
    let windows_ok = !model
        .borrow()
        .violations()
        .iter()
        .any(|violation| matches!(violation, Violation::InvalidWindow { .. }));
    assert!(windows_ok, "the driver sent an invalid window");

    send_commands(&mut display, input);
    let model = model.borrow();
    let _ = model.visible_pixel(width - 1, height - 1);
});
