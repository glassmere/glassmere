//! Walking a scene into a `Recording`: clips, layers, images and text, which
//! need the renderer's caches. Plain shapes are recorded in `crate::recording`.

use crate::{
    Renderer, image,
    recording::{Draw, LayerFrame, PreparedText, Recording, Surface, scissor},
    vertex::{UNIT_QUAD, Vertex},
};
use glassmere_scene::{Color, Point, Primitive, Rect, Scene};
use glyphon::Resolution;
use std::collections::HashSet;

impl Renderer {
    /// Sets up the buffers and the target's own surface for walking a scene,
    /// and ages the layer pool.
    pub(super) fn begin_recording(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        physical_size: [u32; 2],
        scale: f32,
    ) -> Recording {
        self.viewport.update(
            queue,
            Resolution {
                width: physical_size[0],
                height: physical_size[1],
            },
        );
        let viewport = Rect {
            x: 0.0,
            y: 0.0,
            width: physical_size[0] as f32 / scale,
            height: physical_size[1] as f32 / scale,
        };
        let mut vertices = std::mem::take(&mut self.vertices);
        vertices.clear();
        let mut image_vertices = std::mem::take(&mut self.image_vertices);
        image_vertices.clear();
        let mut gradient_vertices = std::mem::take(&mut self.gradient_vertices);
        gradient_vertices.clear();
        let mut shadow_vertices = std::mem::take(&mut self.shadow_vertices);
        shadow_vertices.clear();
        let mut rounded_vertices = std::mem::take(&mut self.rounded_vertices);
        rounded_vertices.clear();
        let mut path_vertices = std::mem::take(&mut self.path_vertices);
        path_vertices.clear();
        self.images.begin();
        let mut draws = self
            .surfaces
            .first_mut()
            .map(|root| std::mem::take(&mut root.draws))
            .unwrap_or_default();
        draws.clear();
        // Layer textures survive two preparations without use, then are released.
        self.pool.retain(|texture| texture.idle < 2);
        for texture in &mut self.pool {
            texture.idle += 1;
        }
        let limit = device.limits().max_texture_dimension_2d;
        Recording {
            clips: vec![viewport],
            frames: Vec::new(),
            current: 0,
            surfaces: vec![Surface {
                size: physical_size,
                origin: [0.0; 2],
                scale,
                texture: None,
                draws,
            }],
            cap: physical_size.map(|side| side.saturating_mul(2).min(limit)),
            vertices,
            image_vertices,
            gradient_vertices,
            shadow_vertices,
            rounded_vertices,
            path_vertices,
            corners: std::mem::take(&mut self.corners),
            text_items: Vec::new(),
            text_ranges: Vec::new(),
            active_text: HashSet::new(),
        }
    }

    /// Turns the scene's primitives into vertices and per-surface draw lists.
    pub(super) fn record_scene(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rec: &mut Recording,
        scene: &Scene,
    ) {
        let close = Primitive::PopLayer;
        let mut primitives = scene.primitives.iter();
        loop {
            let primitive = match primitives.next() {
                Some(primitive) => primitive,
                None if rec.frames.is_empty() => break,
                // Layers left open still composite.
                None => &close,
            };
            let clip = *rec.clips.last().unwrap();
            match primitive {
                Primitive::PushClip(rect) => rec.clips.push(clip.intersect(*rect)),
                Primitive::PopClip => {
                    if rec.clips.len() > rec.frames.last().map_or(1, |frame| frame.clip_depth + 1) {
                        rec.clips.pop();
                    }
                }
                Primitive::PushLayer { .. } => {
                    self.record_push_layer(device, queue, rec, clip, primitive);
                }
                Primitive::PopLayer => {
                    if let Some(frame) = rec.frames.pop() {
                        rec.clips.truncate(frame.clip_depth);
                        rec.current = frame.parent;
                        rec.surfaces[rec.current].draws.extend(frame.composite);
                    }
                }
                Primitive::Quad {
                    rect,
                    color,
                    radius,
                } => rec.quad(clip, *rect, *color, *radius),
                Primitive::RoundedQuad {
                    rect,
                    color,
                    corners,
                } => rec.rounded_quad(clip, *rect, *color, *corners),
                Primitive::Image { .. } => self.record_image(device, queue, rec, clip, primitive),
                Primitive::Gradient { .. } => rec.gradient(clip, primitive),
                Primitive::Shadow { .. } => rec.shadow(clip, primitive),
                Primitive::Path { .. } => rec.path(clip, primitive),
                Primitive::Custom { rect, id } => {
                    let surface = &mut rec.surfaces[rec.current];
                    let scissor = scissor(clip.intersect(*rect), surface);
                    if scissor[2] == 0 || scissor[3] == 0 {
                        continue;
                    }
                    surface.draws.push(Draw::Custom {
                        id: *id,
                        rect: Rect {
                            x: rect.x - surface.origin[0],
                            y: rect.y - surface.origin[1],
                            ..*rect
                        },
                        clip: scissor,
                    });
                }
                Primitive::Text { .. }
                | Primitive::StyledText { .. }
                | Primitive::RichText { .. } => self.record_text(rec, clip, primitive),
                _ => debug_assert!(false, "unhandled primitive {primitive:?}"),
            }
        }
    }

