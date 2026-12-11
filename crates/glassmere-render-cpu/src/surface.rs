//! A pixmap to paint into, the frame's or a layer's, and how logical
//! coordinates land on its pixels. Every draw takes one.
use glassmere_scene::{Rect, pixel_rect};
use tiny_skia::{Pixmap, Transform};

/// Somewhere to paint. Its pixels are premultiplied in linear light and stored
/// sRGB-encoded, which is what an `Rgba8UnormSrgb` target on the GPU holds; on
/// an opaque surface that is plain sRGB.
pub(crate) struct Surface {
    pub(crate) pixmap: Pixmap,
    /// Logical position of the pixmap's corner, and pixels per logical pixel.
    pub(crate) origin: [f32; 2],
    pub(crate) scale: f32,
}

impl Surface {
    pub(crate) fn size(&self) -> [u32; 2] {
        [self.pixmap.width(), self.pixmap.height()]
    }

    /// Logical coordinates to this surface's pixels.
    pub(crate) fn transform(&self) -> Transform {
        Transform::from_row(
            self.scale,
            0.0,
            0.0,
            self.scale,
            -self.origin[0] * self.scale,
            -self.origin[1] * self.scale,
        )
    }

    /// The pixels a logical rectangle touches: x, y, width, height. The same
    /// rounding as the GPU's scissor rectangles.
    pub(crate) fn pixels(&self, rect: Rect) -> [u32; 4] {
        pixel_rect(rect, self.origin, self.scale, self.size())
    }
}
