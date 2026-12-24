//! Painting a scene into a framebuffer.
use crate::font::{FontFace, FontSet};
use crate::framebuffer::Framebuffer;
use crate::math::FloatMath;
use crate::path::PathScratch;
use crate::pixel::Pixel;
use crate::raster::{IRect, Shape, blend, div255};
use crate::shader::{Gradient, Shader, Shadow, Solid, Texture};
use crate::text::{EmbeddedMeasurer, LineSpan, is_extend, max_cols, place, span_chars};
use alloc::vec::Vec;
use glassmere_scene::{
    Affine, Brush, Color, Corners, Fill, GradientStop, Image, Path, Point, Primitive, Rect, Scene,
    Segment, Stroke, TextSpan, TextStyle,
};

/// How a raster image is sampled when it is drawn at another size than its
/// own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFilter {
    /// The texel the pixel's centre falls in, so an enlarged image shows as
    /// blocks.
    Nearest,
    /// A mix of the four nearest texels.
    #[default]
    Bilinear,
}

/// What the renderer may spend time on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    /// Draw shadows. When `false`, `Primitive::Shadow` draws nothing.
    pub shadows: bool,
    /// How images drawn at another size than their own are sampled.
    pub image_filter: ImageFilter,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            shadows: true,
            image_filter: ImageFilter::default(),
        }
    }
}

/// A group that is open: what to restore when it ends.
#[derive(Clone, Copy)]
struct Layer {
    /// Length of the clip stack once the group's own saved clip is on it.
    clip_depth: usize,
    offset: [f32; 2],
    opacity: u32,
}

/// Paints [`Scene`]s into [`Framebuffer`]s.
///
/// Coordinates are device pixels: a scene laid out at scale 1 is drawn as it
/// is laid out. Colours are blended as the sRGB values they are stored in,
/// which is cheap and a little darker than blending light; areas that are
/// neither fully covered nor translucent, such as the edge of a round corner,
/// are where it shows. See the crate documentation for what each primitive
/// does here.
///
/// The renderer keeps its scratch memory between frames, so keep one around.
#[derive(Default)]
pub struct EmbeddedRenderer {
    fonts: FontSet,
    /// What the renderer may spend time on; change it between frames.
    pub options: RenderOptions,
    coverage: Vec<u8>,
    lines: Vec<LineSpan>,
    path: PathScratch,
    clips: Vec<IRect>,
    layers: Vec<Layer>,
}

impl EmbeddedRenderer {
    /// A renderer that sets text in `fonts`.
    #[must_use]
    pub fn new(fonts: FontSet, options: RenderOptions) -> Self {
        Self {
            fonts,
            options,
            coverage: Vec::new(),
            lines: Vec::new(),
            path: PathScratch::default(),
            clips: Vec::new(),
            layers: Vec::new(),
        }
    }

    /// A measurer for the fonts this renderer draws with. Lay a scene out with
    /// it and the text fits where it is painted.
    #[must_use]
    pub fn measurer(&self) -> EmbeddedMeasurer {
        EmbeddedMeasurer::new(self.fonts)
    }

    /// Paints `scene` over everything `target` covers. `clear` first fills
    /// the buffer with a colour, laid over what is there by its alpha; without
    /// it the scene is painted over the buffer's current pixels.
    pub fn render<P: Pixel>(
        &mut self,
        scene: &Scene,
        target: &mut Framebuffer<'_, P>,
        clear: Option<Color>,
    ) {
        let region = target.screen();
        self.paint(scene, target, region, clear);
    }

    /// Like [`render`](Self::render), for the part of the screen inside
    /// `damage` only. Every other pixel of `target` is left as it is, and the
    /// pixels inside are what a full render gives there.
    pub fn render_damage<P: Pixel>(
        &mut self,
        scene: &Scene,
        target: &mut Framebuffer<'_, P>,
        damage: Rect,
        clear: Option<Color>,
    ) {
        let region = target.screen().intersect(IRect::outward(damage));
        self.paint(scene, target, region, clear);
    }