    /// Opens a layer: inline as a clip where it is opaque and untransformed,
    /// otherwise as an offscreen surface composited at its pop.
    fn record_push_layer(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rec: &mut Recording,
        clip: Rect,
        primitive: &Primitive,
    ) {
        let Primitive::PushLayer {
            bounds,
            opacity,
            transform,
        } = primitive
        else {
            unreachable!()
        };
        let mut frame = LayerFrame {
            parent: rec.current,
            clip_depth: rec.clips.len(),
            composite: None,
        };
        if *opacity >= 1.0 && transform.is_identity() {
            rec.clips.push(clip.intersect(*bounds));
            rec.frames.push(frame);
            return;
        }
        let parent = &rec.surfaces[rec.current];
        let (origin, scale) = (parent.origin, parent.scale);
        // Snapped to the parent's pixel grid, so an untransformed
        // composite maps texels onto pixels one to one.
        let x = ((bounds.x - origin[0]) * scale).floor();
        let y = ((bounds.y - origin[1]) * scale).floor();
        let width = (((bounds.x + bounds.width - origin[0]) * scale).ceil() - x).max(1.0);
        let height = (((bounds.y + bounds.height - origin[1]) * scale).ceil() - y).max(1.0);
        // Oversized layers render at a lower resolution instead.
        let fit = (rec.cap[0] as f32 / width)
            .min(rec.cap[1] as f32 / height)
            .min(1.0);
        let size = [
            ((width * fit).ceil() as u32).clamp(1, rec.cap[0]),
            ((height * fit).ceil() as u32).clamp(1, rec.cap[1]),
        ];
        let child_origin = [origin[0] + x / scale, origin[1] + y / scale];
        let child_scale = scale * fit;
        let corners = UNIT_QUAD.map(|[u, v]| {
            let point = transform.apply(Point {
                x: child_origin[0] + u * size[0] as f32 / child_scale,
                y: child_origin[1] + v * size[1] as f32 / child_scale,
            });
            (u, v, point)
        });
        let min = |f: fn(Point) -> f32| {
            corners
                .iter()
                .map(|corner| f(corner.2))
                .fold(f32::INFINITY, f32::min)
        };
        let (left, top) = (min(|p| p.x), min(|p| p.y));
        let covered = Rect {
            x: left,
            y: top,
            width: -min(|p| -p.x) - left,
            height: -min(|p| -p.y) - top,
        };
        // The clip at the push bounds the composite; rotated groups
        // are scissored by their bounding box.
        let composite_clip = scissor(clip.intersect(covered), parent);
        if !(*opacity > 0.0 && bounds.width > 0.0 && bounds.height > 0.0)
            || composite_clip[2] == 0
            || composite_clip[3] == 0
        {
            // Invisible: an empty clip culls the content.
            rec.clips.push(Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            });
            rec.frames.push(frame);
            return;
        }
        let start = rec.vertices.len() as u32;
        let parent_size = parent.size;
        rec.vertices.extend(corners.map(|(u, v, point)| Vertex {
            position: [
                (point.x - origin[0]) * scale / parent_size[0] as f32 * 2.0 - 1.0,
                1.0 - (point.y - origin[1]) * scale / parent_size[1] as f32 * 2.0,
            ],
            local: [u, v],
            size: [0.0; 2],
            color: [0.0, 0.0, 0.0, opacity.min(1.0)],
            radius: 0.0,
        }));
        let texture = self.take_layer_texture(device, queue, size);
        frame.composite = Some(Draw::Layer {
            surface: rec.surfaces.len(),
            start,
            clip: composite_clip,
        });
        rec.frames.push(frame);
        rec.clips.push(*bounds);
        rec.current = rec.surfaces.len();
        rec.surfaces.push(Surface {
            size,
            origin: child_origin,
            scale: child_scale,
            texture: Some(texture),
            draws: Vec::new(),
        });
    }

    /// The index in the pool of a texture of `size` that no surface of this
    /// frame uses, made when there is none, and marks it used.
    fn take_layer_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
    ) -> usize {
        let texture = match self
            .pool
            .iter()
            .position(|texture| texture.idle > 0 && texture.size == size)
        {
            Some(index) => index,
            None => {
                let created = self.layer_texture(device, queue, size);
                self.pool.push(created);
                self.pool.len() - 1
            }
        };
        self.pool[texture].idle = 0;
        texture
    }

    fn record_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rec: &mut Recording,
        clip: Rect,
        primitive: &Primitive,
    ) {
        let Primitive::Image {
            rect,
            image,
            source,
            tint,
            radius,
        } = primitive
        else {
            unreachable!()
        };
        let surface = &mut rec.surfaces[rec.current];
        let visible = scissor(clip.intersect(*rect), surface);
        if visible[2] == 0 || visible[3] == 0 || source.width == 0.0 || source.height == 0.0 {
            return;
        }
        let raster = self
            .images
            .raster_size(image, *rect, *source, surface.scale);
        let Some(place) = self.images.ensure(device, queue, image, raster) else {
            return;
        };
        // `source` in texels of the placement, which differ from the
        // image's units for vector rasters and downscaled photos.
        let natural = image.size();
        let texels = |at: f32, length: f32, natural: f32, axis: usize| {
            let (start, side) = (place.rect[axis] as f32, place.rect[axis + 2] as f32);
            let from = start + at * side / natural;
            let to = from + length * side / natural;
            // Half a texel inside both the source and the image, so
            // filtering blends in nothing from beyond either.
            let low = from.min(to).max(start) + 0.5;
            let high = from.max(to).min(start + side) - 0.5;
            let (low, high) = if low > high {
                ((low + high) / 2.0, (low + high) / 2.0)
            } else {
                (low, high)
            };
            [from, to, low, high].map(|texel| texel / place.texture_size[axis] as f32)
        };
        let u = texels(source.x, source.width, natural.width, 0);
        let v = texels(source.y, source.height, natural.height, 1);
        let (origin, scale, size) = (surface.origin, surface.scale, surface.size);
        let start = rec.image_vertices.len() as u32;
        for [x, y] in UNIT_QUAD {
            rec.image_vertices.push(image::ImageVertex {
                position: [
                    ((rect.x - origin[0]) + x * rect.width) * scale / size[0] as f32 * 2.0 - 1.0,
                    1.0 - ((rect.y - origin[1]) + y * rect.height) * scale / size[1] as f32 * 2.0,
                ],
                uv: [u[0] + x * (u[1] - u[0]), v[0] + y * (v[1] - v[0])],
                local: [x * rect.width, y * rect.height],
                size: [rect.width, rect.height],
                tint: tint.map_or([0.0, 0.0, 0.0, 1.0], Color::linear),
                params: [
                    *radius,
                    f32::from(u8::from(tint.is_some())),
                    f32::from(u8::from(!image.is_smooth())),
                ],
                bounds: [u[2], v[2], u[3], v[3]],
            });
        }
        // The scissor is the clip alone, so neighbours can share a draw.
        let clip = scissor(clip, surface);
        match surface.draws.last_mut() {
            Some(Draw::Image {
                texture,
                start: first,
                count,
                clip: last,
            }) if *texture == place.texture && *last == clip && *first + *count == start => {
                *count += 6;
            }
            _ => surface.draws.push(Draw::Image {
                texture: place.texture,
                start,
                count: 6,
                clip,
            }),
        }
    }

    fn record_text(&mut self, rec: &mut Recording, clip: Rect, primitive: &Primitive) {
        let (Primitive::Text { rect, color, .. }
        | Primitive::StyledText { rect, color, .. }
        | Primitive::RichText { rect, color, .. }) = primitive
        else {
            unreachable!()
        };
        let key = match primitive {
            Primitive::Text {
                text, font_size, ..
            } => self.text_system.ensure(text, *font_size),
            Primitive::StyledText { text, style, .. } => {
                self.text_system
                    .ensure_styled(text, style, Some(rect.width))
            }
            Primitive::RichText { spans, style, .. } => {
                self.text_system.ensure_rich(spans, style, Some(rect.width))
            }
            _ => unreachable!(),
        };
        rec.active_text.insert(key.clone());
        let surface = &mut rec.surfaces[rec.current];
        let scissor = scissor(clip.intersect(*rect), surface);
        if scissor[2] == 0 || scissor[3] == 0 {
            return;
        }
        let index = rec.text_items.len();
        rec.text_items.push(PreparedText {
            key,
            left: (rect.x - surface.origin[0]) * surface.scale,
            top: (rect.y - surface.origin[1]) * surface.scale,
            scale: surface.scale,
            clip: scissor,
            color: *color,
        });
        // Clips are attached to each text area. Adjacent text may be
        // batched across clip commands, but never across a painted quad
        // or a composited layer.
        if let Some(Draw::Text(batch)) = surface.draws.last() {
            rec.text_ranges[*batch].1.end = index + 1;
        } else {
            surface.draws.push(Draw::Text(rec.text_ranges.len()));
            rec.text_ranges.push((rec.current, index..index + 1));
        }
    }
}
