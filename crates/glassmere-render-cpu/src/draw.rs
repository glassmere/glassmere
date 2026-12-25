//! The draws that fill pixels with colour: quads, covered shapes, gradients
//! and glyphs. Each takes a surface and the pixels of it that the clip leaves.
use crate::skia::{rounded, rounded_corners};
use crate::surface::Surface;
use crate::{CpuRenderer, MAX_GRADIENT_STOPS};
use glassmere_scene::{Color, Corners, GradientStop, Point, Rect};
use glassmere_text::TextKey;
use glassmere_text::cosmic_text::SwashContent;
use tiny_skia::FillRule;

/// The highest glyph that is rasterized, in physical pixels: the image of one
/// grows with the square of its height.
const MOST_GLYPH_PIXELS: f32 = 4096.0;

impl CpuRenderer {
    /// Fills `rect` over the surface's `visible` pixels, which are already clipped.
    pub(crate) fn quad(
        &mut self,
        surface: &mut Surface,
        visible: [u32; 4],
        rect: Rect,
        color: Color,
        radius: f32,
    ) {
        let stride = surface.pixmap.width() as usize * 4;
        let start = |row: u32| (visible[1] + row) as usize * stride + visible[0] as usize * 4;
        let opaque = [color.0, color.1, color.2, 255];
        let rgb = [color.0, color.1, color.2];
        if radius <= 0.0 {
            // A rectangle's coverage is its area, without a rasterizer.
            let scale = surface.scale;
            let (left, top) = (
                (rect.x - surface.origin[0]) * scale,
                (rect.y - surface.origin[1]) * scale,
            );
            let (left, right) = tile(left, left + rect.width * scale);
            let (top, bottom) = tile(top, top + rect.height * scale);
            let cover = |at: u32, from: f32, to: f32| {
                ((to.min(at as f32 + 1.0) - from.max(at as f32)).clamp(0.0, 1.0) * 255.0).round()
                    as u32
            };
            // A column is covered alike on every row, so each is worked out
            // once for the quad and not again for each of its pixels.
            self.columns.clear();
            self.columns.extend(
                (0..visible[2]).map(|column| cover(visible[0] + column, left, right) as u8),
            );
            let columns = &self.columns[..];
            // The first run of columns covered whole: along it a row has one
            // alpha. The columns beside it are mixed one by one.
            let whole = columns
                .iter()
                .position(|&coverage| coverage == 255)
                .unwrap_or(columns.len());
            let end = whole
                + columns[whole..]
                    .iter()
                    .take_while(|&&coverage| coverage == 255)
                    .count();
            let data = surface.pixmap.data_mut();
            for row in 0..visible[3] {
                let rows = cover(visible[1] + row, top, bottom);
                let line = data[start(row)..].as_chunks_mut::<4>().0;
                // No row is taken past the end of the surface, whatever `visible` says.
                let shown = line.len().min(columns.len());
                let line = &mut line[..shown];
                let (from, to) = (whole.min(shown), end.min(shown));
                let mix = |pixel: &mut [u8; 4], coverage: u8| {
                    let alpha = u32::from(coverage) * rows * u32::from(color.3) / (255 * 255);
                    if alpha == 255 {
                        *pixel = opaque;
                    } else if alpha > 0 {
                        self.gamma.over(pixel, self.gamma.light(rgb, alpha), alpha);
                    }
                };
                for (pixel, coverage) in line[..from].iter_mut().zip(&columns[..from]) {
                    mix(pixel, *coverage);
                }
                for (pixel, coverage) in line[to..].iter_mut().zip(&columns[to..]) {
                    mix(pixel, *coverage);
                }
                let alpha = 255 * rows * u32::from(color.3) / (255 * 255);
                if alpha == 255 {
                    line[from..to].fill(opaque);
                } else if alpha > 0 {
                    let source = self.gamma.light(rgb, alpha);
                    for pixel in &mut line[from..to] {
                        self.gamma.over(pixel, source, alpha);
                    }
                }
            }
            return;
        }
        if let Some(path) = rounded(rect, radius) {
            self.cover(surface, visible, &path, FillRule::Winding, color);
        }
    }

    /// Fills `rect` with a radius of its own at each corner. Four equal radii
    /// are drawn as `quad` draws them.
    pub(crate) fn rounded_quad(
        &mut self,
        surface: &mut Surface,
        visible: [u32; 4],
        rect: Rect,
        color: Color,
        corners: Corners,
    ) {
        let corners = corners.limited(rect.width, rect.height);
        if corners == Corners::all(corners.top_left) {
            self.quad(surface, visible, rect, color, corners.top_left);
        } else if let Some(path) = rounded_corners(tiled(surface, rect, corners), corners) {
            self.cover(surface, visible, &path, FillRule::Winding, color);
        }
    }