    fn paint<P: Pixel>(
        &mut self,
        scene: &Scene,
        target: &mut Framebuffer<'_, P>,
        region: IRect,
        clear: Option<Color>,
    ) {
        if region.is_empty() {
            return;
        }
        if let Some(Color(red, green, blue, alpha)) = clear {
            for y in region.y0..region.y1 {
                blend_span(
                    target.span_mut(y, region.x0, region.x1),
                    [red, green, blue],
                    u32::from(alpha),
                );
            }
        }
        self.clips.clear();
        self.layers.clear();
        let mut painter = Painter {
            r: self,
            target,
            clip: region,
            offset: [0.0; 2],
            opacity: 255,
        };
        for primitive in &scene.primitives {
            painter.primitive(primitive);
        }
    }
}

/// How much of each pixel of a span a shape covers.
#[derive(Clone, Copy)]
enum Cover<'c> {
    Flat(u32),
    Each(&'c [u8]),
}

fn blend_span<P: Pixel>(pixels: &mut [P], rgb: [u8; 3], alpha: u32) {
    match alpha {
        0 => {}
        255.. => pixels.fill(P::from_rgb(rgb)),
        _ => {
            for pixel in pixels {
                blend(pixel, rgb, alpha);
            }
        }
    }
}

/// Lays the shader's colour over `pixels`, which start at screen column `x`.
/// `opacity` is the group's, `0..=255`.
fn paint_span<P: Pixel>(
    pixels: &mut [P],
    x: i32,
    cover: Cover<'_>,
    shader: &mut impl Shader,
    opacity: u32,
) {
    if let Some((rgb, alpha)) = shader.solid() {
        let alpha = div255(u32::from(alpha) * opacity);
        match cover {
            Cover::Flat(cover) => blend_span(pixels, rgb, div255(alpha * cover)),
            Cover::Each(covers) => {
                for (pixel, cover) in pixels.iter_mut().zip(covers) {
                    blend(pixel, rgb, div255(alpha * u32::from(*cover)));
                }
            }
        }
        return;
    }
    for (at, pixel) in pixels.iter_mut().enumerate() {
        let cover = match cover {
            Cover::Flat(cover) => cover,
            Cover::Each(covers) => u32::from(covers[at]),
        };
        if cover == 0 {
            continue;
        }
        let (rgb, alpha) = shader.shade(x + at as i32);
        blend(
            pixel,
            rgb,
            div255(div255(u32::from(alpha) * cover) * opacity),
        );
    }
}

