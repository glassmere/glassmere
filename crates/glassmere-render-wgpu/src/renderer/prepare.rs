//! What follows recording and comes before drawing: text preparation, vertex
//! upload, statistics, the damage canvas and the layer texture pool.

use super::LayerTexture;
use crate::{
    RenderError, RenderResult, Renderer,
    recording::{Draw, Recording},
    vertex::{UNIT_QUAD, Vertex},
};
use glassmere_scene::{Rect, add_damage, pixel_rect};
use glyphon::{Resolution, TextArea, TextBounds, TextRenderer, Viewport};

impl Renderer {
    /// Lays out and rasterises the recorded text, one batch per renderer.
    pub(super) fn prepare_text(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rec: &Recording,
    ) -> RenderResult<()> {
        // Drawing trims too, but a preparation that failed is never drawn, and
        // the glyphs it reserved would leave a full atlas full for good.
        self.atlas.trim();
        for (index, (surface, range)) in rec.text_ranges.iter().enumerate() {
            if index == self.text_renderers.len() {
                self.text_renderers.push(TextRenderer::new(
                    &mut self.atlas,
                    device,
                    wgpu::MultisampleState::default(),
                    None,
                ));
                self.stats.text_renderer_allocations += 1;
            }
            let buffers = &self.text_system.buffers;
            let areas = rec.text_items[range.clone()].iter().map(|item| TextArea {
                buffer: &buffers[&item.key],
                left: item.left,
                top: item.top,
                scale: item.scale,
                bounds: TextBounds {
                    left: item.clip[0] as i32,
                    top: item.clip[1] as i32,
                    right: (item.clip[0] + item.clip[2]) as i32,
                    bottom: (item.clip[1] + item.clip[3]) as i32,
                },
                default_color: glyphon::Color::rgba(
                    item.color.0,
                    item.color.1,
                    item.color.2,
                    item.color.3,
                ),
                custom_glyphs: &[],
            });
            let viewport = match rec.surfaces[*surface].texture {
                Some(texture) => &self.pool[texture].viewport,
                None => &self.viewport,
            };
            self.text_renderers[index]
                .prepare(
                    device,
                    queue,
                    &mut self.text_system.fonts,
                    &mut self.atlas,
                    viewport,
                    areas,
                    &mut self.swash,
                )
                .map_err(|error| RenderError::PrepareText(Box::new(error)))?;
        }
        // A bounded spare pool avoids recreating GPU buffers when small sections
        // appear/disappear; exceptionally large past scenes do not remain retained.
        self.text_renderers.truncate(rec.text_ranges.len().max(16));
        self.text_system.retain(&rec.active_text);
        Ok(())
    }

    /// Writes the recorded vertices to their retained buffers, growing them
    /// where they no longer fit, and takes the vertex vectors back.
    pub(super) fn upload_vertices(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rec: &mut Recording,
    ) {
        fit_buffers(rec, device.limits().max_buffer_size);
        // Last in the buffer, at the corners of the target: the canvas blit.
        self.blit = rec.vertices.len() as u32;
        rec.vertices.extend(UNIT_QUAD.map(|[u, v]| Vertex {
            position: [u * 2.0 - 1.0, 1.0 - v * 2.0],
            local: [u, v],
            size: [0.0; 2],
            color: [0.0, 0.0, 0.0, 1.0],
            radius: 0.0,
        }));
        if upload(
            device,
            queue,
            "glassmere retained quad vertices",
            &mut self.quad_buffer,
            &mut self.stats.quad_buffer_bytes,
            bytemuck::cast_slice(&rec.vertices),
        ) {
            self.stats.quad_buffer_allocations += 1;
        }
        upload(
            device,
            queue,
            "glassmere retained image vertices",
            &mut self.image_buffer,
            &mut self.image_buffer_bytes,
            bytemuck::cast_slice(&rec.image_vertices),
        );
        upload(
            device,
            queue,
            "glassmere retained gradient vertices",
            &mut self.gradient_buffer,
            &mut self.gradient_buffer_bytes,
            bytemuck::cast_slice(&rec.gradient_vertices),
        );
        upload(
            device,
            queue,
            "glassmere retained shadow vertices",
            &mut self.shadow_buffer,
            &mut self.shadow_buffer_bytes,
            bytemuck::cast_slice(&rec.shadow_vertices),
        );
        upload(
            device,
            queue,
            "glassmere retained rounded quad vertices",
            &mut self.rounded_buffer,
            &mut self.rounded_buffer_bytes,
            bytemuck::cast_slice(&rec.rounded_vertices),
        );
        upload(
            device,
            queue,
            "glassmere retained path vertices",
            &mut self.path_buffer,
            &mut self.path_buffer_bytes,
            bytemuck::cast_slice(&rec.path_vertices),
        );
        self.vertices = std::mem::take(&mut rec.vertices);
        self.image_vertices = std::mem::take(&mut rec.image_vertices);
        self.gradient_vertices = std::mem::take(&mut rec.gradient_vertices);
        self.shadow_vertices = std::mem::take(&mut rec.shadow_vertices);
        self.rounded_vertices = std::mem::take(&mut rec.rounded_vertices);
        self.path_vertices = std::mem::take(&mut rec.path_vertices);
        self.corners = std::mem::take(&mut rec.corners);
    }

