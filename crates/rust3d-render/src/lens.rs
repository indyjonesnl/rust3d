use rust3d_core::{Lens, math::Mat4};

use crate::film::{LIGHT_FORMAT, target};

/// `Settings` in the shader, in floats.
const SETTINGS_FLOATS: usize = 8;
/// The most that anything blurs, as part of the picture's height. More would need more
/// samples, and hide most of the picture.
const WIDEST: f32 = 0.05;

/// Whether anything can be out of focus. Cameras without perspective have no lens.
pub(crate) fn is_used(lens: &Lens, projection: &Mat4) -> bool {
    lens.aperture > 0.0
        && lens.aperture.is_finite()
        && lens.focus > 0.0
        && lens.focus.is_finite()
        && projection.w_axis.w == 0.0
}

/// Blurs what is out of focus in a finished picture. Made for one size.
#[derive(Debug)]
pub(crate) struct Blur {
    /// The result.
    pub output: wgpu::TextureView,
    size: (u32, u32),
    settings: wgpu::Buffer,
    /// One after another: how to draw, from what, and to what. The last is `output`.
    passes: [(wgpu::RenderPipeline, wgpu::BindGroup, wgpu::TextureView); 5],
}

impl Blur {
    /// Reads the picture from `color`, its light from `light`, and how far away things are from
    /// `depth`.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        samples: u32,
        [color, light, depth]: [&wgpu::TextureView; 3],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("lens.wgsl"));
        let side = tile_side(size.1);
        let gathered = target(device, LIGHT_FORMAT, size, 1);
        let (columns, lines) = (size.0.div_ceil(side), size.1.div_ceil(side));
        let rows = target(device, LIGHT_FORMAT, (columns, size.1), 1);
        let tiles = target(device, LIGHT_FORMAT, (columns, lines), 1);
        let (rough, output) = (target(device, format, size, 1), target(device, format, size, 1));
        let settings = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rust3d lens"),
            size: (SETTINGS_FLOATS * size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = crate::nearest_sampler(device);
        let texture = || wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let all = [
            (
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(settings.size()),
                },
                settings.as_entire_binding(),
            ),
            (texture(), wgpu::BindingResource::TextureView(depth)),
            (texture(), wgpu::BindingResource::TextureView(color)),
            (texture(), wgpu::BindingResource::TextureView(light)),
            (texture(), wgpu::BindingResource::TextureView(&gathered)),
            (texture(), wgpu::BindingResource::TextureView(&tiles)),
            (texture(), wgpu::BindingResource::TextureView(&rough)),
            (texture(), wgpu::BindingResource::TextureView(&rows)),
            (
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                wgpu::BindingResource::Sampler(&sampler),
            ),
        ];
        let pass = |entry_point, bindings: &[u32], format, view: &wgpu::TextureView| {
            let (layout, resources): (Vec<_>, Vec<_>) = bindings
                .iter()
                .map(|&binding| {
                    let (ty, resource) = all[binding as usize].clone();
                    let visibility = wgpu::ShaderStages::FRAGMENT;
                    (
                        wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None },
                        wgpu::BindGroupEntry { binding, resource },
                    )
                })
                .unzip();
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rust3d lens"),
                entries: &layout,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rust3d lens"),
                layout: &layout,
                entries: &resources,
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d lens"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let constants = [("SAMPLES", f64::from(samples))];
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d lens"),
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
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::TextureFormat::into(format))],
                }),
                multiview_mask: None,
                cache: None,
            });
            (pipeline, bind_group, view.clone())
        };
        let passes = [
            pass("fragment_gather", &[0, 1, 2, 3, 8], LIGHT_FORMAT, &gathered),
            pass("fragment_rows", &[0, 4], LIGHT_FORMAT, &rows),
            pass("fragment_tiles", &[0, 7], LIGHT_FORMAT, &tiles),
            pass("fragment_blur", &[0, 2, 4, 5], format, &rough),
            pass("fragment_smooth", &[6], format, &output),
        ];
        Self { output, size, settings, passes }
    }

    /// Fills `output`, once the picture is there.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        projection: Mat4,
        lens: &Lens,
    ) {
        let inverse = projection.inverse();
        let (z, w) = (inverse.z_axis, inverse.w_axis);
        let height = self.size.1 as f32;
        let scale = lens.aperture / 2.0 * projection.y_axis.y.abs() * height / 2.0;
        let settings: [f32; SETTINGS_FLOATS] = [
            z.z,
            w.z,
            z.w,
            w.w,
            scale,
            1.0 / lens.focus,
            WIDEST * height,
            tile_side(self.size.1) as f32,
        ];
        queue.write_buffer(&self.settings, 0, bytemuck::cast_slice(&settings));
        for (pipeline, inputs, view) in &self.passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rust3d lens"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, inputs, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// As wide as anything blurs, so that only neighbours matter.
fn tile_side(height: u32) -> u32 {
    (WIDEST * height as f32).ceil().max(1.0) as u32
}
