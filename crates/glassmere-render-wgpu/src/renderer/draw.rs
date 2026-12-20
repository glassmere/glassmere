//! Running the prepared frame's render passes, layers first and the target last.

use crate::{
    CustomDraw, RenderError, RenderResult, Renderer, profile,
    recording::{Draw, Surface},
    vertex::{UNIT_QUAD, Vertex},
};
use glassmere_scene::Color;
use glyphon::Viewport;

impl Renderer {
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        clear: Color,
        damage: Option<Vec<[u32; 4]>>,
    ) -> RenderResult<()> {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("glassmere frame"),
        });
        self.stats.frames += 1;
        let target_size = self.surfaces[0].size;
        self.stats.redrawn = match &damage {
            Some(clips) => clips
                .iter()
                .map(|clip| u64::from(clip[2]) * u64::from(clip[3]))
                .sum(),
            None => u64::from(target_size[0]) * u64::from(target_size[1]),
        };
        if self.profiling && self.timestamps_supported {
            self.timestamps
                .get_or_insert_with(|| profile::Timestamps::new(device, queue))
                .collect(device);
        }
        // A pass that loads the last frame is never cleared, so whatever the
        // damaged rectangle held stays under what is drawn over it. Anything
        // that was there and is not drawn again, a popup above all, would
        // show through. The clear colour goes down first.
        if damage.is_some() {
            self.write_clear_quad(device, queue, target_size, clear);
        }
        let mut timed = Vec::new();
        // Children first: every layer is complete before its parent samples it.
        for surface in self.surfaces.iter().rev() {
            let (view, viewport, clear) = match surface.texture {
                Some(texture) => {
                    self.stats.layer_passes += 1;
                    let texture = &self.pool[texture];
                    (&texture.view, &texture.viewport, [0.0; 4])
                }
                // The target's own pass goes to the canvas while there is one.
                None => match &self.canvas {
                    Some(canvas) => (&canvas.view, &self.viewport, clear.linear()),
                    None => (target, &self.viewport, clear.linear()),
                },
            };
            // Only the target's pass may keep anything; layers are drawn afresh.
            let confine = damage.as_deref().filter(|_| surface.texture.is_none());
            let timestamp_writes = pass_timestamps(self.timestamps.as_ref(), &mut timed, surface);
            // The lifetime is dropped so custom draws can be handed the pass;
            // the encoder stays locked until the pass ends either way.
            let mut pass = begin_pass(&mut encoder, view, clear, confine, timestamp_writes);
            // Each damaged region is cleared and drawn over before the next,
            // so that regions that overlap still end as the scene.
            let regions: Vec<Option<[u32; 4]>> = match confine {
                Some(clips) => clips.iter().copied().map(Some).collect(),
                None => vec![None],
            };
            for confine in regions {
                if let Some(clip) = confine
                    && let Some(quad) = &self.clear_quad
                {
                    pass.set_pipeline(&self.clear_pipeline);
                    pass.set_vertex_buffer(0, quad.slice(..));
                    pass.set_scissor_rect(clip[0], clip[1], clip[2], clip[3]);
                    pass.draw(0..6, 0..1);
                }
                for draw in &surface.draws {
                    let clip = draw_clip(draw, surface.size);
                    let clip = confine.map_or(clip, |damage| intersect(clip, damage));
                    if clip[2] == 0 || clip[3] == 0 {
                        continue;
                    }
                    pass.set_scissor_rect(clip[0], clip[1], clip[2], clip[3]);
                    match draw {
                        Draw::Custom { id, rect, .. } => {
                            if let Some(draw) = self.custom.get_mut(id) {
                                draw(CustomDraw {
                                    device,
                                    queue,
                                    pass: &mut pass,
                                    rect: *rect,
                                    scale: surface.scale,
                                    target_size: surface.size,
                                    format: self.format,
                                });
                                // Pipeline, vertex buffer and scissor are set again
                                // by every draw that follows, but nothing else is:
                                // the viewport a callback left would stay.
                                let size = surface.size.map(|side| side as f32);
                                pass.set_viewport(0.0, 0.0, size[0], size[1], 0.0, 1.0);
                            }
                        }
                        _ => self.draw_batch(&mut pass, draw, viewport)?,
                    }
                }
            }
        }
        self.blit_canvas(&mut encoder, target);
        if self.canvas.is_some() {
            self.canvas_holds = self.prepared_target;
        }
        let frame = self.stats.frames;
        let slot = self
            .timestamps
            .as_mut()
            .filter(|_| !timed.is_empty())
            .map(|timestamps| timestamps.resolve(device, &mut encoder, frame, timed));
        queue.submit(Some(encoder.finish()));
        if let (Some(timestamps), Some(slot)) = (&mut self.timestamps, slot) {
            // Mapping is asked for after the submission that fills the buffer;
            // a later frame's `collect` picks the result up.
            timestamps.submitted(slot);
            self.stats.memory.profiling = timestamps.bytes();
            self.stats.memory.settle();
        }
        self.atlas.trim();
        Ok(())
    }

    /// Writes the quad that clears a damaged region to the clear colour.
    fn write_clear_quad(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_size: [u32; 2],
        clear: Color,
    ) {
        let size = target_size.map(|side| side as f32);
        let colour = clear.linear();
        // A pixel wider than the surface on every side, so that the
        // shape's own antialiasing falls outside it.
        let vertices: Vec<Vertex> = UNIT_QUAD
            .into_iter()
            .map(|[u, v]| Vertex {
                position: [u * 2.0 - 1.0, 1.0 - v * 2.0],
                local: [u * (size[0] + 2.0) - 1.0, v * (size[1] + 2.0) - 1.0],
                size: [size[0] + 2.0, size[1] + 2.0],
                color: colour,
                radius: 0.0,
            })
            .collect();
        let bytes = bytemuck::cast_slice(&vertices);
        let buffer = self.clear_quad.get_or_insert_with(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glassmere damage clear"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(buffer, 0, bytes);
    }

    /// Issues one batch of vertices or text. The application's own drawing,
    /// `Draw::Custom`, is `draw`'s, which owns the callbacks.
    fn draw_batch(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        draw: &Draw,
        viewport: &Viewport,
    ) -> RenderResult<()> {
        match draw {
            Draw::Quad { start, .. } => {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, vertices(self.quad_buffer.as_ref()));
                pass.draw(*start..*start + 6, 0..1);
            }
            Draw::Text(index) => {
                self.text_renderers[*index]
                    .render(&self.atlas, viewport, pass)
                    .map_err(|error| RenderError::DrawText(Box::new(error)))?;
            }
            Draw::Image {
                texture,
                start,
                count,
                ..
            } => {
                pass.set_pipeline(&self.image_pipeline);
                pass.set_bind_group(0, self.images.bind_group(*texture), &[]);
                pass.set_vertex_buffer(0, vertices(self.image_buffer.as_ref()));
                pass.draw(*start..*start + *count, 0..1);
            }
            Draw::Layer {
                surface: child,
                start,
                ..
            } => {
                let texture = self.surfaces[*child].texture.unwrap();
                pass.set_pipeline(&self.layer_pipeline);
                pass.set_bind_group(0, &self.pool[texture].bind_group, &[]);
                pass.set_vertex_buffer(0, vertices(self.quad_buffer.as_ref()));
                pass.draw(*start..*start + 6, 0..1);
            }
            Draw::Gradient { start, count, .. } => {
                pass.set_pipeline(&self.gradient_pipeline);
                pass.set_vertex_buffer(0, vertices(self.gradient_buffer.as_ref()));
                pass.draw(*start..*start + *count, 0..1);
            }
            Draw::Shadow { start, .. } => {
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_vertex_buffer(0, vertices(self.shadow_buffer.as_ref()));
                pass.draw(*start..*start + 6, 0..1);
            }
            Draw::Rounded { start, .. } => {
                pass.set_pipeline(&self.rounded_pipeline);
                pass.set_vertex_buffer(0, vertices(self.rounded_buffer.as_ref()));
                pass.draw(*start..*start + 6, 0..1);
            }
            Draw::Path { start, count, .. } => {
                pass.set_pipeline(&self.path_pipeline);
                pass.set_vertex_buffer(0, vertices(self.path_buffer.as_ref()));
                pass.draw(*start..*start + *count, 0..1);
            }
            Draw::Custom { .. } => {}
        }
        Ok(())
    }

    /// Puts the canvas on the target.
    fn blit_canvas(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        // A swapchain texture keeps nothing between frames, so the canvas goes
        // on it whole. Premultiplied blending over nothing copies it exactly.
        if let Some(canvas) = &self.canvas {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glassmere canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.layer_pipeline);
            pass.set_bind_group(0, &canvas.bind_group, &[]);
            pass.set_vertex_buffer(0, vertices(self.quad_buffer.as_ref()));
            pass.draw(self.blit..self.blit + 6, 0..1);
        }
    }
}

