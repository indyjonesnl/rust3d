use rust3d_core::Look;
use wgpu::util::DeviceExt;

use crate::{lens::Blur, photo::Photo};

/// Holds light beyond white.
pub(crate) const LIGHT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Whether a picture needs [`Film`].
pub(crate) fn is_used(look: &Look) -> bool {
    look.bloom > 0.0 || look.vignette > 0.0 || look.grain > 0.0
}

/// Adds bloom, vignette and grain to a finished picture, and blurs what is out of focus. Made for one size.
#[derive(Debug)]
pub(crate) struct Film {
    /// To draw the scene to.
    pub color: wgpu::TextureView,
    /// To draw its light to, if anything needs that.
    pub light: Option<Light>,
    settings: wgpu::Buffer,
    shrink: wgpu::RenderPipeline,
    grow: wgpu::RenderPipeline,
    film: wgpu::RenderPipeline,
    /// From `color`.
    film_inputs: wgpu::BindGroup,
    /// Blurs what is out of focus, and then the inputs of `film` from that. Exists once a scene
    /// needs it.
    pub blur: Option<(Blur, wgpu::BindGroup)>,
    /// Exists once it is needed.
    pub photo: Option<Photo>,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

/// The light of the scene, and blurred versions of it.
#[derive(Debug)]
pub(crate) struct Light {
    /// What to draw to, and what to resolve that to if it has several samples.
    pub target: wgpu::TextureView,
    pub resolve_target: Option<wgpu::TextureView>,
    /// One of those two: the light at full size.
    pub view: wgpu::TextureView,
    /// The light at full size, as an input.
    whole: wgpu::BindGroup,
    /// Each half as large as the one before, as target and input.
    levels: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Film {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        samples: u32,
        with_light: bool,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("film.wgsl"));
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rust3d film"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(2),
                texture(3),
            ],
        });
        let settings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rust3d film"),
            contents: &[0; 16],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rust3d film"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let inputs = |source: &wgpu::TextureView, glow: &wgpu::TextureView| {
            inputs(device, &layout, &settings, &sampler, [source, glow])
        };

        let color = target(device, format, (width, height), 1);
        let light = with_light.then(|| {
            let whole = target(device, LIGHT_FORMAT, (width, height), 1);
            let input = inputs(&whole, &whole);
            let levels = (1..=levels(width.min(height)))
                .map(|level| {
                    let size = ((width >> level).max(1), (height >> level).max(1));
                    let view = target(device, LIGHT_FORMAT, size, 1);
                    let input = inputs(&view, &view);
                    (view, input)
                })
                .collect();
            let several =
                (samples > 1).then(|| target(device, LIGHT_FORMAT, (width, height), samples));
            let view = whole.clone();
            let (target, resolve_target) = match several {
                Some(several) => (several, Some(whole)),
                None => (whole, None),
            };
            Light { target, resolve_target, view, whole: input, levels }
        });
        let film_inputs = inputs(&color, light.as_ref().map_or(&color, |light| &light.levels[0].0));

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rust3d film"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry_point, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d film"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let one = wgpu::BlendFactor::One;
        let add = wgpu::BlendComponent {
            src_factor: one,
            dst_factor: one,
            operation: wgpu::BlendOperation::Add,
        };
        Self {
            shrink: pipeline("fragment_shrink", LIGHT_FORMAT, None),
            grow: pipeline(
                "fragment_grow",
                LIGHT_FORMAT,
                Some(wgpu::BlendState { color: add, alpha: add }),
            ),
            film: pipeline("fragment_film", format, None),
            color,
            light,
            settings,
            film_inputs,
            blur: None,
            photo: None,
            layout,
            sampler,
        }
    }

    /// The picture and its light, if that is there.
    pub fn picture(&self) -> Option<[wgpu::TextureView; 2]> {
        self.light.as_ref().map(|light| [self.color.clone(), light.view.clone()])
    }

    /// Makes `blur`, for depths that are drawn to `depth`.
    pub fn prepare_blur(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        samples: u32,
        depth: &wgpu::TextureView,
    ) {
        let (None, Some([color, light])) = (&self.blur, self.picture()) else { return };
        let blur = Blur::new(device, format, size, samples, [&color, &light, depth]);
        let glow = self.light.as_ref().map_or(&color, |light| &light.levels[0].0);
        let inputs =
            inputs(device, &self.layout, &self.settings, &self.sampler, [&blur.output, glow]);
        self.blur = Some((blur, inputs));
    }

    /// Finishes the picture that was drawn to `color` and `light`, or the one in `blur`.
    pub fn develop(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        look: &Look,
        blurred: bool,
        output: &wgpu::TextureView,
    ) {
        let levels = self.light.as_ref().map_or(&[][..], |light| &light.levels);
        // The levels are added up, so this makes it their average.
        let bloom = look.bloom.max(0.0) / levels.len().max(1) as f32;
        let settings = [bloom, look.vignette.clamp(0.0, 1.0), look.grain.max(0.0), 0.0];
        queue.write_buffer(&self.settings, 0, bytemuck::cast_slice(&settings));

        let mut draw = |pipeline, inputs, view, load| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rust3d film"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, inputs, &[]);
            pass.draw(0..3, 0..1);
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        if let Some(light) = self.light.as_ref().filter(|_| bloom > 0.0) {
            let mut source = &light.whole;
            for (view, inputs) in levels {
                draw(&self.shrink, source, view, clear);
                source = inputs;
            }
            for pair in levels.windows(2).rev() {
                draw(&self.grow, &pair[1].1, &pair[0].0, wgpu::LoadOp::Load);
            }
        }
        let blurred = self.blur.as_ref().filter(|_| blurred).map(|(_, inputs)| inputs);
        draw(&self.film, blurred.unwrap_or(&self.film_inputs), output, clear);
    }
}

/// How often to halve a picture until its shorter side is 8 to 15 pixels, so that light
/// spreads over the same part of small and large ones.
fn levels(side: u32) -> u32 {
    side.max(1).ilog2().saturating_sub(3).max(1)
}

fn inputs(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    settings: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    [source, glow]: [&wgpu::TextureView; 2],
) -> wgpu::BindGroup {
    let resources = [
        settings.as_entire_binding(),
        wgpu::BindingResource::Sampler(sampler),
        wgpu::BindingResource::TextureView(source),
        wgpu::BindingResource::TextureView(glow),
    ];
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rust3d film"),
        layout,
        entries: &entries,
    })
}

pub(crate) fn target(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
    samples: u32,
) -> wgpu::TextureView {
    let input = if samples > 1 {
        wgpu::TextureUsages::empty()
    } else {
        wgpu::TextureUsages::TEXTURE_BINDING
    };
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("rust3d film"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | input,
            texture_binding_view_dimension: None,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
