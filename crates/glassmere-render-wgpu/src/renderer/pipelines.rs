//! Building a renderer: shaders, pipelines and the text atlas. Separate because
//! it is long, runs once and nothing else needs to read it.

use crate::{
    RenderStats, Renderer, TextSystem, image,
    vertex::{GradientVertex, PathVertex, ShadowVertex, Vertex},
};
use glyphon::{Cache, SwashCache, TextAtlas, Viewport};
use std::collections::HashMap;

impl Renderer {
    /// A renderer for targets of `format`, with a default `TextSystem`. Colours
    /// are drawn in linear light, which an sRGB `format` encodes; the desktop
    /// host picks the first sRGB surface format.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::with_text_system(device, queue, format, TextSystem::default())
    }

    /// Like `new`, with a caller-provided font system (see `TextSystem::with_fonts`).
    pub fn with_text_system(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        text_system: TextSystem,
    ) -> Self {
        let pipeline =
            |label, source: &str, blend, stride: usize, attributes: &[wgpu::VertexAttribute]| {
                build_pipeline(device, format, label, source, blend, stride, attributes)
            };
        let quad_attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32];
        let quad_stride = std::mem::size_of::<Vertex>();
        let clear_pipeline = clear_pipeline(device, format, quad_stride, &quad_attributes);
        let cache = Cache::new(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glassmere layers"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Image textures hold premultiplied colour, like layers.
        let image_pipeline = pipeline(
            "glassmere images",
            include_str!("../image.wgsl"),
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            std::mem::size_of::<image::ImageVertex>(),
            &image::ImageVertex::ATTRIBUTES,
        );
        Self {
            images: image::ImageCache::new(
                device,
                image_pipeline.get_bind_group_layout(0),
                sampler.clone(),
            ),
            image_pipeline,
            image_buffer: None,
            image_buffer_bytes: 0,
            image_vertices: Vec::new(),
            // Gradients and shadows leave straight alpha, as quads do.
            gradient_pipeline: pipeline(
                "glassmere gradients",
                include_str!("../gradient.wgsl"),
                wgpu::BlendState::ALPHA_BLENDING,
                std::mem::size_of::<GradientVertex>(),
                &GradientVertex::ATTRIBUTES,
            ),
            shadow_pipeline: pipeline(
                "glassmere shadows",
                include_str!("../shadow.wgsl"),
                wgpu::BlendState::ALPHA_BLENDING,
                std::mem::size_of::<ShadowVertex>(),
                &ShadowVertex::ATTRIBUTES,
            ),
            // Coverage rides in the alpha, which stays straight as quads' does.
            path_pipeline: pipeline(
                "glassmere paths",
                include_str!("../path.wgsl"),
                wgpu::BlendState::ALPHA_BLENDING,
                std::mem::size_of::<PathVertex>(),
                &PathVertex::ATTRIBUTES,
            ),
            path_buffer: None,
            path_buffer_bytes: 0,
            path_vertices: Vec::new(),
            corners: Vec::new(),
            gradient_buffer: None,
            gradient_buffer_bytes: 0,
            gradient_vertices: Vec::new(),
            shadow_buffer: None,
            shadow_buffer_bytes: 0,
            shadow_vertices: Vec::new(),
            custom: HashMap::new(),
            pipeline: pipeline(
                "glassmere quads",
                include_str!("../quad.wgsl"),
                wgpu::BlendState::ALPHA_BLENDING,
                quad_stride,
                &quad_attributes,
            ),
            // Alpha blending into a transparent layer leaves premultiplied color.
            layer_pipeline: pipeline(
                "glassmere layers",
                include_str!("../layer.wgsl"),
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                quad_stride,
                &quad_attributes,
            ),
            sampler,
            format,
            text_system,
            swash: SwashCache::new(),
            viewport: Viewport::new(device, &cache),
            atlas: TextAtlas::new(device, queue, &cache, format),
            cache,
            text_renderers: Vec::new(),
            quad_buffer: None,
            vertices: Vec::new(),
            surfaces: Vec::new(),
            pool: Vec::new(),
            canvas: None,
            canvas_holds: None,
            blit: 0,
            clear_pipeline,
            clear_quad: None,
            prepared_target: None,
            stats: RenderStats::default(),
            profiling: false,
            timestamps: None,
            timestamps_supported: device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        }
    }
}

/// One pipeline over a vertex layout, drawing into targets of `format`.
fn build_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    label: &str,
    source: &str,
    blend: wgpu::BlendState,
    stride: usize,
    attributes: &[wgpu::VertexAttribute],
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The pipeline that clears a damaged region, over the quad's vertex layout.
fn clear_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    stride: usize,
    attributes: &[wgpu::VertexAttribute],
) -> wgpu::RenderPipeline {
    // Replaces rather than blends: this is a clear, so what was there
    // has to go, whatever its alpha.
    let replace = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    };
    build_pipeline(
        device,
        format,
        "glassmere damage clear",
        include_str!("../quad.wgsl"),
        wgpu::BlendState {
            color: replace,
            alpha: replace,
        },
        stride,
        attributes,
    )
}
