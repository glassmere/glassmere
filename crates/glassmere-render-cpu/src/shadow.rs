//! Box shadows: the Gaussian of a rounded box in closed form, as the GPU's
//! shadow shader works it out, and the draw that lays it down.
use crate::CpuRenderer;
use crate::skia::rounded;
use crate::surface::Surface;
use glassmere_scene::{Color, Point, Rect};
use tiny_skia::FillRule;

/// Abramowitz and Stegun 7.1.26, the approximation shader code uses.
fn erf(x: f32) -> f32 {
    let (sign, magnitude) = (x.signum(), x.abs());
    let mut value =
        1.0 + (0.278_393 + (0.230_389 + 0.078_108 * magnitude * magnitude) * magnitude) * magnitude;
    value *= value;
    sign - sign / (value * value)
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    (-(x * x) / (2.0 * sigma * sigma)).exp() / ((2.0 * std::f32::consts::PI).sqrt() * sigma)
}

/// How much of a rounded rectangle covers a point, with a soft pixel edge.
fn rounded_coverage(point: [f32; 2], half: [f32; 2], corner: f32) -> f32 {
    let q = [
        point[0].abs() - half[0] + corner,
        point[1].abs() - half[1] + corner,
    ];
    let outside = [q[0].max(0.0), q[1].max(0.0)];
    let distance = outside[0].hypot(outside[1]) + q[0].max(q[1]).min(0.0) - corner;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// The Gaussian integral over a rounded box: an erf along one axis, sampled
/// four times along the other.
fn rounded_box_shadow(half: [f32; 2], point: [f32; 2], sigma: f32, corner: f32) -> f32 {
    let shadow_x = |x: f32, y: f32| {
        let delta = (half[1] - corner - y.abs()).min(0.0);
        let curved = half[0] - corner + (corner * corner - delta * delta).max(0.0).sqrt();
        let scale = (0.5f32).sqrt() / sigma;
        let low = 0.5 + 0.5 * erf((x - curved) * scale);
        let high = 0.5 + 0.5 * erf((x + curved) * scale);
        high - low
    };
    let (low, high) = (point[1] - half[1], point[1] + half[1]);
    let start = (-3.0 * sigma).clamp(low, high);
    let end = (3.0 * sigma).clamp(low, high);
    let step = (end - start) / 4.0;
    let mut y = start + step * 0.5;
    let mut value = 0.0;
    for _ in 0..4 {
        value += shadow_x(point[0], point[1] - y) * gaussian(y, sigma) * step;
        y += step;
    }
    value
}

impl CpuRenderer {
    /// A blurred rounded rectangle, by the same approximation the GPU uses:
    /// four Gaussian-weighted samples of an erf-integrated rounded profile.
    /// The blurred shape is `rect` grown by `spread` on every side and moved by
    /// `offset`. An outer shadow is that shape; an inset one is what the shape
    /// does not cover, inside the unmoved `rect`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of `Primitive::Shadow`, and where to draw them"
    )]
    pub(crate) fn shadow(
        &self,
        surface: &mut Surface,
        visible: [u32; 4],
        rect: Rect,
        radius: f32,
        color: Color,
        blur: f32,
        spread: f32,
        offset: Point,
        inset: bool,
    ) {
        // A spread that eats the rectangle leaves nothing to blur: an outer
        // shadow is not drawn, and an inset one darkens all of `rect`.
        let half = [
            (rect.width / 2.0 + spread).max(0.0),
            (rect.height / 2.0 + spread).max(0.0),
        ];
        let empty = half[0] <= 0.0 || half[1] <= 0.0;
        if empty && !inset {
            return;
        }
        let centre = [
            rect.x + rect.width / 2.0 + offset.x,
            rect.y + rect.height / 2.0 + offset.y,
        ];
        let corner = (radius + spread).clamp(0.0, half[0].min(half[1]));
        let sigma = blur.max(0.0);
        if ![half[0], half[1], centre[0], centre[1], sigma, corner]
            .iter()
            .all(|value| value.is_finite())
        {
            return;
        }
        let rgb = [color.0, color.1, color.2];
        let stride = surface.pixmap.width() as usize * 4;
        let (origin, scale) = (surface.origin, surface.scale);
        // Inside a rectangle the blur only darkens its own edge, so the plain
        // coverage of the rectangle bounds it.
        let inner = inset.then(|| {
            let path = rounded(rect, radius)?;
            surface.mask(visible, &path, FillRule::Winding, radius > 0.0)
        });
        if inset && inner.as_ref().is_none_or(Option::is_none) {
            return;
        }
        let inner = inner.flatten();
        // One thinner than a pixel keeps the part it covers, as a quad does.
        let tiles = corner <= 0.0 && half[0].min(half[1]) * 2.0 * scale >= 1.0;
        let data = surface.pixmap.data_mut();
        for row in 0..visible[3] {
            let y = origin[1] + ((visible[1] + row) as f32 + 0.5) / scale - centre[1];
            let start = (visible[1] + row) as usize * stride + visible[0] as usize * 4;
            for column in 0..visible[2] {
                let x = origin[0] + ((visible[0] + column) as f32 + 0.5) / scale - centre[0];
                let mut coverage = if empty {
                    0.0
                } else if sigma <= 0.0 && tiles {
                    // A square one tiles: it takes the pixels whose centres it
                    // holds, as a square quad and the GPU's shader do.
                    let holds = |at: f32, half: f32| -half <= at && at < half;
                    f32::from(u8::from(holds(x, half[0]) && holds(y, half[1])))
                } else if sigma <= 0.0 {
                    rounded_coverage([x, y], half, corner)
                } else {
                    rounded_box_shadow(half, [x, y], sigma, corner)
                };
                if inset {
                    let at = (row * visible[2] + column) as usize;
                    let within = inner
                        .as_ref()
                        .map_or(0.0, |mask| f32::from(mask.data()[at]) / 255.0);
                    coverage = (1.0 - coverage) * within;
                }
                let alpha = (coverage.clamp(0.0, 1.0) * f32::from(color.3)).round() as u32;
                if alpha == 0 {
                    continue;
                }
                let pixel = &mut data[start + column as usize * 4..][..4];
                let light = self.gamma.light(rgb, alpha);
                let at = [visible[0] + column, visible[1] + row];
                self.gamma.over_dithered(pixel, light, alpha, at);
            }
        }
    }
}
