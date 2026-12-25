//! Turning scene primitives into vertices and per-surface draw lists. Separate
//! from the renderer because it touches no GPU state.

use crate::{
    image, path,
    vertex::{GradientVertex, PathVertex, RoundedVertex, ShadowVertex, UNIT_QUAD, Vertex, ramp},
};
use glassmere_scene::{Brush, Color, Corners, Primitive, Rect, Segment, pixel_rect};
use std::collections::HashSet;

pub(crate) enum Draw {
    Quad {
        start: u32,
        clip: [u32; 4],
    },
    Text(usize),
    /// Consecutive images from one texture under one clip, as a vertex range
    /// of the image buffer.
    Image {
        texture: u32,
        start: u32,
        count: u32,
        clip: [u32; 4],
    },
    /// Composites a child surface. Its vertices reuse `Vertex`: `local` is the
    /// uv and `color[3]` the group opacity.
    Layer {
        surface: usize,
        start: u32,
        clip: [u32; 4],
    },
    /// A rectangle's two triangles, or a path's, as a vertex range of the
    /// gradient buffer.
    Gradient {
        start: u32,
        count: u32,
        clip: [u32; 4],
    },
    Shadow {
        start: u32,
        clip: [u32; 4],
    },
    /// A quad whose corners differ, as six vertices of the rounded quad buffer.
    Rounded {
        start: u32,
        clip: [u32; 4],
    },
    /// One path's triangles, as a vertex range of the path buffer.
    Path {
        start: u32,
        count: u32,
        clip: [u32; 4],
    },
    /// The application's own drawing. Nothing happens while no callback is
    /// registered for `id`, this frame or a later replay of it.
    Custom {
        id: u64,
        rect: Rect,
        clip: [u32; 4],
    },
}

pub(crate) struct PreparedText {
    pub(crate) key: glassmere_text::TextKey,
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) scale: f32,
    pub(crate) clip: [u32; 4],
    pub(crate) color: Color,
}

/// One render pass: the target (index 0) or an offscreen layer. Children always
/// have a larger index than their parent, so passes run in reverse order.
pub(crate) struct Surface {
    pub(crate) size: [u32; 2],
    /// Logical position of the surface's top-left pixel.
    pub(crate) origin: [f32; 2],
    pub(crate) scale: f32,
    /// Index into the layer pool; `None` for the target.
    pub(crate) texture: Option<usize>,
    pub(crate) draws: Vec<Draw>,
}

pub(crate) struct LayerFrame {
    pub(crate) parent: usize,
    pub(crate) clip_depth: usize,
    /// `None` for layers drawn inline as a clip.
    pub(crate) composite: Option<Draw>,
}

/// What one preparation collects while it walks the scene: the clip and layer
/// stacks, the surfaces with their draw lists, the vertices and the text.
pub(crate) struct Recording {
    pub(crate) clips: Vec<Rect>,
    pub(crate) frames: Vec<LayerFrame>,
    /// The surface primitives are drawn into.
    pub(crate) current: usize,
    pub(crate) surfaces: Vec<Surface>,
    /// Largest size a layer may render at.
    pub(crate) cap: [u32; 2],
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) image_vertices: Vec<image::ImageVertex>,
    pub(crate) gradient_vertices: Vec<GradientVertex>,
    pub(crate) shadow_vertices: Vec<ShadowVertex>,
    pub(crate) rounded_vertices: Vec<RoundedVertex>,
    pub(crate) path_vertices: Vec<PathVertex>,
    /// Tessellation output, kept between paths.
    pub(crate) corners: Vec<path::Corner>,
    pub(crate) text_items: Vec<PreparedText>,
    /// Per text batch: its surface and its span of `text_items`.
    pub(crate) text_ranges: Vec<(usize, std::ops::Range<usize>)>,
    pub(crate) active_text: HashSet<glassmere_text::TextKey>,
}

impl Recording {
    pub(crate) fn quad(&mut self, clip: Rect, mut rect: Rect, color: Color, mut radius: f32) {
        let surface = &mut self.surfaces[self.current];
        let mut color = color.linear();
        let [x, y] = surface.origin;
        let across = hairline(&mut rect.x, &mut rect.width, x, surface.scale);
        let down = hairline(&mut rect.y, &mut rect.height, y, surface.scale);
        if across < 1.0 || down < 1.0 {
            color[3] *= across * down;
            radius = 0.0;
        }
        let scissor = scissor(clip.intersect(rect), surface);
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = self.vertices.len() as u32;
        for [x, y] in UNIT_QUAD {
            self.vertices.push(Vertex {
                position: [
                    ((rect.x - origin[0]) + x * rect.width) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - ((rect.y - origin[1]) + y * rect.height) * scale / size[1] as f32 * 2.0,
                ],
                local: [x * rect.width, y * rect.height],
                size: [rect.width, rect.height],
                color,
                radius,
            });
        }
        surface.draws.push(Draw::Quad {
            start,
            clip: scissor,
        });
    }

