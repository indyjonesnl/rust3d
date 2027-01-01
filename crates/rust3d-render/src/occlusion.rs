use rust3d_core::math::Mat4;

/// Holds a fraction of the light.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// `Settings` in the shader, in floats.
const SETTINGS_FLOATS: usize = 16 + 4;

/// Works out how much light from all around reaches each pixel. Made for one size.
#[derive(Debug)]
pub(crate) struct Occlusion {
    /// The result.
    pub open: wgpu::TextureView,
    rough: wgpu::TextureView,
    settings: wgpu::Buffer,
    /// What draws to `rough` and then to `open`, and from what.
    passes: [(wgpu::RenderPipeline, wgpu::BindGroup); 2],
}

impl Occlusion {
    pub fn new(
        device: &wgpu::Device,
        (width, height): (u32, u32),
        samples: u32,
        depth: &wgpu::TextureView,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("occlusion.wgsl"));
        let target = |format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("rust3d occlusion"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    texture_binding_view_dimension: None,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (rough, open) = (target(FORMAT), target(FORMAT));
        let settings = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rust3d occlusion"),
            size: (SETTINGS_FLOATS * size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = crate::nearest_sampler(device);
        let pass = |entry_point, inputs: &[&wgpu::TextureView]| {
            let mut entries = vec![wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(settings.size()),
                },
                count: None,
            }];
            let mut resources =
                vec![wgpu::BindGroupEntry { binding: 0, resource: settings.as_entire_binding() }];
            for (binding, view) in (1..).zip(inputs) {
                entries.push(wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                });
                let resource = wgpu::BindingResource::TextureView(view);
                resources.push(wgpu::BindGroupEntry { binding, resource });
            }
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            });
            let resource = wgpu::BindingResource::Sampler(&sampler);
            resources.push(wgpu::BindGroupEntry { binding: 3, resource });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rust3d occlusion"),
                entries: &entries,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rust3d occlusion"),
                layout: &layout,
                entries: &resources,
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d occlusion"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d occlusion"),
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
                        constants: &[("SAMPLES", f64::from(samples))],
                        ..Default::default()
                    },
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            (pipeline, bind_group)
        };
        let passes = [pass("fragment_rough", &[depth]), pass("fragment_smooth", &[depth, &rough])];
        Self { open, rough, settings, passes }
    }

    /// Fills `open`, once the scene's depth is there. `turn` changes where to look.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        projection: Mat4,
        radius: f32,
        turn: f32,
    ) {
        let perspective = if projection.w_axis.w == 0.0 { 1.0 } else { 0.0 };
        let mut settings = [0.0; SETTINGS_FLOATS];
        settings[..16].copy_from_slice(&projection.inverse().to_cols_array());
        settings[16..].copy_from_slice(&[radius, projection.y_axis.y / 2.0, perspective, turn]);
        queue.write_buffer(&self.settings, 0, bytemuck::cast_slice(&settings));
        for ((pipeline, inputs), view) in self.passes.iter().zip([&self.rough, &self.open]) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rust3d occlusion"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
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
