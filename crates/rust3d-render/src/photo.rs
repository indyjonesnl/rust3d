use rust3d_core::{
    Camera, Lens, Transform,
    math::{Mat4, Vec3},
};

use crate::film::{LIGHT_FORMAT, target};

/// Holds the sum of thousands of pictures.
pub(crate) const SUM_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// How one picture of many differs from the others.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Exposure {
    /// Which one this is.
    pub index: u32,
    /// How many there are.
    pub count: u32,
}

impl Exposure {
    /// The camera for this picture: at its own point of the lens, and aimed at its own point
    /// of each pixel. Together they spread evenly over both.
    pub fn camera(self, camera: &dyn Camera, lens: Option<&Lens>, size: (u32, u32)) -> Shifted {
        let (mut transform, mut projection) = (*camera.transform(), camera.projection_matrix());
        if self.count > 1 {
            // Within a pixel (Roberts' sequence), in clip space.
            let [x, y] = [0.754_877_7, 0.569_840_3].map(|step| self.part(step) - 0.5);
            let mut shift = [x * 2.0 / size.0 as f32, y * 2.0 / size.1 as f32];
            if let Some(lens) = lens {
                // A spiral with a golden angle between points.
                let radius = ((self.index as f32 + 0.5) / self.count as f32).sqrt();
                let (sin, cos) = (self.index as f32 * 2.399_963).sin_cos();
                let (x, y) =
                    (cos * radius * lens.aperture / 2.0, sin * radius * lens.aperture / 2.0);
                transform.position += transform.rotation * Vec3::new(x, y, 0.0);
                // Keeps what is in focus where it is.
                shift[0] += x * projection.x_axis.x / lens.focus;
                shift[1] += y * projection.y_axis.y / lens.focus;
            }
            projection = Mat4::from_translation(Vec3::new(shift[0], shift[1], 0.0)) * projection;
        }
        Shifted { transform, projection }
    }

    /// How far to turn the directions in which each pixel looks around, in turns. Averages out
    /// their grain.
    pub fn turn(self) -> f32 {
        self.part(0.414_213_57)
    }

    /// From 0 to 1, evenly over all pictures.
    fn part(self, step: f64) -> f32 {
        (f64::from(self.index) * step).fract() as f32
    }
}

/// A camera at one point of a lens.
pub(crate) struct Shifted {
    transform: Transform,
    projection: Mat4,
}

impl Camera for Shifted {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }

    fn projection_matrix(&self) -> Mat4 {
        self.projection
    }

    fn set_aspect(&mut self, _aspect: f32) {}
}

/// Averages pictures. Made for one size.
#[derive(Debug)]
pub(crate) struct Photo {
    /// Sums of colour and light, twice: one is read while the other is drawn.
    sums: [[wgpu::TextureView; 2]; 2],
    add: wgpu::RenderPipeline,
    average: wgpu::RenderPipeline,
    /// To draw from each of `sums`.
    add_inputs: [wgpu::BindGroup; 2],
    average_inputs: [wgpu::BindGroup; 2],
    /// Where the pictures are, and where their average goes.
    picture: [wgpu::TextureView; 2],
}

impl Photo {
    /// Takes pictures from `color`, and their light from `light`.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        picture: [wgpu::TextureView; 2],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("photo.wgsl"));
        let sums = [(); 2].map(|()| [(); 2].map(|()| target(device, SUM_FORMAT, size, 1)));
        let pipeline = |entry_point, inputs: [Vec<&wgpu::TextureView>; 2], formats: [_; 2]| {
            let entries: Vec<_> = (0..)
                .zip(&inputs[0])
                .map(|(binding, _)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                })
                .collect();
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rust3d photo"),
                entries: &entries,
            });
            let inputs = inputs.map(|views| {
                let entries: Vec<_> = (0..)
                    .zip(views)
                    .map(|(binding, view)| wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(view),
                    })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("rust3d photo"),
                    layout: &layout,
                    entries: &entries,
                })
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d photo"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let targets = formats.map(|format: wgpu::TextureFormat| Some(format.into()));
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d photo"),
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
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
            (pipeline, inputs)
        };
        let [color, light] = &picture;
        let with_picture = [0, 1].map(|i: usize| vec![&sums[i][0], &sums[i][1], color, light]);
        let alone = [0, 1].map(|i: usize| vec![&sums[i][0], &sums[i][1]]);
        let (add, add_inputs) = pipeline("fragment_add", with_picture, [SUM_FORMAT; 2]);
        let (average, average_inputs) = pipeline("fragment_average", alone, [format, LIGHT_FORMAT]);
        Self { sums, add, average, add_inputs, average_inputs, picture }
    }

    /// Adds the picture that was just drawn, and after the last one replaces it by the average.
    pub fn expose(&self, encoder: &mut wgpu::CommandEncoder, exposure: Exposure) {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut draw = |views: &[wgpu::TextureView; 2], pipeline_and_inputs: Option<(_, _)>| {
            let attachments = views.each_ref().map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Store },
                })
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rust3d photo"),
                color_attachments: &attachments,
                ..Default::default()
            });
            if let Some((pipeline, inputs)) = pipeline_and_inputs {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, inputs, &[]);
                pass.draw(0..3, 0..1);
            }
        };
        let from = exposure.index as usize % 2;
        let to = 1 - from;
        if exposure.index == 0 {
            draw(&self.sums[from], None);
        }
        draw(&self.sums[to], Some((&self.add, &self.add_inputs[from])));
        if exposure.index + 1 == exposure.count {
            draw(&self.picture, Some((&self.average, &self.average_inputs[to])));
        }
    }
}