fn to_alpha(opacity: f32) -> u32 {
    (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

/// The pixels whose centres are inside `rect`: what a rectangle with square
/// corners covers without anti-aliasing.
fn centred(rect: Rect) -> IRect {
    let edge = |value: f32| (value - 0.5).clamp(-1.0e9, 1.0e9).ceilf() as i32;
    IRect {
        x0: edge(rect.x),
        y0: edge(rect.y),
        x1: edge(rect.x + rect.width),
        y1: edge(rect.y + rect.height),
    }
}

/// A square quad's rectangle moved to the pixels it holds the centres of:
/// square quads tile, so that rows which abut leave no seam. A side thinner
/// than a pixel keeps its part of one, so that a hairline does not vanish.
fn tiled(mut rect: Rect) -> Rect {
    let pixels = centred(rect);
    if rect.width >= 1.0 {
        (rect.x, rect.width) = (pixels.x0 as f32, (pixels.x1 - pixels.x0) as f32);
    }
    if rect.height >= 1.0 {
        (rect.y, rect.height) = (pixels.y0 as f32, (pixels.y1 - pixels.y0) as f32);
    }
    rect
}

/// Whether `transform` only moves, and by how much.
fn translation(transform: &Affine) -> Option<[f32; 2]> {
    const EPSILON: f32 = 1e-5;
    ((transform.a - 1.0).abs() < EPSILON
        && transform.b.abs() < EPSILON
        && transform.c.abs() < EPSILON
        && (transform.d - 1.0).abs() < EPSILON)
        .then_some([transform.e, transform.f])
}

/// How far past the points of a path its stroke reaches. A mitred corner
/// reaches half the miter limit times the width, a cap or a round join half the
/// width or so: the limit counts as at least 2, and as 2 when it is not a
/// number, which `PathScratch::stroke` bevels.
fn stroke_reach(stroke: &Stroke) -> f32 {
    let limit = if stroke.miter_limit.is_finite() {
        stroke.miter_limit.max(2.0)
    } else {
        2.0
    };
    stroke.width * limit / 2.0 + 1.0
}

/// One pass over a scene: the renderer's scratch, the buffer and the state
/// the clips and groups so far have set.
struct Painter<'a, 'b, P: Pixel> {
    r: &'a mut EmbeddedRenderer,
    target: &'a mut Framebuffer<'b, P>,
    /// Pixels that may change. Always inside the buffer.
    clip: IRect,
    /// Where the groups open so far have moved what is drawn in them.
    offset: [f32; 2],
    opacity: u32,
}

impl<P: Pixel> Painter<'_, '_, P> {
    fn moved(&self, rect: Rect) -> Rect {
        rect.translated(Point {
            x: self.offset[0],
            y: self.offset[1],
        })
    }

    /// Whether any pixel of `bounds` is inside the clip. Setting up a shader or
    /// the edges of a path costs more than finding out that they are not.
    fn shows(&self, bounds: IRect) -> bool {
        !bounds.intersect(self.clip).is_empty()
    }

    /// Whether a path whose points lie in `bounds` can show in the clip when it
    /// is drawn `reach` past them.
    fn reaches(&self, bounds: Rect, reach: f32) -> bool {
        self.shows(IRect::outward(self.moved(Rect {
            x: bounds.x - reach,
            y: bounds.y - reach,
            width: bounds.width + reach * 2.0,
            height: bounds.height + reach * 2.0,
        })))
    }

    fn primitive(&mut self, primitive: &Primitive) {
        match primitive {
            Primitive::Quad {
                rect,
                color,
                radius,
            } => self.quad(*rect, *color, Corners::all(*radius)),
            Primitive::RoundedQuad {
                rect,
                color,
                corners,
            } => self.quad(*rect, *color, *corners),
            Primitive::Text {
                rect,
                text,
                font_size,
                color,
            } => {
                let style = TextStyle {
                    font_size: *font_size,
                    ..TextStyle::default()
                };
                self.text(*rect, text.char_indices(), &style, |_| (false, *color));
            }
            Primitive::StyledText {
                rect,
                text,
                style,
                color,
            } => {
                let bold = style.weight >= 600;
                self.text(*rect, text.char_indices(), style, |_| (bold, *color));
            }
            Primitive::RichText {
                rect,
                spans,
                style,
                color,
            } => self.rich_text(*rect, spans, style, *color),
            Primitive::Image {
                rect,
                image,
                source,
                tint,
                radius,
            } => self.image(*rect, image, *source, *tint, *radius),
            Primitive::PushClip(rect) => {
                let clip = self.clip.intersect(IRect::outward(self.moved(*rect)));
                self.r.clips.push(self.clip);
                self.clip = clip;
            }
            Primitive::PopClip => {
                let floor = self.r.layers.last().map_or(0, |layer| layer.clip_depth);
                if self.r.clips.len() > floor
                    && let Some(clip) = self.r.clips.pop()
                {
                    self.clip = clip;
                }
            }
            Primitive::PushLayer {
                bounds,
                opacity,
                transform,
            } => self.push_layer(*bounds, *opacity, transform),
            Primitive::PopLayer => self.pop_layer(),
            Primitive::Gradient {
                rect,
                radius,
                from,
                to,
                stops,
                radial,
            } => self.gradient(*rect, *radius, *from, *to, stops, *radial),
            Primitive::Shadow {
                rect,
                radius,
                color,
                blur,
                spread,
                offset,
                inset,
            } => {
                if self.r.options.shadows {
                    self.shadow(*rect, *radius, *color, *blur, *spread, *offset, *inset);
                }
            }
            // The application draws these itself, in the buffer, after this.
            Primitive::Custom { .. } => {}
            Primitive::Path { path, fill, stroke } => {
                self.path(path, fill.as_ref(), stroke.as_ref());
            }
            // A kind of primitive this renderer does not know draws nothing.
            _ => {}
        }
    }

    /// A rectangle of one colour, with rounded corners where `corners` are over 0.
    fn quad(&mut self, rect: Rect, color: Color, corners: Corners) {
        let Color(red, green, blue, alpha) = color;
        let mut rect = self.moved(rect);
        let corners = corners.limited(rect.width, rect.height);
        if corners == Corners::ZERO {
            rect = tiled(rect);
        }
        if alpha > 0
            && let Some(shape) = Shape::corners(rect, corners)
        {
            let mut solid = Solid {
                rgb: [red, green, blue],
                alpha,
            };
            self.fill_shape(&shape, &mut solid);
        }
    }

    /// Text of runs that may differ in weight and colour from the block's.
    fn rich_text(&mut self, rect: Rect, spans: &[TextSpan], style: &TextStyle, color: Color) {
        let mut cursor = SpanCursor::new(spans);
        self.text(rect, span_chars(spans), style, |byte| {
            let span = cursor.at(byte);
            (
                span.and_then(|span| span.weight).unwrap_or(style.weight) >= 600,
                span.and_then(|span| span.color).unwrap_or(color),
            )
        });
    }

    /// Ends the group the last `push_layer` opened, restoring what it changed.
    fn pop_layer(&mut self) {
        if let Some(layer) = self.r.layers.pop() {
            self.r.clips.truncate(layer.clip_depth);
            if let Some(clip) = self.r.clips.pop() {
                self.clip = clip;
            }
            self.offset = layer.offset;
            self.opacity = layer.opacity;
        }
    }

    /// Groups are drawn straight into the buffer: a move is applied to
    /// everything inside, an opacity multiplies into everything inside, and
    /// any other transform is ignored.
    fn push_layer(&mut self, bounds: Rect, opacity: f32, transform: &Affine) {
        self.r.clips.push(self.clip);
        self.r.layers.push(Layer {
            clip_depth: self.r.clips.len(),
            offset: self.offset,
            opacity: self.opacity,
        });
        if let Some([x, y]) = translation(transform) {
            self.offset = [self.offset[0] + x, self.offset[1] + y];
        }
        self.opacity = div255(self.opacity * to_alpha(opacity));
        self.clip = self.clip.intersect(IRect::outward(self.moved(bounds)));
    }

    /// Lays `shader` over the shape, by the shape's coverage.
    fn fill_shape(&mut self, shape: &Shape, shader: &mut impl Shader) {
        let bounds = shape.bounds().intersect(self.clip);
        if bounds.is_empty() {
            return;
        }
        let width = (bounds.x1 - bounds.x0) as usize;
        if self.r.coverage.len() < width {
            self.r.coverage.resize(width, 0);
        }
        for y in bounds.y0..bounds.y1 {
            let run = shape.row(y, bounds.x0, bounds.x1, &mut self.r.coverage);
            shader.begin_row(y);
            let (start, end) = (
                (run.start - bounds.x0) as usize,
                (run.end - bounds.x0) as usize,
            );
            let pixels = self.target.span_mut(y, bounds.x0, bounds.x1);
            let (left, rest) = pixels.split_at_mut(start);
            let (middle, right) = rest.split_at_mut(end - start);
            let coverage = &self.r.coverage;
            let opacity = self.opacity;
            paint_span(
                left,
                bounds.x0,
                Cover::Each(&coverage[..start]),
                shader,
                opacity,
            );
            paint_span(
                middle,
                run.start,
                Cover::Flat(u32::from(run.cover)),
                shader,
                opacity,
            );
            paint_span(
                right,
                run.end,
                Cover::Each(&coverage[end..width]),
                shader,
                opacity,
            );
        }
    }

    /// Lays `shader` over every pixel of `bounds`.
    fn fill_rect(&mut self, bounds: IRect, shader: &mut impl Shader) {
        let bounds = bounds.intersect(self.clip);
        if bounds.is_empty() {
            return;
        }
        for y in bounds.y0..bounds.y1 {
            shader.begin_row(y);
            paint_span(
                self.target.span_mut(y, bounds.x0, bounds.x1),
                bounds.x0,
                Cover::Flat(255),
                shader,
                self.opacity,
            );
        }
    }

    fn gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        from: Point,
        to: Point,
        stops: &[GradientStop],
        radial: bool,
    ) {
        let rect = self.moved(rect);
        if stops.len() < 2 {
            return;
        }
        let Some(shape) = Shape::new(rect, radius) else {
            return;
        };
        if !self.shows(shape.bounds()) {
            return;
        }
        let mut ramp = Gradient::new(rect, [from.x, from.y], [to.x, to.y], stops, radial);
        self.fill_shape(&shape, &mut ramp);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of `Primitive::Shadow`"
    )]
    fn shadow(
        &mut self,
        rect: Rect,
        radius: f32,
        color: Color,
        blur: f32,
        spread: f32,
        offset: Point,
        inset: bool,
    ) {
        if color.3 == 0 {
            return;
        }
        let rect = self.moved(rect);
        // The shape that is blurred: the rectangle grown by the spread and
        // moved by the offset.
        let half = [
            (rect.width / 2.0 + spread).max(0.0),
            (rect.height / 2.0 + spread).max(0.0),
        ];
        let center = [
            rect.x + rect.width / 2.0 + offset.x,
            rect.y + rect.height / 2.0 + offset.y,
        ];
        let sigma = blur.max(0.1);
        let finite = [
            half[0], half[1], center[0], center[1], sigma, radius, spread,
        ];
        // A spread that eats the rectangle leaves nothing to blur: an outer
        // shadow is not drawn, and an inset one darkens all of `rect`.
        let shaped = half[0] > 0.0 && half[1] > 0.0;
        if !(shaped || inset) || !finite.iter().all(|value| value.is_finite()) {
            return;
        }
        if inset {
            // An inset shadow darkens the inside of the unmoved rectangle.
            let Some(shape) = Shape::new(rect, radius) else {
                return;
            };
            if !self.shows(shape.bounds()) {
                return;
            }
            if shaped {
                let corner = (radius + spread).clamp(0.0, half[0].min(half[1]));
                let mut shadow = Shadow::new(color, sigma, center, half, corner, true);
                self.fill_shape(&shape, &mut shadow);
            } else {
                let mut solid = Solid {
                    rgb: [color.0, color.1, color.2],
                    alpha: color.3,
                };
                self.fill_shape(&shape, &mut solid);
            }
        } else {
            let corner = (radius + spread).clamp(0.0, half[0].min(half[1]));
            // A Gaussian is spent three standard deviations out.
            let reach = 3.0 * sigma;
            let area = IRect::outward(Rect {
                x: center[0] - half[0] - reach,
                y: center[1] - half[1] - reach,
                width: (half[0] + reach) * 2.0,
                height: (half[1] + reach) * 2.0,
            });
            if self.shows(area) {
                let mut shadow = Shadow::new(color, sigma, center, half, corner, false);
                self.fill_rect(area, &mut shadow);
            }
        }
    }

    fn image(&mut self, rect: Rect, image: &Image, source: Rect, tint: Option<Color>, radius: f32) {
        // Vector images need a rasterizer, which this renderer does not have.
        let Some((width, height, pixels)) = image.pixels() else {
            return;
        };
        let rect = self.moved(rect);
        let step = [source.width / rect.width, source.height / rect.height];
        let start = [
            source.x + (0.5 - rect.x) * step[0],
            source.y + (0.5 - rect.y) * step[1],
        ];
        if !(rect.width > 0.0
            && rect.height > 0.0
            && source.width != 0.0
            && source.height != 0.0
            && step.iter().chain(&start).all(|value| value.is_finite()))
        {
            return;
        }
        // The texels the source rectangle covers: nothing outside may be
        // sampled, or the neighbours of a nine-slice piece would bleed in.
        let span = |at: f32, length: f32, side: u32| {
            let (from, to) = (at.min(at + length), at.max(at + length));
            let low = from.floorf().clamp(0.0, side as f32 - 1.0);
            let high = to.ceilf().clamp(low + 1.0, side as f32);
            (low as i32, high as i32 - 1)
        };
        let mut texture = Texture {
            pixels,
            width: width as usize,
            columns: span(source.x, source.width, width),
            rows: span(source.y, source.height, height),
            start,
            step,
            filter: if image.is_smooth() {
                self.r.options.image_filter
            } else {
                ImageFilter::Nearest
            },
            tint,
            v: 0.0,
        };
        if radius > 0.0 {
            if let Some(shape) = Shape::new(rect, radius) {
                self.fill_shape(&shape, &mut texture);
            }
        } else {
            // Square corners are not anti-aliased, so that nine-slice pieces
            // and sprites meet without a seam.
            self.fill_rect(centred(rect), &mut texture);
        }
    }

    /// A gradient fill is painted in the colour of its first stop, and a stroke
    /// has its caps and joins but is drawn whole: a dash is not applied.
    fn path(&mut self, path: &Path, fill: Option<&Fill>, stroke: Option<&Stroke>) {
        let offset = self.offset;
        let mut bounds = path.bounds();
        // With no move to begin at, a path starts at the origin, which is none
        // of its points.
        if !matches!(path.segments().first(), Some(Segment::Move(_))) {
            bounds = bounds.union(Rect::default());
        }
        if let Some(fill) = fill
            && self.reaches(bounds, 1.0)
        {
            let color = match &fill.brush {
                Brush::Solid(color) => Some(*color),
                Brush::Linear { stops, .. } | Brush::Radial { stops, .. } => {
                    stops.first().map(|stop| stop.color)
                }
                _ => None,
            };
            if let Some(color) = color {
                self.r.path.fill(path, offset, fill.rule);
                self.cover_path(color);
            }
        }
        if let Some(stroke) = stroke
            && self.reaches(bounds, stroke_reach(stroke))
        {
            self.r.path.stroke(path, offset, stroke);
            self.cover_path(stroke.color);
        }
    }

    /// Lays `color` over the shape the path scratch holds.
    fn cover_path(&mut self, color: Color) {
        let bounds = self.r.path.bounds().intersect(self.clip);
        if color.3 == 0 || bounds.is_empty() {
            return;
        }
        let mut solid = Solid {
            rgb: [color.0, color.1, color.2],
            alpha: color.3,
        };
        let (target, opacity) = (&mut *self.target, self.opacity);
        self.r.path.rows(bounds, |y, cover| {
            paint_span(
                target.span_mut(y, bounds.x0, bounds.x1),
                bounds.x0,
                Cover::Each(cover),
                &mut solid,
                opacity,
            );
        });
    }

    /// Sets text in the face nearest the style's size, a cell for each
    /// cluster. `ink` says, for the cluster that starts at a byte, whether it
    /// is bold and what colour it is.
    fn text<I>(
        &mut self,
        rect: Rect,
        chars: I,
        style: &TextStyle,
        mut ink: impl FnMut(usize) -> (bool, Color),
    ) where
        I: Iterator<Item = (usize, char)> + Clone,
    {
        let rect = self.moved(rect);
        let clip = self.clip.intersect(IRect::outward(rect));
        if clip.is_empty() {
            return;
        }
        let face = self.r.fonts.face_for(style.font_size);
        let (cell, line) = (face.width() as i32, face.height() as i32);
        // Glyphs sit on whole pixels.
        let snap = |value: f32| value.clamp(-1.0e9, 1.0e9).snapf() as i32;
        let (left, top) = (snap(rect.x), snap(rect.y));
        let (target, opacity) = (&mut *self.target, self.opacity);
        place(
            chars,
            max_cols(style, Some(rect.width), face.width()),
            &mut self.r.lines,
            |placed| {
                let (bold, Color(red, green, blue, alpha)) = ink(placed.cluster.start);
                let alpha = div255(u32::from(alpha) * opacity);
                if alpha > 0 {
                    glyph(
                        target,
                        clip,
                        face,
                        placed.cluster.ch,
                        bold,
                        [
                            left.saturating_add((placed.col as i32).saturating_mul(cell)),
                            top.saturating_add((placed.line as i32).saturating_mul(line)),
                        ],
                        [red, green, blue],
                        alpha,
                    );
                }
            },
        );
    }
}

