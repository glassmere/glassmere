//! Images: sampling one into a rectangle, and making its texels ready to
//! sample, which is where vector images are rasterized and photos filtered.
use crate::photo::{self, Raster};
use crate::skia::{rounded, toward};
use crate::surface::Surface;
use crate::{CpuRenderer, MAX_SIDE};
use glassmere_scene::filter::halved_side;
use glassmere_scene::{Color, Image, Rect, Size};
use tiny_skia::{FillRule, Mask, Pixmap};

/// The size in pixels of the texels `image` is drawn from.
fn texel_size(image: &Image, natural: Size, rect: Rect, source: Rect, scale: f32) -> [u32; 2] {
    // The pixels to draw from: a raster image's own, filtered down when it
    // is drawn at under half its size so that sampling never shrinks it by
    // more than two, or a vector image rasterized for the device pixels
    // `rect` covers. One drawn without smoothing keeps its own pixels.
    let drawn = |natural: f32, rect: f32, source: f32| natural * rect / source.abs() * scale;
    match image.pixels() {
        Some((width, height, _)) if !image.is_smooth() => [width, height],
        Some((width, height, _)) => [
            halved_side(width, drawn(natural.width, rect.width, source.width)),
            halved_side(height, drawn(natural.height, rect.height, source.height)),
        ],
        None => {
            let side = |natural: f32, rect: f32, source: f32| {
                let pixels = drawn(natural, rect, source).ceil();
                if pixels.is_finite() {
                    (pixels.min(MAX_SIDE as f32) as u32).max(1)
                } else {
                    1
                }
            };
            [
                side(natural.width, rect.width, source.width),
                side(natural.height, rect.height, source.height),
            ]
        }
    }
}

/// How a pixel of the surface maps to a texel, as the slope and start of each
/// axis. `None` when either is not finite.
fn texel_map(
    surface: &Surface,
    rect: Rect,
    source: Rect,
    unit_x: f32,
    unit_y: f32,
) -> Option<((f32, f32), (f32, f32))> {
    // A surface pixel's centre as a texel coordinate, one axis at a time:
    // the centre is a logical point, the logical point is a point of the
    // source rectangle, and that is a texel. A mirrored source slopes down.
    let map = |origin: f32, edge: f32, at: f32, extent: f32, length: f32, unit: f32| {
        let slope = extent / (length * unit * surface.scale);
        let start = (at + (origin - edge) * extent / length) / unit - 0.5 + slope * 0.5;
        (slope, start)
    };
    let (slope_x, start_x) = map(
        surface.origin[0],
        rect.x,
        source.x,
        source.width,
        rect.width,
        unit_x,
    );
    let (slope_y, start_y) = map(
        surface.origin[1],
        rect.y,
        source.y,
        source.height,
        rect.height,
        unit_y,
    );
    if ![slope_x, start_x, slope_y, start_y]
        .iter()
        .all(|value| value.is_finite())
    {
        return None;
    }
    Some(((slope_x, start_x), (slope_y, start_y)))
}

/// The texels the source rectangle covers along one axis, first and last.
/// Nothing outside may be sampled, or the neighbours of a nine-slice piece
/// would bleed in.
fn span(at: f32, length: f32, unit: f32, side: u32) -> (i32, i32) {
    let (from, to) = (at / unit, (at + length) / unit);
    let low = from.min(to).floor().clamp(0.0, side as f32 - 1.0);
    let high = from.max(to).ceil().clamp(low + 1.0, side as f32);
    (low as i32, high as i32 - 1)
}

/// How much of each `visible` pixel `rect` covers. `None` when there is no
/// shape or no pixels to cover.
fn coverage_mask(surface: &Surface, visible: [u32; 4], rect: Rect, radius: f32) -> Option<Mask> {
    // Rounded corners are anti-aliased and square ones are not, so that
    // nine-slice pieces and sprites meet without a seam, as on the GPU.
    let (Some(path), Some(mut mask)) = (rounded(rect, radius), Mask::new(visible[2], visible[3]))
    else {
        return None;
    };
    mask.fill_path(
        &path,
        FillRule::Winding,
        radius > 0.0,
        toward(surface.transform(), visible),
    );
    Some(mask)
}

