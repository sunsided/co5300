//! Kani proof harnesses. Built only under `cargo kani`.
//!
//! [`Config::window`] turns caller input into the `CASET`/`RASET` parameters. The harness
//! covers every geometry, offset and window: no input panics, and every accepted window is
//! inside the display and valid for the chip.

use crate::Config;

/// `window` never panics, and an accepted window is valid, inside the display and at the
/// offset position.
#[kani::proof]
fn window_is_total_and_valid() {
    let config = Config::new(kani::any(), kani::any()).with_offset(kani::any(), kani::any());
    let (x, y, width, height) = (kani::any(), kani::any(), kani::any(), kani::any());

    if let Some((columns, rows)) = config.window(x, y, width, height) {
        assert!(columns.is_valid() && rows.is_valid(), "valid ranges");
        assert_eq!(columns.len(), width, "all columns");
        assert_eq!(rows.len(), height, "all rows");
        assert_eq!(
            u32::from(columns.start),
            u32::from(x) + u32::from(config.column_offset),
            "x"
        );
        assert_eq!(
            u32::from(rows.start),
            u32::from(y) + u32::from(config.row_offset),
            "y"
        );
        assert!(
            u32::from(x) + u32::from(width) <= u32::from(config.width),
            "inside"
        );
        assert!(
            u32::from(y) + u32::from(height) <= u32::from(config.height),
            "inside"
        );
    }
}
