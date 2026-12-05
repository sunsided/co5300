//! Pixel decoding and the idle mode color reduction.

use co5300_commands::PixelFormat;

/// Decodes the bytes of one pixel in `format` into `0x00RRGGBB`, swapping red and blue for
/// BGR order. Returns `None` for a format the model does not decode or a wrong byte count.
pub(crate) fn decode(format: PixelFormat, bytes: &[u8], bgr: bool) -> Option<u32> {
    let [r, g, b] = match (format, bytes) {
        (PixelFormat::Rgb565, &[high, low]) => rgb565(high, low),
        // Six bits in the upper bits of each byte (section 5.2.2, "RGB666").
        (PixelFormat::Rgb666, &[r, g, b]) => [r | r >> 6_u32, g | g >> 6_u32, b | b >> 6_u32],
        (PixelFormat::Rgb888, &[r, g, b]) => [r, g, b],
        _ => return None,
    };

    let [r, b] = if bgr { [b, r] } else { [r, b] };
    Some(u32::from_be_bytes([0, r, g, b]))
}

/// Expands an RGB565 pixel, sent MSB first, to eight bits per channel by repeating the
/// upper bits.
fn rgb565(high: u8, low: u8) -> [u8; 3] {
    let red = high & 0xF8;
    let green = (high << 5_u32) | ((low >> 3_u32) & 0x1C);
    let blue = low << 3_u32;
    [
        red | red >> 5_u32,
        green | green >> 6_u32,
        blue | blue >> 5_u32,
    ]
}

/// Reduces each channel of `color` to its MSB, as full or no intensity (Idle mode).
pub(crate) fn idle(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let full = |channel: u8| if channel & 0x80 == 0 { 0 } else { 0xFF };
    u32::from_be_bytes([0, full(r), full(g), full(b)])
}