impl CpuRenderer {
    /// Draws part of an image into `rect`, over the surface's `visible`
    /// pixels, which are already clipped. Sampled in linear light, as the
    /// GPU's sRGB textures are, so that scaling a translucent image gives the
    /// same colours.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of `Primitive::Image`, and where to draw them"
    )]
    pub(crate) fn image(
        &mut self,
        surface: &mut Surface,
        visible: [u32; 4],
        rect: Rect,
        image: &Image,
        source: Rect,
        tint: Option<Color>,
        radius: f32,
    ) {
        let natural = image.size();
        if natural.width <= 0.0 || natural.height <= 0.0 {
            return;
        }
        let size = texel_size(image, natural, rect, source, surface.scale);
        let (width, height) = (size[0], size[1]);
        let prepared = self.prepare(image, size);
        let pixels = match image.pixels() {
            Some((width, height, pixels)) if !prepared && [width, height] == size => pixels,
            _ => match self.rasters.get(&(image.id(), size)) {
                Some(raster) => raster.texels.data(),
                None => return,
            },
        };
        // Image units per pixel; 1 for a raster image.
        let (unit_x, unit_y) = (natural.width / width as f32, natural.height / height as f32);
        let Some(((slope_x, start_x), (slope_y, start_y))) =
            texel_map(surface, rect, source, unit_x, unit_y)
        else {
            return;
        };
        let horizontal = span(source.x, source.width, unit_x, width);
        let vertical = span(source.y, source.height, unit_y, height);
        let Some(mask) = coverage_mask(surface, visible, rect, radius) else {
            return;
        };
        // A tint replaces the image's colours and keeps its alpha.
        let tinted = tint.map(|Color(red, green, blue, alpha)| {
            (
                [red, green, blue]
                    .map(|channel| f32::from(self.gamma.linear[usize::from(channel)])),
                f32::from(alpha) / 255.0,
            )
        });
        let texel = |x: i32, y: i32| {
            let x = x.clamp(horizontal.0, horizontal.1) as usize;
            let y = y.clamp(vertical.0, vertical.1) as usize;
            let at = (y * width as usize + x) * 4;
            [
                f32::from(self.gamma.linear[usize::from(pixels[at])]),
                f32::from(self.gamma.linear[usize::from(pixels[at + 1])]),
                f32::from(self.gamma.linear[usize::from(pixels[at + 2])]),
                f32::from(pixels[at + 3]) * (4095.0 / 255.0),
            ]
        };
        let between = |low: [f32; 4], high: [f32; 4], at: f32| {
            std::array::from_fn(|channel| low[channel] + (high[channel] - low[channel]) * at)
        };
        let smooth = image.is_smooth();
        let stride = surface.pixmap.width() as usize * 4;
        let coverage = mask.data();
        let data = surface.pixmap.data_mut();
        for row in 0..visible[3] {
            let y = start_y + slope_y * (visible[1] + row) as f32;
            let (top, down) = (y.floor(), y - y.floor());
            let start = (visible[1] + row) as usize * stride + visible[0] as usize * 4;
            let line = &coverage[row as usize * visible[2] as usize..][..visible[2] as usize];
            for (column, cover) in line.iter().enumerate() {
                if *cover == 0 {
                    continue;
                }
                let x = start_x + slope_x * (visible[0] + column as u32) as f32;
                let sampled = if smooth {
                    let (left, across) = (x.floor(), x - x.floor());
                    let (left, top) = (left as i32, top as i32);
                    between(
                        between(texel(left, top), texel(left + 1, top), across),
                        between(texel(left, top + 1), texel(left + 1, top + 1), across),
                        down,
                    )
                } else {
                    // The texel whose square the pixel's centre is in.
                    texel((x + 0.5).floor() as i32, (y + 0.5).floor() as i32)
                };
                let cover = f32::from(*cover) / 255.0;
                let (light, alpha) = match tinted {
                    Some((tint, opacity)) => (
                        tint.map(|channel| channel * sampled[3] / 4095.0 * opacity * cover),
                        sampled[3] * opacity * cover,
                    ),
                    None => (
                        [sampled[0] * cover, sampled[1] * cover, sampled[2] * cover],
                        sampled[3] * cover,
                    ),
                };
                let alpha = (alpha / 4095.0 * 255.0).round().clamp(0.0, 255.0) as u32;
                if alpha == 0 {
                    continue;
                }
                let pixel = &mut data[start + column * 4..][..4];
                self.gamma.over(
                    pixel,
                    light.map(|channel| channel.round().clamp(0.0, 4095.0) as u32),
                    alpha,
                );
            }
        }
    }

    /// Makes the image's texels ready to sample and marks them used: a vector
    /// image rasterized at `size`, a translucent image premultiplied in linear
    /// light, and a photo filtered down to `size`. True when they are in the
    /// cache rather than in the image.
    fn prepare(&mut self, image: &Image, size: [u32; 2]) -> bool {
        let frame = self.stats.frames;
        if let Some(entry) = self.rasters.get_mut(&(image.id(), size)) {
            entry.used = frame;
            return true;
        }
        let settled = |pixel: &[u8; 4]| matches!(pixel[3], 0 | 255);
        let mut texels = match image.pixels() {
            // Filtered from the image's own texels, with translucent ones
            // converted as they are read, so that the photo is not copied: the
            // copy would be the largest allocation here and only the first
            // step reads it.
            Some((width, height, pixels)) if [width, height] != size => {
                let axes = [width > size[0], height > size[1]];
                let Some(mut texels) = photo::halve(
                    pixels,
                    width,
                    height,
                    axes,
                    Some(&mut self.premultiply),
                    &self.gamma,
                ) else {
                    return false;
                };
                while texels.width() > size[0] || texels.height() > size[1] {
                    let axes = [texels.width() > size[0], texels.height() > size[1]];
                    let Some(smaller) = photo::halve(
                        texels.data(),
                        texels.width(),
                        texels.height(),
                        axes,
                        None,
                        &self.gamma,
                    ) else {
                        return false;
                    };
                    texels = smaller;
                }
                let raster = Raster {
                    texels,
                    used: frame,
                    photo: true,
                };
                self.rasters.insert((image.id(), size), raster);
                return true;
            }
            // Texels that are opaque or clear need no conversion, which is
            // most images: only their alpha would have been divided out.
            Some((_, _, pixels))
                if self.settled.contains_key(&image.id())
                    || pixels.as_chunks::<4>().0.iter().all(settled) =>
            {
                self.settled.insert(image.id(), frame);
                return false;
            }
            Some((width, height, pixels)) => {
                let Some(mut texels) = Pixmap::new(width, height) else {
                    return false;
                };
                texels.data_mut().copy_from_slice(pixels);
                texels
            }
            None => {
                let (Some(vector), Some(mut texels)) =
                    (image.vector(), Pixmap::new(size[0], size[1]))
                else {
                    return false;
                };
                let data = vector.rasterize(size[0], size[1]);
                // A vector image that returns the wrong amount is not drawn.
                if data.len() != texels.data().len() {
                    return false;
                }
                texels.data_mut().copy_from_slice(&data);
                texels
            }
        };
        // Scene images are premultiplied in sRGB space and blending is linear,
        // so a translucent texel is stored as the sRGB encoding of its
        // premultiplied linear colour, exactly as the GPU's textures hold it.
        for pixel in texels.data_mut().as_chunks_mut::<4>().0 {
            let alpha = pixel[3];
            if settled(pixel) {
                continue;
            }
            for channel in &mut pixel[..3] {
                *channel = self.premultiply.convert(*channel, alpha, &self.gamma);
            }
        }
        let raster = Raster {
            texels,
            used: frame,
            photo: false,
        };
        self.rasters.insert((image.id(), size), raster);
        true
    }
}
