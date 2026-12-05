//! A pixmap to paint into, the frame's or a layer's, and how logical
//! coordinates land on its pixels. Every draw takes one.
use glassmere_scene::Rect;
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
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return [0; 4];
        }
        let size = self.size();
        let edge = |value: f32, axis: usize, up: bool| {
            let pixel = (value - self.origin[axis]) * self.scale;
            let pixel = if up { pixel.ceil() } else { pixel.floor() };
            pixel.max(0.0).min(size[axis] as f32) as u32
        };
        let (x, y) = (edge(rect.x, 0, false), edge(rect.y, 1, false));
        let right = edge(rect.x + rect.width, 0, true);
        let bottom = edge(rect.y + rect.height, 1, true);
        [x, y, right.saturating_sub(x), bottom.saturating_sub(y)]
    }
}
