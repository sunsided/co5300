//! An `embedded-graphics` [`DrawTarget`] on the blocking driver.
//!
//! Drawing goes straight to the chip's frame memory: every fill sets a window
//! (`CASET`/`RASET`) and streams the pixels with `RAMWR` and `RAMWRC`, one row per transfer.
//! The host keeps no frame buffer. The target needs the RGB565 pixel format, which
//! [`Co5300::init`] selects by default.
//!
//! ## Text and lines
//!
//! Text, lines and outlines draw single pixels through
//! [`draw_iter`](DrawTarget::draw_iter), and each one becomes a 2 × 2 block costing three bus
//! transfers, so they come out smeared and slow. Draw them into an `embedded-graphics`
//! [`Framebuffer`] instead, the whole display or a band of rows, and blit it with one
//! aligned [`fill_contiguous`](DrawTarget::fill_contiguous), which is exact and fast.
//! `Image` over [`Framebuffer::as_image`] does that:
//!
//! ```rust,ignore
//! use embedded_graphics::framebuffer::{Framebuffer, buffer_size};
//! use embedded_graphics::image::Image;
//! use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_6X10};
//! use embedded_graphics::pixelcolor::{Rgb565, raw::{BigEndian, RawU16}};
//! use embedded_graphics::prelude::*;
//! use embedded_graphics::text::Text;
//!
//! // A 120 x 20 band: even size and even position keep the blit exact.
//! type Band = Framebuffer<Rgb565, RawU16, BigEndian, 120, 20, { buffer_size::<Rgb565>(120, 20) }>;
//! let mut band = Band::new();
//! let style = MonoTextStyle::new(&FONT_6X10, Rgb565::WHITE);
//! Text::new("Hello", Point::new(2, 14), style).draw(&mut band).unwrap(); // Infallible
//! Image::new(&band.as_image(), Point::new(40, 100)).draw(&mut display)?; // one fill_contiguous
//! ```
//!
//! [`Framebuffer`]: https://docs.rs/embedded-graphics/0.8/embedded_graphics/framebuffer/struct.Framebuffer.html
//! [`Framebuffer::as_image`]: https://docs.rs/embedded-graphics/0.8/embedded_graphics/framebuffer/struct.Framebuffer.html#method.as_image
//!
//! ## Alignment
//!
//! The chip accepts only windows with an even start and an even length, in both directions
//! (datasheet sections 7.5.21 and 7.5.22). Areas that do not satisfy this are widened by one
//! pixel on the unaligned sides, and the widened border repeats the nearest drawn pixel.
//! Drawing on even coordinates with even sizes is exact; anything else also paints the
//! neighbouring pixels up to the next 2 × 2 boundary. Single pixels from
//! [`draw_iter`](DrawTarget::draw_iter) become 2 × 2 blocks.

use crate::{Co5300, Error, Interface, PixelFormat};
use co5300_commands::{AddressRange, ColumnAddress, RowAddress};
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Dimensions, OriginDimensions, Size};
use embedded_graphics_core::pixelcolor::Rgb565;
use embedded_graphics_core::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics_core::primitives::Rectangle;

/// The most columns the chip drives (480 sources, datasheet section 1), plus the alignment
/// margin.
const MAX_ROW_PIXELS: usize = 482;

/// One row of RGB565 pixels, two bytes each, MSB first.
type Row = [[u8; 2]; MAX_ROW_PIXELS];

/// A clipped area, in display coordinates, and its aligned window in frame memory.
struct Plan {
    /// The left edge of the drawn area, clipped to the display.
    x0: i32,
    /// The top edge of the drawn area, clipped to the display.
    y0: i32,
    /// The right edge of the drawn area, inclusive, clipped to the display.
    x1: i32,
    /// The bottom edge of the drawn area, inclusive, clipped to the display.
    y1: i32,
    /// The aligned frame memory columns.
    columns: AddressRange,
    /// The aligned frame memory rows.
    rows: AddressRange,
}

impl Plan {
    /// The number of pixels in an aligned row.
    fn row_pixels(&self) -> usize {
        usize::from(self.columns.len())
    }

    /// The display column of the first aligned column.
    fn first_column(&self, column_offset: u16) -> i32 {
        // Both operands are `u16`, so the difference fits an `i32`.
        i32::from(self.columns.start).saturating_sub(i32::from(column_offset))
    }

    /// The position of display column `x` in the aligned row, if it is in the row.
    fn row_index(&self, x: i32, first_column: i32) -> Option<usize> {
        let index = usize::try_from(x.checked_sub(first_column)?).ok()?;
        (index < self.row_pixels()).then_some(index)
    }
}

impl<IFACE: Interface> Co5300<IFACE> {
    /// Clips `area` to the display and widens it to the 2-pixel grid of the frame memory.
    fn plan(&self, area: &Rectangle) -> Result<Option<Plan>, Error<IFACE::Error>> {
        if self.format != PixelFormat::Rgb565 {
            return Err(Error::UnsupportedFormat);
        }

        let clipped = area.intersection(&self.bounding_box());
        let Some(bottom_right) = clipped.bottom_right() else {
            return Ok(None);
        };
        let (x0, y0) = (clipped.top_left.x, clipped.top_left.y);
        let (x1, y1) = (bottom_right.x, bottom_right.y);

        // In frame memory coordinates, round the start down and the end up to the grid.
        let column_offset = i32::from(self.config.column_offset);
        let row_offset = i32::from(self.config.row_offset);
        let align = |start: i32, end: i32, offset: i32| -> Option<AddressRange> {
            let start = u16::try_from(start.checked_add(offset)? & !1_i32).ok()?;
            let end = u16::try_from(end.checked_add(offset)? | 1_i32).ok()?;
            let range = AddressRange::new(start, end);
            range.is_valid().then_some(range)
        };

        let columns = align(x0, x1, column_offset).ok_or(Error::InvalidWindow)?;
        let rows = align(y0, y1, row_offset).ok_or(Error::InvalidWindow)?;

        if usize::from(columns.len()) > MAX_ROW_PIXELS {
            return Err(Error::InvalidWindow);
        }

        Ok(Some(Plan {
            x0,
            y0,
            x1,
            y1,
            columns,
            rows,
        }))
    }