/// A retained vertex buffer, whole. A draw reads one only if recording
/// uploaded it.
fn vertices(buffer: Option<&wgpu::Buffer>) -> wgpu::BufferSlice<'_> {
    buffer.expect("a draw's vertices are uploaded").slice(..)
}

/// The scissor a draw is clipped to.
fn draw_clip(draw: &Draw, size: [u32; 2]) -> [u32; 4] {
    match draw {
        Draw::Quad { clip, .. }
        | Draw::Image { clip, .. }
        | Draw::Layer { clip, .. }
        | Draw::Gradient { clip, .. }
        | Draw::Shadow { clip, .. }
        | Draw::Rounded { clip, .. }
        | Draw::Path { clip, .. }
        | Draw::Custom { clip, .. } => *clip,
        // Each text area carries its own bounds into glyphon.
        Draw::Text(_) => [0, 0, size[0], size[1]],
    }
}

/// The timestamps a surface's pass writes, while there is room for them.
fn pass_timestamps<'a>(
    timestamps: Option<&'a profile::Timestamps>,
    timed: &mut Vec<String>,
    surface: &Surface,
) -> Option<wgpu::RenderPassTimestampWrites<'a>> {
    timestamps
        .filter(|_| timed.len() < profile::MAX_TIMED_PASSES)
        .map(|timestamps| {
            let index = timed.len() as u32 * 2;
            timed.push(match surface.texture {
                Some(_) => format!("layer {}x{}", surface.size[0], surface.size[1]),
                None => "main".to_owned(),
            });
            wgpu::RenderPassTimestampWrites {
                query_set: &timestamps.queries,
                beginning_of_pass_write_index: Some(index),
                end_of_pass_write_index: Some(index + 1),
            }
        })
}

/// Starts the pass of a surface over `view`: cleared, or, when `confine` keeps
/// part of it, loaded as it is.
fn begin_pass(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: [f32; 4],
    confine: Option<&[[u32; 4]]>,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
) -> wgpu::RenderPass<'static> {
    encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glassmere scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: match confine {
                        // Outside the scissor the canvas keeps the last frame.
                        Some(_) => wgpu::LoadOp::Load,
                        None => wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear[0]),
                            g: f64::from(clear[1]),
                            b: f64::from(clear[2]),
                            a: f64::from(clear[3]),
                        }),
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        })
        .forget_lifetime()
}

/// Two scissors of one surface, as one. Empty where they do not meet.
fn intersect(clip: [u32; 4], other: [u32; 4]) -> [u32; 4] {
    let x = clip[0].max(other[0]);
    let y = clip[1].max(other[1]);
    [
        x,
        y,
        (clip[0] + clip[2])
            .min(other[0] + other[2])
            .saturating_sub(x),
        (clip[1] + clip[3])
            .min(other[1] + other[3])
            .saturating_sub(y),
    ]
}
