//! Property tests of the window path: `Config::window` against the datasheet rule, and
//! `set_window` plus `write_pixels` against the frame memory of the model.

use co5300::commands::AddressRange;
use co5300::{Co5300, Config, SpiInterface};
use co5300_sim::{Co5300Model, FakeDc, FakeDelay, FakeReset, FakeSpi};
use core::cell::RefCell;
use proptest::prelude::*;

/// The panel width of the model, even so that the last column can end a window.
const WIDTH: u16 = 16;

/// The panel height of the model.
const HEIGHT: u16 = 12;

/// Returns a start below `limit` and a length of at least 1 that ends at or before `limit`.
fn span(limit: u16) -> impl Strategy<Value = (u16, u16)> {
    (0..limit).prop_flat_map(move |start| (Just(start), 1..=limit.saturating_sub(start)))
}

/// Returns a span inside `limit` lines with an even start and an even length.
fn aligned_span(limit: u16) -> impl Strategy<Value = (u16, u16)> {
    span(limit.div_euclid(2))
        .prop_map(|(start, length)| (start.saturating_mul(2), length.saturating_mul(2)))
}

/// Returns an aligned window inside the panel: even origin, even size, at least 2 × 2.
fn aligned_window() -> impl Strategy<Value = (u16, u16, u16, u16)> {
    (aligned_span(WIDTH), aligned_span(HEIGHT))
        .prop_map(|((x, width), (y, height))| (x, y, width, height))
}

/// Returns a window inside a 410 × 502 panel, aligned or not.
fn inside_window() -> impl Strategy<Value = (u16, u16, u16, u16)> {
    (span(410), span(502)).prop_map(|((x, width), (y, height))| (x, y, width, height))
}

proptest! {
    /// `window` never panics, for any offset, and what it accepts is a valid window at the
    /// offset position.
    #[test]
    fn window_never_panics(
        (x, y, width, height) in inside_window(),
        (column_offset, row_offset) in any::<(u16, u16)>(),
    ) {
        let config = Config::new(410, 502).with_offset(column_offset, row_offset);
        if let Some((columns, rows)) = config.window(x, y, width, height) {
            prop_assert!(columns.is_valid() && rows.is_valid());
            prop_assert_eq!(columns.len(), width);
            prop_assert_eq!(rows.len(), height);
            prop_assert_eq!(columns.start.checked_sub(column_offset), Some(x));
            prop_assert_eq!(rows.start.checked_sub(row_offset), Some(y));
        }
    }

    /// Pixels written to an aligned window land in that window and nowhere else.
    #[test]
    fn pixels_fill_the_window((x, y, width, height) in aligned_window()) {
        let model = RefCell::new(Co5300Model::new(WIDTH, HEIGHT));
        let iface = SpiInterface::new(FakeSpi::new(&model), FakeDc::new(&model));
        let mut display = Co5300::new(iface, Config::new(WIDTH, HEIGHT));
        let mut delay = FakeDelay::new(&model);
        co5300::reset(&mut FakeReset::new(&model), &mut delay).unwrap();
        display.init(&mut delay, &[]).unwrap();

        let count = usize::from(width).saturating_mul(usize::from(height));
        display.set_window(x, y, width, height).unwrap();
        display.write_pixels(&[0xF8, 0x00].repeat(count)).unwrap();

        let model = model.borrow();
        prop_assert!(model.violations().is_empty(), "{:?}", model.violations());
        for row in 0..HEIGHT {
            for column in 0..WIDTH {
                let inside = (x..x.saturating_add(width)).contains(&column)
                    && (y..y.saturating_add(height)).contains(&row);
                let expected = if inside { 0xFF_00_00 } else { 0 };
                prop_assert_eq!(model.pixel(column, row), expected, "pixel ({}, {})", column, row);
            }
        }
    }
}

/// The ranges of the full panel are the datasheet's reset default plus the panel size.
#[test]
fn full_panel_window() {
    assert_eq!(
        Config::new(WIDTH, HEIGHT).window(0, 0, WIDTH, HEIGHT),
        Some((
            AddressRange::new(0, WIDTH - 1),
            AddressRange::new(0, HEIGHT - 1)
        ))
    );
}