    /// Keeps the recorded surfaces for drawing and refreshes the statistics.
    pub(super) fn finish_preparation(&mut self, rec: Recording, target_key: ([u32; 2], u32)) {
        let surfaces = rec.surfaces;
        let count = |wanted: fn(&Draw) -> bool| {
            surfaces
                .iter()
                .flat_map(|surface| &surface.draws)
                .filter(|draw| wanted(draw))
                .count()
        };
        self.stats.image_draws = count(|draw| matches!(draw, Draw::Image { .. }));
        self.stats.gradients = count(|draw| matches!(draw, Draw::Gradient { .. }));
        self.stats.shadows = count(|draw| matches!(draw, Draw::Shadow { .. }));
        self.stats.paths = count(|draw| matches!(draw, Draw::Path { .. }));
        self.stats.quads = count(|draw| matches!(draw, Draw::Quad { .. } | Draw::Rounded { .. }));
        self.stats.draw_calls = count(|_| true);
        self.stats.passes = surfaces.len();
        self.stats.image_uploads = self.images.uploads;
        (self.stats.atlas_pages, self.stats.image_textures) = self.images.counts();
        self.stats.image_bytes = self.images.bytes();
        self.surfaces = surfaces;
        self.prepared_target = Some(target_key);
        self.stats.preparations += 1;
        self.stats.text_batches = rec.text_ranges.len();
        self.stats.layer_textures = self.pool.len();
        let texel = u64::from(self.format.block_copy_size(None).unwrap_or(4));
        self.stats.layer_texture_bytes = self
            .pool
            .iter()
            .map(|texture| u64::from(texture.size[0]) * u64::from(texture.size[1]) * texel)
            .sum();
        let memory = &mut self.stats.memory;
        memory.buffers = self.stats.quad_buffer_bytes
            + self.image_buffer_bytes
            + self.gradient_buffer_bytes
            + self.shadow_buffer_bytes
            + self.rounded_buffer_bytes
            + self.path_buffer_bytes;
        (memory.image_atlas, memory.image_textures) = self.images.bytes_by_kind();
        memory.layers = self.stats.layer_texture_bytes;
        memory.settle();
    }

    /// Brings the canvas to the target at hand and works out how much of this
    /// frame may be kept: the scissors to redraw. `None` means redraw it whole:
    /// there is no damage to go by, or the canvas is new, holds another target
    /// or does not fit.
    pub(super) fn prepare_canvas(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_key: ([u32; 2], u32),
        damage: &[Rect],
    ) -> Option<Vec<[u32; 4]>> {
        let (size, scale) = (target_key.0, f32::from_bits(target_key.1));
        // Hosts that never name damage never pay for a canvas.
        if damage.is_empty() && self.canvas.is_none() {
            return None;
        }
        if self
            .canvas
            .as_ref()
            .is_none_or(|canvas| canvas.size != size)
        {
            // A target past what the device can hold as a texture leaves no
            // canvas at all, and those frames go to the target whole.
            let limit = device.limits().max_texture_dimension_2d;
            let canvas = size
                .iter()
                .all(|side| *side <= limit)
                .then(|| self.layer_texture(device, queue, size));
            let texel = u64::from(self.format.block_copy_size(None).unwrap_or(4));
            self.stats.memory.canvas = canvas
                .as_ref()
                .map_or(0, |_| u64::from(size[0]) * u64::from(size[1]) * texel);
            self.stats.memory.settle();
            self.canvas = canvas;
            self.canvas_holds = None;
        }
        if damage.is_empty() || self.canvas_holds != Some(target_key) {
            return None;
        }
        let mut regions = Vec::new();
        for &rect in damage {
            add_damage(&mut regions, rect);
        }
        Some(
            regions
                .into_iter()
                .map(|rect| pixel_rect(rect, [0.0; 2], scale, size))
                .filter(|clip| clip[2] > 0 && clip[3] > 0)
                .collect(),
        )
    }