    /// A quad with a radius at each corner. Four equal ones are a plain quad;
    /// so is a side thinner than a device pixel, which has no corners to see.
    pub(crate) fn rounded_quad(&mut self, clip: Rect, rect: Rect, color: Color, corners: Corners) {
        let surface = &mut self.surfaces[self.current];
        let corners = corners.limited(rect.width, rect.height);
        let thin = rect.width.min(rect.height) * surface.scale < 1.0;
        if thin || corners == Corners::all(corners.top_left) {
            let radius = if thin { 0.0 } else { corners.top_left };
            return self.quad(clip, rect, color, radius);
        }
        let scissor = scissor(clip.intersect(rect), surface);
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        let color = color.linear();
        let radii = [
            corners.top_left,
            corners.top_right,
            corners.bottom_right,
            corners.bottom_left,
        ];
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = self.rounded_vertices.len() as u32;
        for [x, y] in UNIT_QUAD {
            self.rounded_vertices.push(RoundedVertex {
                position: [
                    ((rect.x - origin[0]) + x * rect.width) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - ((rect.y - origin[1]) + y * rect.height) * scale / size[1] as f32 * 2.0,
                ],
                local: [x * rect.width, y * rect.height],
                size: [rect.width, rect.height],
                color,
                radii,
            });
        }
        surface.draws.push(Draw::Rounded {
            start,
            clip: scissor,
        });
    }

    pub(crate) fn path(&mut self, clip: Rect, primitive: &Primitive) {
        let Primitive::Path { path, fill, stroke } = primitive else {
            return;
        };
        let surface = &mut self.surfaces[self.current];
        let pixel = 1.0 / surface.scale;
        let reach = stroke.as_ref().map_or(0.0, |line| path::reach(line, pixel)) + pixel;
        let mut bounds = path.bounds();
        // With no move to begin at, a path starts at the origin, which is none
        // of its points.
        if !matches!(path.segments().first(), Some(Segment::Move(_))) {
            let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
            let (x, y) = (bounds.x.min(0.0), bounds.y.min(0.0));
            bounds = Rect {
                x,
                y,
                width: right.max(0.0) - x,
                height: bottom.max(0.0) - y,
            };
        }
        let bounds = Rect {
            x: bounds.x - reach,
            y: bounds.y - reach,
            width: bounds.width + reach * 2.0,
            height: bounds.height + reach * 2.0,
        };
        let visible = clip.intersect(bounds);
        let scissor = scissor(visible, surface);
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        if let Some(fill) = fill {
            match &fill.brush {
                Brush::Solid(color) if color.3 > 0 => {
                    self.corners.clear();
                    path::fill(path, fill.rule, pixel, &mut self.corners);
                    self.push_path(*color, 1.0, scissor);
                }
                Brush::Linear { .. } | Brush::Radial { .. } => {
                    self.corners.clear();
                    path::fill(path, fill.rule, pixel, &mut self.corners);
                    self.push_path_ramp(path.bounds(), &fill.brush, scissor);
                }
                _ => {}
            }
        }
        if let Some(line) = stroke
            .as_ref()
            .filter(|line| line.color.3 > 0 && line.width > 0.0)
        {
            self.corners.clear();
            let faint = path::stroke(path, line, visible, pixel, &mut self.corners);
            self.push_path(line.color, faint, scissor);
        }
    }

    /// Draws the triangles in `corners`.
    fn push_path(&mut self, color: Color, faint: f32, scissor: [u32; 4]) {
        if self.corners.is_empty() {
            return;
        }
        let surface = &mut self.surfaces[self.current];
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let linear = color.linear();
        let start = self.path_vertices.len() as u32;
        self.path_vertices
            .extend(self.corners.iter().map(|(point, coverage)| PathVertex {
                position: [
                    (point.x - origin[0]) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - (point.y - origin[1]) * scale / size[1] as f32 * 2.0,
                ],
                color: [
                    linear[0],
                    linear[1],
                    linear[2],
                    linear[3] * coverage * faint,
                ],
            }));
        surface.draws.push(Draw::Path {
            start,
            count: self.corners.len() as u32,
            clip: scissor,
        });
    }

    pub(crate) fn gradient(&mut self, clip: Rect, primitive: &Primitive) {
        let &Primitive::Gradient {
            mut rect,
            mut radius,
            from,
            to,
            ref stops,
            radial,
        } = primitive
        else {
            unreachable!()
        };
        let surface = &mut self.surfaces[self.current];
        let [x, y] = surface.origin;
        let across = hairline(&mut rect.x, &mut rect.width, x, surface.scale);
        let down = hairline(&mut rect.y, &mut rect.height, y, surface.scale);
        if across < 1.0 || down < 1.0 {
            radius = 0.0;
        }
        let scissor = scissor(clip.intersect(rect), surface);
        // A ramp needs two ends; one colour is a quad.
        if scissor[2] == 0 || scissor[3] == 0 || stops.len() < 2 {
            return;
        }
        let (offsets, mut colors) = ramp(stops);
        for color in &mut colors {
            color[3] *= across * down;
        }
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = self.gradient_vertices.len() as u32;
        for [x, y] in UNIT_QUAD {
            self.gradient_vertices.push(GradientVertex {
                position: [
                    ((rect.x - origin[0]) + x * rect.width) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - ((rect.y - origin[1]) + y * rect.height) * scale / size[1] as f32 * 2.0,
                ],
                local: [x * rect.width, y * rect.height, rect.width, rect.height],
                ends: [from.x, from.y, to.x, to.y],
                offsets,
                shape: [radius, f32::from(u8::from(radial)), 0.0, 1.0],
                colors,
            });
        }
        surface.draws.push(Draw::Gradient {
            start,
            count: 6,
            clip: scissor,
        });
    }

