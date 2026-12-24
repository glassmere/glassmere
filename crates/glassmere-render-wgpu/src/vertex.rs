//! The vertex layouts the pipelines read, and the gradient ramp packed into
//! one of them. Separate because recording fills them and the renderer uploads them.

use crate::MAX_GRADIENT_STOPS;
use glassmere_scene::GradientStop;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 2],
    pub(crate) local: [f32; 2],
    pub(crate) size: [f32; 2],
    pub(crate) color: [f32; 4],
    pub(crate) radius: f32,
}

/// A quad whose corners have radii of their own, kept apart from `Vertex` so
/// that the many quads that are plain stay at their size.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct RoundedVertex {
    pub(crate) position: [f32; 2],
    pub(crate) local: [f32; 2],
    pub(crate) size: [f32; 2],
    pub(crate) color: [f32; 4],
    /// Top left, top right, bottom right and bottom left.
    pub(crate) radii: [f32; 4],
}

impl RoundedVertex {
    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32x4
    ];
}

// The stops ride along in every vertex, which is wide but keeps the
// ramp to one buffer and no bind group. A uniform buffer if scenes ever hold
// thousands of gradients.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct GradientVertex {
    pub(crate) position: [f32; 2],
    /// Position inside the rectangle, then its size, in logical pixels.
    pub(crate) local: [f32; 4],
    /// Where the ramp starts and ends, in the rectangle's own units.
    pub(crate) ends: [f32; 4],
    /// Where the stops sit; slots past the last stop repeat it.
    pub(crate) offsets: [f32; MAX_GRADIENT_STOPS],
    /// Corner radius, 1 for a radial ramp, then 1 for a path's triangles and
    /// how much of the pixel the path covers at this corner.
    pub(crate) shape: [f32; 4],
    /// The stop colours, in linear light.
    pub(crate) colors: [[f32; 4]; MAX_GRADIENT_STOPS],
}

impl GradientVertex {
    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 14] = wgpu::vertex_attr_array![
        0 => Float32x2, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
        5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4,
        10 => Float32x4, 11 => Float32x4, 12 => Float32x4, 13 => Float32x4
    ];
}

/// The offsets and linear colours of `stops`, of which there is at least one.
/// Stops past the eighth are dropped; the slots left over repeat the last one
/// and mix into nothing. An offset out of order or out of range is pushed into
/// place, as the CPU and embedded renderers push it.
pub(crate) fn ramp(
    stops: &[GradientStop],
) -> ([f32; MAX_GRADIENT_STOPS], [[f32; 4]; MAX_GRADIENT_STOPS]) {
    let kept = stops.len().min(MAX_GRADIENT_STOPS);
    let mut offsets = [0.0; MAX_GRADIENT_STOPS];
    let mut colors = [[0.0; 4]; MAX_GRADIENT_STOPS];
    let mut last = 0.0_f32;
    for (index, (offset, color)) in offsets.iter_mut().zip(&mut colors).enumerate() {
        let stop = stops[index.min(kept - 1)];
        last = stop.at.clamp(0.0, 1.0).max(last);
        *offset = last;
        *color = stop.color.linear();
    }
    (offsets, colors)
}

/// A corner of a path's triangles; the alpha is the colour's times how much
/// of the pixel the shape covers there.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct PathVertex {
    pub(crate) position: [f32; 2],
    pub(crate) color: [f32; 4],
}

impl PathVertex {
    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ShadowVertex {
    pub(crate) position: [f32; 2],
    /// Position relative to the blurred rectangle's centre, then its half extents.
    pub(crate) outer: [f32; 4],
    /// The same for the rectangle an inset shadow darkens the inside of.
    pub(crate) inner: [f32; 4],
    /// Blur standard deviation, 1 for an inset shadow, then the corner radius
    /// of the blurred rectangle and of the original one.
    pub(crate) params: [f32; 4],
    pub(crate) color: [f32; 4],
}

impl ShadowVertex {
    pub(crate) const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x2, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
    ];
}

/// The two triangles of a unit square, as corner offsets.
pub(crate) const UNIT_QUAD: [[f32; 2]; 6] = [
    [0.0, 0.0],
    [1.0, 0.0],
    [0.0, 1.0],
    [0.0, 1.0],
    [1.0, 0.0],
    [1.0, 1.0],
];

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_scene::Color;

    /// The CPU and embedded renderers walk the same ramp.
    #[test]
    fn a_stop_out_of_order_or_out_of_range_is_pushed_into_place() {
        let offsets = |at: [f32; 4]| {
            let stops = at.map(|at| GradientStop {
                at,
                color: Color::WHITE,
            });
            ramp(&stops).0
        };
        assert_eq!(
            offsets([-1.0, 1.5, 0.25, 0.5]),
            [0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]
        );
        assert_eq!(
            offsets([f32::NAN, 0.8, f32::NAN, 0.2]),
            [0.0, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8, 0.8]
        );
    }

    /// The shader and the vertex layout are written out for as many stops as
    /// `MAX_GRADIENT_STOPS`, which the CPU and embedded renderers drop at too.
    #[test]
    fn the_gradient_shader_and_vertex_hold_as_many_stops_as_the_constant() {
        let shader = include_str!("gradient.wgsl");
        let stops = MAX_GRADIENT_STOPS;
        assert!(shader.contains(&format!("array<f32, {stops}>(")));
        assert!(shader.contains(&format!("array<vec4<f32>, {stops}>(")));
        assert!(shader.contains(&format!("i < {stops};")));
        assert!(shader.contains(&format!("color{}: vec4<f32>", stops - 1)));
        assert!(!shader.contains(&format!("color{stops}: vec4<f32>")));
        // The position, local, ends, shape, and offsets in groups of four,
        // before a colour for every stop.
        assert_eq!(
            GradientVertex::ATTRIBUTES.len(),
            4 + stops.div_ceil(4) + stops
        );
    }
}