    pub(super) fn layer_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
    ) -> LayerTexture {
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("glassmere layer"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glassmere layer"),
            layout: &self.layer_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut viewport = Viewport::new(device, &self.cache);
        viewport.update(
            queue,
            Resolution {
                width: size[0],
                height: size[1],
            },
        );
        LayerTexture {
            size,
            view,
            bind_group,
            viewport,
            idle: 0,
        }
    }
}

/// Cuts what cannot fit a buffer of at most `limit` bytes: the vertices past
/// it, and the draws that read them. A scene too big for the device draws what
/// comes first.
fn fit_buffers(rec: &mut Recording, limit: u64) {
    /// Whether `vertices` held more than fit; `spare` are left room for.
    fn cut<T>(vertices: &mut Vec<T>, limit: u64, spare: usize) -> bool {
        let room = (limit / size_of::<T>() as u64).saturating_sub(spare as u64) as usize;
        let over = vertices.len() > room;
        vertices.truncate(room);
        over
    }
    let trimmed = [
        // The quad buffer keeps room for the canvas blit.
        cut(&mut rec.vertices, limit, UNIT_QUAD.len()),
        cut(&mut rec.image_vertices, limit, 0),
        cut(&mut rec.gradient_vertices, limit, 0),
        cut(&mut rec.shadow_vertices, limit, 0),
        cut(&mut rec.rounded_vertices, limit, 0),
        cut(&mut rec.path_vertices, limit, 0),
    ];
    if !trimmed.contains(&true) {
        return;
    }
    let quads = rec.vertices.len() as u32;
    let images = rec.image_vertices.len() as u32;
    let gradients = rec.gradient_vertices.len() as u32;
    let shadows = rec.shadow_vertices.len() as u32;
    let rounded = rec.rounded_vertices.len() as u32;
    let paths = rec.path_vertices.len() as u32;
    for surface in &mut rec.surfaces {
        surface.draws.retain(|draw| match *draw {
            Draw::Quad { start, .. } | Draw::Layer { start, .. } => start + 6 <= quads,
            Draw::Image { start, count, .. } => start + count <= images,
            Draw::Gradient { start, count, .. } => start + count <= gradients,
            Draw::Shadow { start, .. } => start + 6 <= shadows,
            Draw::Rounded { start, .. } => start + 6 <= rounded,
            Draw::Path { start, count, .. } => start + count <= paths,
            Draw::Text(_) | Draw::Custom { .. } => true,
        });
    }
}