    /// Sets the window of a plan, in frame memory coordinates.
    fn set_plan_window(&mut self, plan: &Plan) -> Result<(), Error<IFACE::Error>> {
        self.send(&ColumnAddress(plan.columns))?;
        self.send(&RowAddress(plan.rows))
    }

    /// Sends a row, as the first memory write or a continuation.
    fn send_row(&mut self, row: &[u8], first: &mut bool) -> Result<(), Error<IFACE::Error>> {
        if core::mem::take(first) {
            self.write_pixels(row)
        } else {
            self.write_pixels_continue(row)
        }
    }

    /// How often the row at display line `y` is sent: once, plus once more for each
    /// alignment margin it fills.
    fn repeats(&self, plan: &Plan, y: i32) -> usize {
        // Frame memory rows are `u16` and display rows are clipped to the `u16` height, so
        // the comparisons happen in display rows and cannot overflow.
        let row_offset = i32::from(self.config.row_offset);
        let top_margin = i32::from(plan.rows.start).saturating_sub(row_offset) < plan.y0;
        let bottom_margin = i32::from(plan.rows.end).saturating_sub(row_offset) > plan.y1;
        let margins = usize::from(y == plan.y0 && top_margin)
            .saturating_add(usize::from(y == plan.y1 && bottom_margin));
        margins.saturating_add(1)
    }

    /// Sends the first `pixels` of `row` `count` times.
    fn send_rows(
        &mut self,
        row: &Row,
        pixels: usize,
        count: usize,
        first: &mut bool,
    ) -> Result<(), Error<IFACE::Error>> {
        let row = row
            .get(..pixels)
            .ok_or(Error::InvalidWindow)?
            .as_flattened();
        for _ in 0..count {
            self.send_row(row, first)?;
        }

        Ok(())
    }
}

/// Copies the pixel at `from` to `to` within `row`; positions outside the row are ignored.
fn repeat_pixel(row: &mut Row, from: Option<usize>, to: usize) {
    let pixel = from.and_then(|from| row.get(from).copied());
    if let (Some(pixel), Some(target)) = (pixel, row.get_mut(to)) {
        *target = pixel;
    }
}

/// Encodes a color as the two RGB565 bytes the chip expects, MSB first.
fn to_bytes(color: Rgb565) -> [u8; 2] {
    RawU16::from(color).into_inner().to_be_bytes()
}

impl<IFACE> OriginDimensions for Co5300<IFACE> {
    fn size(&self) -> Size {
        Size::new(self.config.width.into(), self.config.height.into())
    }
}

impl<IFACE: Interface> DrawTarget for Co5300<IFACE> {
    type Color = Rgb565;
    type Error = Error<IFACE::Error>;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            self.fill_solid(&Rectangle::new(point, Size::new(1, 1)), color)?;
        }

        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let Some(plan) = self.plan(area)? else {
            return Ok(());
        };
        self.set_plan_window(&plan)?;

        let mut row: Row = [[0; 2]; MAX_ROW_PIXELS];
        let row_pixels = plan.row_pixels();
        let first_column = plan.first_column(self.config.column_offset);
        let width = usize::try_from(area.size.width).unwrap_or(usize::MAX);
        let mut colors = colors.into_iter();
        let mut first = true;

        for y in area.rows() {
            if y < plan.y0 || y > plan.y1 {
                colors.by_ref().take(width).for_each(drop);
                continue;
            }

            for (x, color) in area.columns().zip(colors.by_ref().take(width)) {
                let slot = (plan.x0..=plan.x1)
                    .contains(&x)
                    .then(|| plan.row_index(x, first_column))
                    .flatten()
                    .and_then(|i| row.get_mut(i));
                if let Some(slot) = slot {
                    *slot = to_bytes(color);
                }
            }

            // Repeat the edge pixels into the alignment margins.
            repeat_pixel(&mut row, plan.row_index(plan.x0, first_column), 0);
            let last = row_pixels.saturating_sub(1);
            repeat_pixel(&mut row, plan.row_index(plan.x1, first_column), last);

            let repeats = self.repeats(&plan, y);
            self.send_rows(&row, row_pixels, repeats, &mut first)?;
        }

        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let Some(plan) = self.plan(area)? else {
            return Ok(());
        };
        self.set_plan_window(&plan)?;

        let row: Row = [to_bytes(color); MAX_ROW_PIXELS];
        let mut first = true;
        let rows = usize::from(plan.rows.len());
        self.send_rows(&row, plan.row_pixels(), rows, &mut first)
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        self.fill_solid(&self.bounding_box(), color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_is_msb_first() {
        assert_eq!(to_bytes(Rgb565::new(31, 0, 0)), [0xF8, 0x00]);
        assert_eq!(to_bytes(Rgb565::new(0, 63, 0)), [0x07, 0xE0]);
        assert_eq!(to_bytes(Rgb565::new(0, 0, 31)), [0x00, 0x1F]);
    }
}