/// Which span of rich text a byte is in, for bytes asked for in order.
struct SpanCursor<'s> {
    spans: &'s [TextSpan],
    index: usize,
    /// The byte where the current span ends.
    end: usize,
}

impl<'s> SpanCursor<'s> {
    fn new(spans: &'s [TextSpan]) -> Self {
        Self {
            spans,
            index: 0,
            end: spans.first().map_or(0, |span| span.text.len()),
        }
    }

    fn at(&mut self, byte: usize) -> Option<&'s TextSpan> {
        while byte >= self.end && self.index + 1 < self.spans.len() {
            self.index += 1;
            self.end += self.spans[self.index].text.len();
        }
        self.spans.get(self.index)
    }
}

/// Whether the box that stands for a character the font lacks has a pixel at
/// `(row, column)`: a hollow rectangle that stops a column short of the cell,
/// from a quarter of the way up to the baseline.
fn missing(face: &FontFace, row: i32, column: i32) -> bool {
    let (top, bottom) = (face.ascent() as i32 / 4, face.ascent() as i32 - 1);
    let right = face.width() as i32 - 2;
    (top..=bottom).contains(&row)
        && (0..=right).contains(&column)
        && (row == top || row == bottom || column == 0 || column == right)
}

/// Draws the glyph of `ch` with its cell's top left pixel at `at`, inside
/// `clip`. Spaces, other control characters and the marks that join a
/// character draw nothing; a character the font lacks draws a box.
#[expect(
    clippy::too_many_arguments,
    reason = "a hot loop that draws one glyph; a struct would be built per character"
)]
fn glyph<P: Pixel>(
    target: &mut Framebuffer<'_, P>,
    clip: IRect,
    face: &FontFace,
    ch: char,
    bold: bool,
    at: [i32; 2],
    rgb: [u8; 3],
    alpha: u32,
) {
    // One that joins the character before is met here only when none is.
    if ch == ' ' || ch.is_control() || is_extend(ch) {
        return;
    }
    let (width, height) = (face.width() as i32, face.height() as i32);
    let columns =
        (clip.x0.saturating_sub(at[0])).max(0)..(clip.x1.saturating_sub(at[0])).min(width);
    let rows = (clip.y0.saturating_sub(at[1])).max(0)..(clip.y1.saturating_sub(at[1])).min(height);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let bitmap = face.glyph(ch, bold);
    let row_bytes = (width as usize).div_ceil(8);
    for row in rows {
        let pixels = target.span_mut(at[1] + row, at[0] + columns.start, at[0] + columns.end);
        for (pixel, column) in pixels.iter_mut().zip(columns.clone()) {
            let ink = match bitmap {
                Some(bits) => {
                    bits[row as usize * row_bytes + column as usize / 8] & (0x80 >> (column % 8))
                        != 0
                }
                None => missing(face, row, column),
            };
            if ink {
                blend(pixel, rgb, alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests;