/// Puts `bytes` in `buffer`, growing it to the next power of two, or to the
/// device's largest buffer, first where they do not fit. `capacity` is what the
/// buffer holds now. Says whether the buffer was created anew.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    buffer: &mut Option<wgpu::Buffer>,
    capacity: &mut u64,
    bytes: &[u8],
) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let grow = bytes.len() as u64 > *capacity;
    if grow {
        *capacity = (bytes.len() as u64)
            .next_power_of_two()
            .min(device.limits().max_buffer_size);
        *buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: *capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    queue.write_buffer(buffer.as_ref().unwrap(), 0, bytes);
    grow
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{image::ImageVertex, recording::Surface};
    use bytemuck::Zeroable;
    use glassmere_scene::{
        Brush, Color, Corners, Fill, FillRule, GradientStop, Path, Point, Primitive,
    };
    use std::collections::HashSet;

    /// Each kind of draw is recorded this many times, which is more than the
    /// buffers hold at `LIMIT`.
    const DRAWS: usize = 20;
    /// Holds 39 quad vertices of 44 bytes with 6 left for the blit, 26 image
    /// vertices of 76, 27 shadow vertices of 72, 35 rounded quad vertices of
    /// 56, 9 gradient vertices of 216 and 83 path vertices of 24.
    const LIMIT: u64 = 2_000;

    const RED: Color = Color(255, 0, 0, 255);

    /// A recording of the 64 px square `frame`, with nothing in it.
    fn empty(frame: Rect) -> Recording {
        Recording {
            clips: vec![frame],
            frames: Vec::new(),
            current: 0,
            surfaces: vec![Surface {
                size: [64, 64],
                origin: [0.0; 2],
                scale: 1.0,
                texture: None,
                draws: Vec::new(),
            }],
            cap: [64, 64],
            vertices: Vec::new(),
            image_vertices: Vec::new(),
            gradient_vertices: Vec::new(),
            shadow_vertices: Vec::new(),
            rounded_vertices: Vec::new(),
            path_vertices: Vec::new(),
            corners: Vec::new(),
            text_items: Vec::new(),
            text_ranges: Vec::new(),
            active_text: HashSet::new(),
        }
    }

    /// Every kind of draw `DRAWS` times, then a text and a custom draw. Quads and
    /// layers alternate in the quad buffer.
    fn recording() -> Recording {
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 64.0,
        };
        let origin = Point { x: 0.0, y: 0.0 };
        let mut square = Path::new();
        square
            .move_to(origin)
            .line_to(Point { x: 8.0, y: 0.0 })
            .line_to(Point { x: 8.0, y: 8.0 })
            .line_to(Point { x: 0.0, y: 8.0 })
            .close();
        let mut rec = empty(frame);
        for _ in 0..DRAWS {
            rec.quad(frame, frame, RED, 0.0);
            let start = rec.vertices.len() as u32;
            rec.vertices.extend([Vertex::zeroed(); 6]);
            rec.surfaces[0].draws.push(Draw::Layer {
                surface: 1,
                start,
                clip: [0; 4],
            });
            // Recording an image takes a device: its vertices are made up.
            let start = rec.image_vertices.len() as u32;
            rec.image_vertices.extend([ImageVertex::zeroed(); 6]);
            rec.surfaces[0].draws.push(Draw::Image {
                texture: 0,
                start,
                count: 6,
                clip: [0; 4],
            });
            rec.gradient(
                frame,
                &Primitive::Gradient {
                    rect: frame,
                    radius: 0.0,
                    from: origin,
                    to: Point { x: 1.0, y: 0.0 },
                    stops: vec![
                        GradientStop {
                            at: 0.0,
                            color: RED,
                        },
                        GradientStop {
                            at: 1.0,
                            color: Color::WHITE,
                        },
                    ],
                    radial: false,
                },
            );
            rec.rounded_quad(frame, frame, RED, Corners::top(8.0));
            rec.shadow(
                frame,
                &Primitive::Shadow {
                    rect: frame,
                    radius: 0.0,
                    color: RED,
                    blur: 0.0,
                    spread: 0.0,
                    offset: origin,
                    inset: false,
                },
            );
            rec.path(
                frame,
                &Primitive::Path {
                    path: square.clone(),
                    fill: Some(Fill {
                        brush: Brush::Solid(RED),
                        rule: FillRule::NonZero,
                    }),
                    stroke: None,
                },
            );
        }
        rec.surfaces[0].draws.push(Draw::Text(0));
        rec.surfaces[0].draws.push(Draw::Custom {
            id: 1,
            rect: frame,
            clip: [0; 4],
        });
        rec
    }

    #[test]
    fn what_does_not_fit_the_largest_buffer_is_cut_with_the_draws_that_read_it() {
        let mut rec = recording();
        let draws = rec.surfaces[0].draws.len();
        let corners = rec.path_vertices.len() / DRAWS;
        fit_buffers(&mut rec, u64::MAX);
        assert_eq!(
            rec.surfaces[0].draws.len(),
            draws,
            "a scene that fits is kept"
        );
        fit_buffers(&mut rec, LIMIT);
        assert_eq!(rec.vertices.len(), 39);
        assert_eq!(rec.image_vertices.len(), 26);
        assert_eq!(rec.gradient_vertices.len(), 9);
        assert_eq!(rec.shadow_vertices.len(), 27);
        assert_eq!(rec.rounded_vertices.len(), 35);
        assert_eq!(rec.path_vertices.len(), 83);
        let count =
            |kind: fn(&Draw) -> bool| rec.surfaces[0].draws.iter().filter(|d| kind(d)).count();
        // The draws that read whole six-vertex runs of what is left stay: the
        // first six of the quad buffer alternate between quads and layers.
        assert_eq!(count(|d| matches!(d, Draw::Quad { .. })), 3);
        assert_eq!(count(|d| matches!(d, Draw::Layer { .. })), 3);
        assert_eq!(count(|d| matches!(d, Draw::Image { .. })), 4);
        assert_eq!(count(|d| matches!(d, Draw::Gradient { .. })), 1);
        assert_eq!(count(|d| matches!(d, Draw::Shadow { .. })), 4);
        assert_eq!(count(|d| matches!(d, Draw::Rounded { .. })), 5);
        assert_eq!(count(|d| matches!(d, Draw::Path { .. })), 83 / corners);
        // Neither reads vertices.
        assert_eq!(
            count(|d| matches!(d, Draw::Text(_) | Draw::Custom { .. })),
            2
        );
    }
}