    /// Fills a shape in logical coordinates over the `visible` pixels.
    /// tiny-skia says how much of each one is covered.
    pub(crate) fn cover(
        &self,
        surface: &mut Surface,
        visible: [u32; 4],
        path: &tiny_skia::Path,
        rule: FillRule,
        color: Color,
    ) {
        // A mask per shape. Reuse one buffer if a profile of a real page
        // ever shows the allocations.
        if color.3 == 0 {
            return;
        }
        let Some(mask) = surface.mask(visible, path, rule, true) else {
            return;
        };
        let stride = surface.pixmap.width() as usize * 4;
        let start = |row: u32| (visible[1] + row) as usize * stride + visible[0] as usize * 4;
        let opaque = [color.0, color.1, color.2, 255];
        let rgb = [color.0, color.1, color.2];
        let coverage = mask.data();
        let data = surface.pixmap.data_mut();
        for (row, coverage) in coverage.chunks_exact(visible[2] as usize).enumerate() {
            let pixels = data[start(row as u32)..].as_chunks_mut::<4>().0;
            for (pixel, coverage) in pixels.iter_mut().zip(coverage) {
                let alpha = (u32::from(*coverage) * u32::from(color.3) + 127) / 255;
                if alpha == 255 {
                    *pixel = opaque;
                } else if alpha > 0 {
                    self.gamma.over(pixel, self.gamma.light(rgb, alpha), alpha);
                }
            }
        }
    }

    /// Fills `shape` with a ramp of colours laid out over `rect`, mixed in
    /// linear light as the GPU mixes them.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of a gradient brush, and where to draw it"
    )]
    pub(crate) fn gradient(
        &self,
        surface: &mut Surface,
        visible: [u32; 4],
        rect: Rect,
        shape: &tiny_skia::Path,
        rule: FillRule,
        from: Point,
        to: Point,
        stops: &[GradientStop],
        radial: bool,
        anti_alias: bool,
    ) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        // Stops in linear light, in order, with anything out of order or out
        // of range pushed into place so that the walk below is monotone.
        let mut ramp: Vec<(f32, [f32; 3], f32)> = Vec::with_capacity(stops.len());
        for stop in stops.iter().take(MAX_GRADIENT_STOPS) {
            // `max` also turns a position that is not a number into one.
            let last = ramp.last().map_or(0.0, |(last, _, _): &(f32, _, _)| *last);
            let at = stop.at.clamp(0.0, 1.0).max(last);
            ramp.push((
                at,
                [stop.color.0, stop.color.1, stop.color.2]
                    .map(|channel| f32::from(self.gamma.linear[usize::from(channel)])),
                f32::from(stop.color.3),
            ));
        }
        // A gradient that fills a square rectangle tiles, as a square quad.
        let Some(mask) = surface.mask(visible, shape, rule, anti_alias) else {
            return;
        };
        let (axis_x, axis_y) = (to.x - from.x, to.y - from.y);
        let length = axis_x * axis_x + axis_y * axis_y;
        let stride = surface.pixmap.width() as usize * 4;
        let (origin, scale) = (surface.origin, surface.scale);
        let coverage = mask.data();
        let data = surface.pixmap.data_mut();
        for row in 0..visible[3] {
            // The rectangle's own units, where its corners are 0 and 1.
            let y =
                ((origin[1] + ((visible[1] + row) as f32 + 0.5) / scale) - rect.y) / rect.height;
            let start = (visible[1] + row) as usize * stride + visible[0] as usize * 4;
            let line = &coverage[row as usize * visible[2] as usize..][..visible[2] as usize];
            for (column, cover) in line.iter().enumerate() {
                if *cover == 0 {
                    continue;
                }
                let x = ((origin[0] + ((visible[0] + column as u32) as f32 + 0.5) / scale)
                    - rect.x)
                    / rect.width;
                let (dx, dy) = (x - from.x, y - from.y);
                let at = if length <= f32::EPSILON {
                    1.0
                } else if radial {
                    (dx * dx + dy * dy).sqrt() / length.sqrt()
                } else {
                    (dx * axis_x + dy * axis_y) / length
                }
                .clamp(0.0, 1.0);
                // The pair the point falls between, or the end it is past.
                let next = ramp.iter().position(|(stop, _, _)| *stop >= at);
                let (light, alpha) = match next {
                    None => (ramp[ramp.len() - 1].1, ramp[ramp.len() - 1].2),
                    Some(0) => (ramp[0].1, ramp[0].2),
                    Some(index) => {
                        let (low, high) = (&ramp[index - 1], &ramp[index]);
                        let span = high.0 - low.0;
                        let mixed = if span <= f32::EPSILON {
                            0.0
                        } else {
                            (at - low.0) / span
                        };
                        (
                            std::array::from_fn(|channel| {
                                low.1[channel] + (high.1[channel] - low.1[channel]) * mixed
                            }),
                            low.2 + (high.2 - low.2) * mixed,
                        )
                    }
                };
                let alpha = alpha * f32::from(*cover) / 255.0;
                let scaled = (alpha.round().clamp(0.0, 255.0)) as u32;
                if scaled == 0 {
                    continue;
                }
                let pixel = &mut data[start + column * 4..][..4];
                let premultiplied = light
                    .map(|channel| (channel * alpha / 255.0).round().clamp(0.0, 4095.0) as u32);
                let at = [visible[0] + column as u32, visible[1] + row];
                self.gamma.over_dithered(pixel, premultiplied, scaled, at);
            }
        }
    }

    /// Lays a shaped block's glyph images over the surface, within `visible`.
    pub(crate) fn glyphs(
        &mut self,
        surface: &mut Surface,
        key: &TextKey,
        rect: Rect,
        visible: [u32; 4],
        color: Color,
    ) {
        let Some(buffer) = self.text.buffers.get(key) else {
            return;
        };
        let scale = surface.scale;
        let left = (rect.x - surface.origin[0]) * scale;
        let top = (rect.y - surface.origin[1]) * scale;
        let stride = surface.pixmap.width() as usize * 4;
        let (min_x, min_y) = (visible[0] as i32, visible[1] as i32);
        let (max_x, max_y) = (min_x + visible[2] as i32, min_y + visible[3] as i32);
        let data = surface.pixmap.data_mut();
        for run in buffer.layout_runs() {
            let line_y = (run.line_y * scale).round() as i32;
            for glyph in run.glyphs {
                // Further off than any surface reaches, the integers a glyph is
                // placed with overflow.
                let near = |place: f32| (-1e9..=1e9).contains(&place);
                if !near(left + glyph.x * scale)
                    || !near(top + (run.line_y + glyph.y) * scale)
                    || !(0.0..=MOST_GLYPH_PIXELS).contains(&(glyph.font_size * scale))
                {
                    continue;
                }
                let physical = glyph.physical((left, top), scale);
                let Some(image) = self
                    .swash
                    .get_image(&mut self.text.fonts, physical.cache_key)
                else {
                    continue;
                };
                let ink = match glyph.color_opt {
                    Some(color) => [color.r(), color.g(), color.b(), color.a()],
                    None => [color.0, color.1, color.2, color.3],
                };
                let (width, height) = (image.placement.width as i32, image.placement.height as i32);
                let x0 = physical.x + image.placement.left;
                let y0 = line_y + physical.y - image.placement.top;
                self.stats.glyphs += 1;
                for y in y0.max(min_y)..(y0 + height).min(max_y) {
                    for x in x0.max(min_x)..(x0 + width).min(max_x) {
                        let at = ((y - y0) * width + (x - x0)) as usize;
                        // A straight colour and the alpha to lay it on with.
                        let (rgb, alpha) = match image.content {
                            SwashContent::Mask => (
                                [ink[0], ink[1], ink[2]],
                                u32::from(image.data[at]) * u32::from(ink[3]) / 255,
                            ),
                            // Colour glyphs, such as emoji, keep their own colours.
                            SwashContent::Color => (
                                [
                                    image.data[at * 4],
                                    image.data[at * 4 + 1],
                                    image.data[at * 4 + 2],
                                ],
                                u32::from(image.data[at * 4 + 3]),
                            ),
                            // cosmic-text does not produce these.
                            SwashContent::SubpixelMask => continue,
                        };
                        if alpha > 0 {
                            let pixel = &mut data[y as usize * stride + x as usize * 4..][..4];
                            self.gamma.over(pixel, self.gamma.light(rgb, alpha), alpha);
                        }
                    }
                }
            }
        }
    }
}

