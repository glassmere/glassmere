//! A frame from start to end: the target and its damage, the walk over the
//! display list with its clip and layer stacks, and the composite of a layer
//! onto its parent. The draws the walk hands out to are in other modules.
use crate::photo;
use crate::skia::{affine, drawn_bounds, rounded, skia_dash, skia_path, skia_stroke, toward};
use crate::surface::Surface;
use crate::text_memo::{TextMemo, ensure_text, text_bytes};
use crate::{CpuRenderer, GLYPH_IMAGES, MAX_SIDE};
use glassmere_scene::{
    Affine, Brush, Color, Fill, Path, Point, Primitive, Rect, Scene, Stroke, add_damage,
};
use glassmere_text::TextKey;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::time::Instant;
use tiny_skia::{FillRule, FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

/// `std::time::Instant::now()` panics on `wasm32-unknown-unknown`, so the
/// frame time is zero there.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[derive(Clone, Copy)]
struct Instant;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
impl Instant {
    fn now() -> Self {
        Self
    }

    fn elapsed(self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

struct LayerFrame {
    clip_depth: usize,
    /// `None` draws inline: full opacity, no transform, or nothing visible.
    composite: Option<Composite>,
}

struct Composite {
    /// 0..=255.
    opacity: u32,
    /// Child pixels to parent pixels.
    transform: Transform,
    /// Where the child's corner lands when nothing turns or scales it, in
    /// whole pixels: the child is then copied rather than resampled.
    offset: Option<[i32; 2]>,
    /// The parent's pixels the composite may touch: x, y, width, height.
    clip: [u32; 4],
    /// `clip` as a whole frame has it. A turned or scaled layer is resampled
    /// into these, so that a damaged frame samples it alike.
    whole: [u32; 4],
}

/// How a layer lands in `surface`, its parent, within `clip`, and the surface
/// it paints on. `None` when nothing of it would show.
fn begin_composite(
    surface: &Surface,
    clip: Rect,
    bounds: Rect,
    opacity: f32,
    transform: &Affine,
    cap: [u32; 2],
) -> Option<(Composite, Surface)> {
    let (origin, scale) = (surface.origin, surface.scale);
    // Snapped to the parent's pixel grid, so an untransformed
    // composite maps pixels onto pixels one to one.
    let x = ((bounds.x - origin[0]) * scale).floor();
    let y = ((bounds.y - origin[1]) * scale).floor();
    let width = (((bounds.x + bounds.width - origin[0]) * scale).ceil() - x).max(1.0);
    let height = (((bounds.y + bounds.height - origin[1]) * scale).ceil() - y).max(1.0);
    let fit = (cap[0] as f32 / width).min(cap[1] as f32 / height).min(1.0);
    let size = [
        ((width * fit).ceil() as u32).clamp(1, cap[0]),
        ((height * fit).ceil() as u32).clamp(1, cap[1]),
    ];
    let child_origin = [origin[0] + x / scale, origin[1] + y / scale];
    let child_scale = scale * fit;
    let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|[u, v]: [f32; 2]| {
        transform.apply(Point {
            x: child_origin[0] + u * size[0] as f32 / child_scale,
            y: child_origin[1] + v * size[1] as f32 / child_scale,
        })
    });
    let fold = |pick: fn(Point) -> f32, by: fn(f32, f32) -> f32, from: f32| {
        corners.iter().map(|corner| pick(*corner)).fold(from, by)
    };
    let (left, top) = (
        fold(|p| p.x, f32::min, f32::INFINITY),
        fold(|p| p.y, f32::min, f32::INFINITY),
    );
    let covered = Rect {
        x: left,
        y: top,
        width: fold(|p| p.x, f32::max, f32::NEG_INFINITY) - left,
        height: fold(|p| p.y, f32::max, f32::NEG_INFINITY) - top,
    };
    // The clip at the push bounds the composite; turned groups
    // are bounded by their bounding box.
    let composite_clip = surface.pixels(clip.intersect(covered));
    let whole = surface.whole_pixels(clip.intersect(covered));
    let visible = opacity > 0.0
        && bounds.width > 0.0
        && bounds.height > 0.0
        && composite_clip[2] > 0
        && composite_clip[3] > 0;
    let child = visible.then(|| Pixmap::new(size[0], size[1])).flatten()?;
    let moved = fit == 1.0
        && transform.a == 1.0
        && transform.b == 0.0
        && transform.c == 0.0
        && transform.d == 1.0;
    let landing = [x + transform.e * scale, y + transform.f * scale];
    let composite = Composite {
        opacity: (opacity.min(1.0) * 255.0).round() as u32,
        transform: Transform::from_scale(1.0 / child_scale, 1.0 / child_scale)
            .post_translate(child_origin[0], child_origin[1])
            .post_concat(affine(*transform))
            .post_concat(surface.transform()),
        offset: (moved && landing.iter().all(|at| at.fract() == 0.0))
            .then(|| landing.map(|at| at as i32)),
        clip: composite_clip,
        whole,
    };
    // A pixmap per layer per frame. Pool them by size,
    // as the GPU renderer does, if animations show it in a profile.
    let surface = Surface {
        confine: [0, 0, size[0], size[1]],
        pixmap: child,
        origin: child_origin,
        scale: child_scale,
    };
    Some((composite, surface))
}

impl CpuRenderer {
    /// Paints the whole scene. See `render_damaged`, which this calls with
    /// nothing to reuse.
    pub fn render(
        &mut self,
        physical_size: [u32; 2],
        scale: f32,
        scene: &Scene,
        clear: Color,
    ) -> &[u8] {
        self.render_damaged(physical_size, scale, scene, clear, &[])
    }

    /// Paints the scene in display-list order and returns RGBA8,
    /// `physical_size[0] * physical_size[1] * 4` bytes in row order. `clear`
    /// should be opaque; over a translucent one the result is premultiplied.
    /// Scene geometry is in logical pixels and `scale` is physical pixels per
    /// logical pixel. An empty or unusable target gives an empty slice.
    ///
    /// `damage` is the logical rectangles that changed since the frame this
    /// renderer painted last. Everything else keeps the pixels it had, so a
    /// caret that blinks in a large window costs the caret. Give `&[]` when
    /// anything else drew over the window, or when its previous picture is
    /// not this renderer's last frame, and the whole scene is painted.
    pub fn render_damaged(
        &mut self,
        physical_size: [u32; 2],
        scale: f32,
        scene: &Scene,
        clear: Color,
        damage: &[Rect],
    ) -> &[u8] {
        let started = Instant::now();
        let usable = !physical_size.contains(&0) && scale.is_finite() && scale > 0.0;
        let pixmap = match self.target.take() {
            Some(pixmap) if [pixmap.width(), pixmap.height()] == physical_size => Some(pixmap),
            _ if usable => Pixmap::new(physical_size[0], physical_size[1]),
            _ => None,
        };
        let Some(pixmap) = pixmap.filter(|_| usable) else {
            self.painted = None;
            return &[];
        };
        // Only a frame this renderer painted at the same size and scale can
        // be painted over rather than replaced.
        let kept = self.painted == Some((physical_size, scale.to_bits()));
        // Painting over the last frame: only what the damage shows is drawn.
        let partial = kept && !damage.is_empty();
        let viewport = Rect {
            x: 0.0,
            y: 0.0,
            width: physical_size[0] as f32 / scale,
            height: physical_size[1] as f32 / scale,
        };
        let regions = if partial {
            let mut regions = Vec::new();
            for &rect in damage {
                add_damage(&mut regions, rect);
            }
            regions
        } else {
            vec![viewport]
        };
        // The target is out of the renderer until the frame is painted, so a
        // frame that unwinds must not leave it saying that the target holds
        // the last picture.
        self.painted = None;
        self.stats.frames += 1;
        self.stats.layers = 0;
        self.stats.glyphs = 0;
        if self.swash.image_cache.len() > GLYPH_IMAGES {
            self.swash.image_cache.clear();
        }
        let mut root = Surface {
            pixmap,
            origin: [0.0; 2],
            scale,
            confine: [0, 0, physical_size[0], physical_size[1]],
        };
        self.stats.redrawn = 0;
        let stride = root.pixmap.width() as usize * 4;
        let clear = [clear.0, clear.1, clear.2, clear.3];
        for region in regions {
            // Clearing only the damaged pixels is what keeps the rest.
            root.confine = [0, 0, physical_size[0], physical_size[1]];
            let cleared = root.pixels(region);
            // At a fractional scale a pixel at the edge of the region is
            // shared with what lies outside it, so the scene is clipped to the
            // cleared pixels and not to the region.
            root.confine = cleared;
            self.stats.redrawn += u64::from(cleared[2]) * u64::from(cleared[3]);
            let data = root.pixmap.data_mut();
            for row in 0..cleared[3] {
                let start = (cleared[1] + row) as usize * stride + cleared[0] as usize * 4;
                for pixel in &mut data[start..].as_chunks_mut::<4>().0[..cleared[2] as usize] {
                    *pixel = clear;
                }
            }
            root = self.paint(scene, viewport, root, partial);
        }
        self.painted = Some((physical_size, scale.to_bits()));
        // A frame painted in part leaves the text cache alone, so text
        // that has gone is still in it. When that has let it grow well past
        // what the last whole frame needed, the next frame is painted whole,
        // which clears it out. So is the frame after one that has left the
        // cache with more bytes of text than the last whole frame held, by a
        // margin. Text is shaped for the layout before the frame is painted,
        // so the cache is looked at rather than the text the frame painted.
        if partial && self.text_cache.end_partial_frame(&self.text) {
            self.painted = None;
        }
        let frame = self.stats.frames;
        photo::retire(&mut self.rasters, frame, self.photo_budget);
        self.settled
            .retain(|_, used| frame.saturating_sub(*used) < photo::PHOTO_IDLE_FRAMES);
        self.stats.render = started.elapsed();
        self.target.insert(root.pixmap).data()
    }

    /// `viewport` is the whole target in logical pixels; a damaged frame
    /// confines the root surface instead.
    ///
    /// A `partial` frame is painted over the last one. Text and paths
    /// outside the region are then not looked at, where a whole frame looks
    /// at every text to know which shaped text it can let go of.
    fn paint(&mut self, scene: &Scene, viewport: Rect, root: Surface, partial: bool) -> Surface {
        // Oversized layers render at a lower resolution, as on the GPU; one no
        // larger than the window never does.
        let cap = root
            .size()
            .map(|side| side.saturating_mul(2).min(MAX_SIDE.max(side)));
        // Every draw is clipped, so bounding the stack bounds the frame.
        let mut clips = vec![viewport];
        let mut surfaces = vec![root];
        let mut frames: Vec<LayerFrame> = Vec::new();
        // Out of the renderer for the length of a whole frame and back at its
        // end, so that a frame that unwinds leaves a memo that knows nothing
        // about what it left in the cache.
        let mut memo = (!partial).then(|| {
            let mut memo = std::mem::take(&mut self.text_memo);
            memo.begin();
            memo
        });
        let mut held = 0;
        let close = Primitive::PopLayer;
        let mut primitives = scene.primitives.iter();
        loop {
            let primitive = match primitives.next() {
                Some(primitive) => primitive,
                None if frames.is_empty() => break,
                // Layers left open still composite.
                None => &close,
            };
            let clip = *clips.last().unwrap();
            let surface = surfaces.last_mut().unwrap();
            match primitive {
                Primitive::PushClip(rect) => clips.push(clip.intersect(*rect)),
                Primitive::PopClip => {
                    if clips.len() > frames.last().map_or(1, |frame| frame.clip_depth + 1) {
                        clips.pop();
                    }
                }
                Primitive::PushLayer {
                    bounds,
                    opacity,
                    transform,
                } => {
                    let mut frame = LayerFrame {
                        clip_depth: clips.len(),
                        composite: None,
                    };
                    if *opacity >= 1.0 && transform.is_identity() {
                        clips.push(clip.intersect(*bounds));
                        frames.push(frame);
                        continue;
                    }
                    let Some((composite, child)) =
                        begin_composite(surface, clip, *bounds, *opacity, transform, cap)
                    else {
                        // Invisible: an empty clip culls the content.
                        clips.push(Rect {
                            x: 0.0,
                            y: 0.0,
                            width: 0.0,
                            height: 0.0,
                        });
                        frames.push(frame);
                        continue;
                    };
                    frame.composite = Some(composite);
                    frames.push(frame);
                    clips.push(*bounds);
                    self.stats.layers += 1;
                    surfaces.push(child);
                }
                Primitive::PopLayer => {
                    let Some(frame) = frames.pop() else {
                        continue;
                    };
                    clips.truncate(frame.clip_depth);
                    let Some(composite) = frame.composite else {
                        continue;
                    };
                    self.end_composite(&mut surfaces, &composite);
                }
                Primitive::Text { rect, color, .. }
                | Primitive::StyledText { rect, color, .. }
                | Primitive::RichText { rect, color, .. } => {
                    let visible = surface.pixels(clip.intersect(*rect));
                    if partial && (visible[2] == 0 || visible[3] == 0) {
                        continue;
                    }
                    let owned;
                    let key: &TextKey = match memo.as_mut() {
                        Some(memo) => {
                            held += text_bytes(primitive);
                            memo.key(&mut self.text, primitive)
                        }
                        None => {
                            owned = ensure_text(&mut self.text, primitive);
                            &owned
                        }
                    };
                    if visible[2] > 0 && visible[3] > 0 {
                        self.glyphs(surface, key, *rect, visible, *color);
                    }
                }
                _ => self.draw(surface, clip, primitive),
            }
        }
        if let Some(memo) = memo {
            self.keep_text_memo(memo, held);
        }
        surfaces.swap_remove(0)
    }

    /// Gives the memo of a whole frame back to the renderer, with the text
    /// the frame left in the cache and its `held` bytes.
    fn keep_text_memo(&mut self, mut memo: TextMemo, held: usize) {
        memo.finish(&mut self.text);
        self.text_cache.end_whole_frame(&self.text, held);
        self.text_memo = memo;
    }

    /// Draws a primitive that paints straight onto `surface`, within `clip`.
    fn draw(&mut self, surface: &mut Surface, clip: Rect, primitive: &Primitive) {
        match primitive {
            Primitive::Quad {
                rect,
                color,
                radius,
            } => {
                let visible = surface.pixels(clip.intersect(*rect));
                if visible[2] > 0 && visible[3] > 0 && color.3 > 0 {
                    self.quad(surface, visible, *rect, *color, *radius);
                }
            }
            Primitive::RoundedQuad {
                rect,
                color,
                corners,
            } => {
                let visible = surface.pixels(clip.intersect(*rect));
                if visible[2] > 0 && visible[3] > 0 && color.3 > 0 {
                    self.rounded_quad(surface, visible, *rect, *color, *corners);
                }
            }
            Primitive::Image {
                rect,
                image,
                source,
                tint,
                radius,
            } => {
                let visible = surface.pixels(clip.intersect(*rect));
                if visible[2] > 0 && visible[3] > 0 && source.width != 0.0 && source.height != 0.0 {
                    self.image(surface, visible, *rect, image, *source, *tint, *radius);
                }
            }
            Primitive::Gradient {
                rect,
                radius,
                from,
                to,
                stops,
                radial,
            } => {
                let visible = surface.pixels(clip.intersect(*rect));
                if visible[2] > 0
                    && visible[3] > 0
                    && stops.len() >= 2
                    && let Some(shape) = rounded(*rect, *radius)
                {
                    self.gradient(
                        surface,
                        visible,
                        *rect,
                        &shape,
                        FillRule::Winding,
                        *from,
                        *to,
                        stops,
                        *radial,
                        // A hairline keeps the part of a pixel it covers.
                        *radius > 0.0 || rect.width.min(rect.height) * surface.scale < 1.0,
                    );
                }
            }
            Primitive::Shadow {
                rect,
                radius,
                color,
                blur,
                spread,
                offset,
                inset,
            } => {
                // A blur reaches about three standard deviations out; an
                // inset shadow never leaves the rectangle it darkens.
                let touched = if *inset {
                    *rect
                } else {
                    let reach = 3.0 * blur.max(0.0);
                    let half = [
                        (rect.width / 2.0 + spread).max(0.0),
                        (rect.height / 2.0 + spread).max(0.0),
                    ];
                    Rect {
                        x: rect.x + rect.width / 2.0 + offset.x - half[0] - reach,
                        y: rect.y + rect.height / 2.0 + offset.y - half[1] - reach,
                        width: (half[0] + reach) * 2.0,
                        height: (half[1] + reach) * 2.0,
                    }
                };
                let visible = surface.pixels(clip.intersect(touched));
                if visible[2] > 0 && visible[3] > 0 && color.3 > 0 {
                    self.shadow(
                        surface, visible, *rect, *radius, *color, *blur, *spread, *offset, *inset,
                    );
                }
            }
            // Whatever draws these knows its own renderer; this one does
            // not, and leaves the rectangle as it is.
            Primitive::Custom { .. } => {}
            Primitive::Path { path, fill, stroke } => {
                self.path(surface, clip, path, fill.as_ref(), stroke.as_ref());
            }
            _ => debug_assert!(false, "unhandled primitive {primitive:?}"),
        }
    }

    /// Fills and strokes a path.
    fn path(
        &mut self,
        surface: &mut Surface,
        clip: Rect,
        path: &Path,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
    ) {
        // Outside the clip nothing of it shows, and stroking it
        // to find that out is most of what drawing it costs. A
        // mitred corner reaches out half the miter limit times the width,
        // and a cap or a round join half the width or so: the limit counts
        // as at least 2.
        let bounds = drawn_bounds(path);
        let reach = stroke.as_ref().map_or(0.0, |stroke| {
            stroke.width * skia_stroke(stroke).miter_limit.max(2.0) / 2.0 + 1.0
        });
        let touched = surface.pixels(clip.intersect(Rect {
            x: bounds.x - reach,
            y: bounds.y - reach,
            width: bounds.width + 2.0 * reach,
            height: bounds.height + 2.0 * reach,
        }));
        if touched[2] == 0 || touched[3] == 0 {
            return;
        }
        let Some(shape) = skia_path(path) else {
            return;
        };
        if let Some(fill) = fill {
            let visible = surface.pixels(clip.intersect(drawn_bounds(path)));
            // A gradient is laid out over the points alone, as on the GPU.
            let bounds = path.bounds();
            let rule = match fill.rule {
                glassmere_scene::FillRule::EvenOdd => FillRule::EvenOdd,
                _ => FillRule::Winding,
            };
            match &fill.brush {
                Brush::Solid(color) => {
                    self.cover(surface, visible, &shape, rule, *color);
                }
                Brush::Linear { from, to, stops } | Brush::Radial { from, to, stops }
                    if visible[2] > 0 && visible[3] > 0 && stops.len() >= 2 =>
                {
                    let radial = matches!(fill.brush, Brush::Radial { .. });
                    self.gradient(
                        surface, visible, bounds, &shape, rule, *from, *to, stops, radial, true,
                    );
                }
                _ => {}
            }
        }
        if let Some(stroke) = stroke
            // tiny-skia cuts the dashes in the painter, not the stroker.
            && let Some(along) = match skia_dash(stroke, path, surface.scale) {
                Some(dash) => shape.dash(&dash, surface.scale),
                None => Some(shape),
            }
            && let Some(outline) = along.stroke(&skia_stroke(stroke), surface.scale)
        {
            let bounds = outline.bounds();
            let visible = surface.pixels(clip.intersect(Rect {
                x: bounds.x(),
                y: bounds.y(),
                width: bounds.width(),
                height: bounds.height(),
            }));
            self.cover(surface, visible, &outline, FillRule::Winding, stroke.color);
        }
    }

    /// Composites the layer on top of `surfaces` onto the one below it.
    fn end_composite(&self, surfaces: &mut Vec<Surface>, composite: &Composite) {
        let child = surfaces.pop().unwrap();
        let parent = surfaces.last_mut().unwrap();
        let clip = composite.clip;
        match composite.offset {
            Some(offset) => self.picture(
                parent,
                child.pixmap.as_ref(),
                offset,
                clip,
                composite.opacity,
            ),
            None => {
                // Turned or scaled: tiny-skia resamples the child
                // into the clipped pixels, and those are laid over.
                let Some(mut placed) = Pixmap::new(composite.whole[2], composite.whole[3]) else {
                    return;
                };
                placed.draw_pixmap(
                    0,
                    0,
                    child.pixmap.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    },
                    toward(composite.transform, composite.whole),
                    None,
                );
                let corner = [composite.whole[0] as i32, composite.whole[1] as i32];
                self.picture(parent, placed.as_ref(), corner, clip, composite.opacity);
            }
        }
    }

    /// Lays premultiplied pixels over the surface with their corner at
    /// `corner`, within `clip`, faded by `opacity` (0..=255).
    fn picture(
        &self,
        surface: &mut Surface,
        picture: PixmapRef<'_>,
        corner: [i32; 2],
        clip: [u32; 4],
        opacity: u32,
    ) {
        let stride = surface.pixmap.width() as usize * 4;
        let (width, height) = (picture.width() as i32, picture.height() as i32);
        let min_x = (clip[0] as i32).max(corner[0]);
        let min_y = (clip[1] as i32).max(corner[1]);
        let max_x = ((clip[0] + clip[2]) as i32).min(corner[0] + width);
        let max_y = ((clip[1] + clip[3]) as i32).min(corner[1] + height);
        let source = picture.data();
        let data = surface.pixmap.data_mut();
        for y in min_y..max_y {
            for x in min_x..max_x {
                let at = ((y - corner[1]) * width + (x - corner[0])) as usize * 4;
                let texel: [u8; 4] = source[at..at + 4].try_into().unwrap();
                let alpha = (u32::from(texel[3]) * opacity + 127) / 255;
                if alpha == 0 {
                    continue;
                }
                let pixel = &mut data[y as usize * stride + x as usize * 4..][..4];
                if alpha == 255 {
                    pixel.copy_from_slice(&texel);
                    continue;
                }
                // These are premultiplied already, as a GPU texture of the
                // same bytes is: they only need the fade.
                let light = [texel[0], texel[1], texel[2]].map(|channel| {
                    (u32::from(self.gamma.linear[usize::from(channel)]) * opacity + 127) / 255
                });
                self.gamma.over(pixel, light, alpha);
            }
        }
    }
}