    /// Draws the triangles in `corners` with a ramp laid out over `bounds`.
    fn push_path_ramp(&mut self, bounds: Rect, brush: &Brush, scissor: [u32; 4]) {
        let (Brush::Linear { from, to, stops } | Brush::Radial { from, to, stops }) = brush else {
            return;
        };
        // A ramp needs two ends, and a shape needs an area to lay it over.
        if self.corners.is_empty() || stops.len() < 2 || bounds.width <= 0.0 || bounds.height <= 0.0
        {
            return;
        }
        let (offsets, colors) = ramp(stops);
        let radial = f32::from(u8::from(matches!(brush, Brush::Radial { .. })));
        let surface = &mut self.surfaces[self.current];
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = self.gradient_vertices.len() as u32;
        self.gradient_vertices
            .extend(self.corners.iter().map(|(point, coverage)| GradientVertex {
                position: [
                    (point.x - origin[0]) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - (point.y - origin[1]) * scale / size[1] as f32 * 2.0,
                ],
                local: [
                    point.x - bounds.x,
                    point.y - bounds.y,
                    bounds.width,
                    bounds.height,
                ],
                ends: [from.x, from.y, to.x, to.y],
                offsets,
                shape: [0.0, radial, 1.0, *coverage],
                colors,
            }));
        surface.draws.push(Draw::Gradient {
            start,
            count: self.corners.len() as u32,
            clip: scissor,
        });
    }

    pub(crate) fn shadow(&mut self, clip: Rect, primitive: &Primitive) {
        let Primitive::Shadow {
            rect,
            radius,
            color,
            blur,
            spread,
            offset,
            inset,
        } = primitive
        else {
            unreachable!()
        };
        let blur = blur.max(0.0);
        // The blurred rectangle: grown by the spread, moved by the
        // offset. A spread that eats it leaves nothing to blur.
        let half = [
            (rect.width / 2.0 + spread).max(0.0),
            (rect.height / 2.0 + spread).max(0.0),
        ];
        let centre = [
            rect.x + rect.width / 2.0 + offset.x,
            rect.y + rect.height / 2.0 + offset.y,
        ];
        let reach = 3.0 * blur;
        // A Gaussian is spent three standard deviations out, and an
        // inset shadow never leaves the rectangle it darkens.
        let drawn = if *inset {
            *rect
        } else {
            Rect {
                x: centre[0] - half[0] - reach,
                y: centre[1] - half[1] - reach,
                width: (half[0] + reach) * 2.0,
                height: (half[1] + reach) * 2.0,
            }
        };
        let surface = &mut self.surfaces[self.current];
        let scissor = scissor(clip.intersect(drawn), surface);
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        let inner = [rect.width / 2.0, rect.height / 2.0];
        let middle = [rect.x + inner[0], rect.y + inner[1]];
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = self.shadow_vertices.len() as u32;
        for [x, y] in UNIT_QUAD {
            let point = [drawn.x + x * drawn.width, drawn.y + y * drawn.height];
            self.shadow_vertices.push(ShadowVertex {
                position: [
                    (point[0] - origin[0]) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - (point[1] - origin[1]) * scale / size[1] as f32 * 2.0,
                ],
                outer: [point[0] - centre[0], point[1] - centre[1], half[0], half[1]],
                inner: [
                    point[0] - middle[0],
                    point[1] - middle[1],
                    inner[0],
                    inner[1],
                ],
                params: [blur, f32::from(u8::from(*inset)), radius + spread, *radius],
                color: color.linear(),
            });
        }
        surface.draws.push(Draw::Shadow {
            start,
            clip: scissor,
        });
    }
}

/// A side of a quad or gradient thinner than a device pixel can fall between
/// pixel centres and draw nothing: it takes the whole pixel its middle is in
/// instead. Returns the part of that pixel it covers, for the alpha.
fn hairline(from: &mut f32, extent: &mut f32, origin: f32, scale: f32) -> f32 {
    let device = *extent * scale;
    if !(device > 0.0 && device < 1.0) {
        return 1.0;
    }
    let middle = (*from + *extent / 2.0 - origin) * scale;
    *from = origin + middle.floor() / scale;
    *extent = 1.0 / scale;
    device
}

/// `rect` in the surface's own physical pixels, rounded outward and clamped.
pub(crate) fn scissor(rect: Rect, surface: &Surface) -> [u32; 4] {
    pixel_rect(rect, surface.origin, surface.scale, surface.size)
}