/// `rect` with each edge that has a square corner at both ends moved to where
/// a square quad's edge is, so that the two meet without a seam.
fn tiled(surface: &Surface, rect: Rect, corners: Corners) -> Rect {
    let along = |origin: f32, from: f32, length: f32, near: bool, far: bool| {
        let low = (from - origin) * surface.scale;
        let (tiled_low, tiled_high) = tile(low, low + length * surface.scale);
        let at = |pixel: f32| origin + pixel / surface.scale;
        let start = if near { at(tiled_low) } else { from };
        let end = if far { at(tiled_high) } else { from + length };
        (start, end - start)
    };
    let square = |a: f32, b: f32| a <= 0.0 && b <= 0.0;
    let (x, width) = along(
        surface.origin[0],
        rect.x,
        rect.width,
        square(corners.top_left, corners.bottom_left),
        square(corners.top_right, corners.bottom_right),
    );
    let (y, height) = along(
        surface.origin[1],
        rect.y,
        rect.height,
        square(corners.top_left, corners.top_right),
        square(corners.bottom_left, corners.bottom_right),
    );
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Where a square quad is covered along one axis. Square quads tile, like
/// square images: each takes the pixels whose centre it holds, as on the GPU,
/// so that rows which abut leave no seam. One thinner than a pixel keeps the
/// part it covers, so that a hairline does not vanish.
fn tile(from: f32, to: f32) -> (f32, f32) {
    if to - from < 1.0 {
        (from, to)
    } else {
        ((from - 0.5).ceil(), (to - 0.5).ceil())
    }
}
