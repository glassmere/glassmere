//! A pixmap to paint into, the frame's or a layer's, and how logical
//! coordinates land on its pixels. Every draw takes one.
use crate::skia::toward;
use glassmere_scene::{Rect, pixel_rect};
use tiny_skia::{FillRule, Mask, PathSegment, Pixmap, Point, Transform};

/// Somewhere to paint. Its pixels are premultiplied in linear light and stored
/// sRGB-encoded, which is what an `Rgba8UnormSrgb` target on the GPU holds; on
/// an opaque surface that is plain sRGB.
pub(crate) struct Surface {
    pub(crate) pixmap: Pixmap,
    /// Logical position of the pixmap's corner, and pixels per logical pixel.
    pub(crate) origin: [f32; 2],
    pub(crate) scale: f32,
    /// The only pixels that may be painted: x, y, width, height. A damaged
    /// frame keeps everything outside what it cleared.
    pub(crate) confine: [u32; 4],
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
    pub(crate) fn whole_pixels(&self, rect: Rect) -> [u32; 4] {
        pixel_rect(rect, self.origin, self.scale, self.size())
    }

    /// `whole_pixels`, of which only those that may be painted.
    pub(crate) fn pixels(&self, rect: Rect) -> [u32; 4] {
        let [x, y, width, height] = self.whole_pixels(rect);
        let [left, top, across, down] = self.confine;
        let (x0, y0) = (x.max(left), y.max(top));
        [
            x0,
            y0,
            (x + width).min(left + across).saturating_sub(x0),
            (y + height).min(top + down).saturating_sub(y0),
        ]
    }

    /// The coverage of `path` in the `visible` pixels, one byte each.
    ///
    /// tiny-skia cuts curves and slanted lines at the edges of the mask it
    /// fills, which changes their coverage a little. So the mask also holds,
    /// whole, every one of them that comes near the visible pixels, and the
    /// visible part is copied out: a damaged frame then covers a pixel as a
    /// whole frame does, at the cost of what is near it.
    pub(crate) fn mask(
        &self,
        visible: [u32; 4],
        path: &tiny_skia::Path,
        rule: FillRule,
        anti_alias: bool,
    ) -> Option<Mask> {
        let [x0, y0, x1, y1] = self.uncut(visible, path);
        let whole = [x0, y0, x1 - x0, y1 - y0];
        let mut filled = Mask::new(whole[2], whole[3])?;
        filled.fill_path(path, rule, anti_alias, toward(self.transform(), whole));
        if whole == visible {
            return Some(filled);
        }
        let mut mask = Mask::new(visible[2], visible[3])?;
        let rows = mask.data_mut().chunks_exact_mut(visible[2] as usize);
        for (row, line) in rows.enumerate() {
            let start = (visible[1] - y0) as usize + row;
            let start = start * whole[2] as usize + (visible[0] - x0) as usize;
            line.copy_from_slice(&filled.data()[start..start + line.len()]);
        }
        Some(mask)
    }

    /// The left, top, right and bottom pixels of a mask that holds the
    /// `visible` ones and every curve and slanted line of `path` that comes
    /// within a pixel of them, as far as the surface goes.
    fn uncut(&self, visible: [u32; 4], path: &tiny_skia::Path) -> [u32; 4] {
        let bounds = path.bounds();
        let [x, y, width, height] = self.whole_pixels(Rect {
            x: bounds.left(),
            y: bounds.top(),
            width: bounds.width(),
            height: bounds.height(),
        });
        let (from, to) = ([x, y], [x + width, y + height]);
        let seen = [
            visible[0],
            visible[1],
            visible[0] + visible[2],
            visible[1] + visible[3],
        ];
        let mut held = seen;
        let mut whole = false;
        let mut hold = |points: &[Point]| {
            let mut low = [f32::INFINITY; 2];
            let mut high = [f32::NEG_INFINITY; 2];
            for point in points {
                for (axis, value) in [point.x, point.y].into_iter().enumerate() {
                    let at = (value - self.origin[axis]) * self.scale;
                    low[axis] = low[axis].min(at);
                    high[axis] = high[axis].max(at);
                }
            }
            let near = (0..2).all(|axis| {
                high[axis] >= seen[axis] as f32 - 1.0 && low[axis] <= seen[axis + 2] as f32 + 1.0
            });
            if !near {
                return;
            }
            // tiny-skia cuts a curve that turns back wherever the mask is
            // smaller than the path, and where the surface cuts one depends
            // on the corner of the mask.
            let turns = |of: fn(&Point) -> f32| {
                !points.is_sorted_by(|a, b| of(a) <= of(b))
                    && !points.is_sorted_by(|a, b| of(a) >= of(b))
            };
            whole |= points.len() > 2 && (turns(|point| point.x) || turns(|point| point.y));
            // A pixel to spare, for the rounding of the move to the mask.
            for axis in 0..2 {
                whole |= low[axis] < from[axis] as f32 || high[axis] > to[axis] as f32;
                let start = (low[axis].floor() - 1.0).max(from[axis] as f32) as u32;
                let end = (high[axis].ceil() + 1.0).min(to[axis] as f32) as u32;
                held[axis] = held[axis].min(start);
                held[axis + 2] = held[axis + 2].max(end);
            }
        };
        let mut last = Point::zero();
        let mut start = Point::zero();
        // A fill closes what is left open, so that edge counts as well.
        for segment in path.segments().chain([PathSegment::Close]) {
            if matches!(segment, PathSegment::MoveTo(_) | PathSegment::Close)
                && last.x != start.x
                && last.y != start.y
            {
                hold(&[last, start]);
            }
            last = match segment {
                PathSegment::MoveTo(to) => {
                    start = to;
                    to
                }
                PathSegment::LineTo(to) => {
                    if last.x != to.x && last.y != to.y {
                        hold(&[last, to]);
                    }
                    to
                }
                PathSegment::QuadTo(control, to) => {
                    hold(&[last, control, to]);
                    to
                }
                PathSegment::CubicTo(first, second, to) => {
                    hold(&[last, first, second, to]);
                    to
                }
                PathSegment::Close => start,
            };
        }
        if whole {
            for axis in 0..2 {
                held[axis] = held[axis].min(from[axis]);
                held[axis + 2] = held[axis + 2].max(to[axis]);
            }
        }
        held
    }
}
