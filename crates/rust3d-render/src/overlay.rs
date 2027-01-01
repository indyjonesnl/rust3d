//! Draws an [`Overlay`]: everything is an instance of one rectangle, and glyphs and small
//! images share two textures, so that hundreds of items take one draw call.

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock, Weak},
};

use rust3d_core::{Color, Filter, Texture, TextureData};
use rust3d_overlay::{
    Item, ItemKind, LiveData, LivePicture, Overlay, Paint, Picture, PictureSource, Rect, Shape,
    TextRun,
};
use wgpu::util::DeviceExt;

use crate::{
    RenderError,
    atlas::{Atlas, Slot},
    renderer::Attachments,
    texture::footprints,
};

/// Width and height of the pages of both atlases. Every driver supports this.
const PAGE: u32 = 2048;
/// 4 MB each.
const MAX_GLYPH_PAGES: usize = 8;
/// 21 MB each.
const MAX_IMAGE_PAGES: usize = 16;
/// Images with a longer side have a texture of their own.
const MAX_IMAGE: u32 = 512;
/// Versions of each image in the atlas, each half the size of the one before.
const LEVELS: u32 = 4;
/// Texels around images in the atlas, so that not even the smallest version mixes neighbours.
const MARGIN: u32 = 1 << (LEVELS - 1);
/// Text smaller than this is placed at quarters of pixels. For larger text, whole ones do.
const FINE_TEXT: f32 = 40.0;
/// Smallest instance buffer.
const MIN_INSTANCES: usize = 256;

/// What `Instance` in the shader is made of.
type Instance = [[f32; 4]; 8];

const SHAPE: f32 = 0.0;
const SHADOW: f32 = 1.0;
const GLYPH: f32 = 2.0;
const IMAGE: f32 = 3.0;
const PICTURE: f32 = 4.0;

/// Font, glyph, size and quarters of a pixel to the right.
type GlyphKey = (u64, u16, u32, u8);

/// What is needed to draw overlays, and what they showed before.
pub(crate) struct Painter {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    picture_layout: wgpu::BindGroupLayout,
    view: wgpu::Buffer,
    sampler: wgpu::Sampler,
    glyphs: Pages,
    images: Pages,
    bind_group: wgpu::BindGroup,
    /// With the left and top side of each glyph.
    glyph_atlas: Atlas<GlyphKey, (i32, i32)>,
    /// By address, as in `Renderer::geometries`.
    image_atlas: Atlas<usize, Weak<TextureData>>,
    /// Images with a texture of their own.
    pictures: HashMap<usize, (Weak<TextureData>, wgpu::BindGroup)>,
    /// Pictures that scenes are drawn into, by address.
    lives: HashMap<usize, Live>,
    /// Bound when there is nothing else to bind.
    no_picture: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    frame: Frame,
}

/// What one overlay turns into.
#[derive(Debug, Default)]
struct Frame {
    screen: Rect,
    instances: Vec<Instance>,
    batches: Vec<Batch>,
    glyphs: Vec<Upload>,
    images: Vec<Upload>,
}

/// Instances up to `end` that can be drawn together.
#[derive(Debug, PartialEq, Eq)]
struct Batch {
    end: u32,
    picture: Option<Separate>,
}

/// A picture with a texture of its own, by address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Separate {
    Image(usize),
    Live(usize),
}

/// Where a [`LivePicture`] is in graphics memory.
struct Live {
    source: Weak<LiveData>,
    size: (u32, u32),
    target: LiveTarget,
    bind_group: wgpu::BindGroup,
}

/// What a scene is drawn to, for a [`LivePicture`].
#[derive(Clone)]
pub(crate) struct LiveTarget {
    pub view: wgpu::TextureView,
    pub attachments: Attachments,
}

/// Pixels for a place in an atlas, for each level of detail.
#[derive(Debug)]
struct Upload {
    slot: Slot,
    levels: Vec<Vec<u8>>,
}

impl fmt::Debug for Painter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Painter").field("frame", &self.frame).finish_non_exhaustive()
    }
}

impl Painter {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("overlay.wgsl"));
        let texture = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rust3d overlay"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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
                texture(2, wgpu::TextureViewDimension::D2Array),
                texture(3, wgpu::TextureViewDimension::D2Array),
            ],
        });
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rust3d overlay picture"),
            entries: &[texture(0, wgpu::TextureViewDimension::D2)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rust3d overlay"),
            bind_group_layouts: &[Some(&layout), Some(&picture_layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4,
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rust3d overlay"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rust3d overlay"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rust3d overlay"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        // One texel until there is something to show.
        let glyphs = Pages::new(device, wgpu::TextureFormat::R8Unorm, 1, 1, 1);
        let images = Pages::new(device, wgpu::TextureFormat::Rgba8UnormSrgb, 1, 1, 1);
        let bind_group = bind(device, &layout, &view, &sampler, &glyphs, &images);
        let nothing = Pixels::new(1, 1, &[[0; 4]]);
        let no_picture = bind_picture(device, queue, &picture_layout, nothing);
        Self {
            pipeline,
            layout,
            picture_layout,
            view,
            sampler,
            glyphs,
            images,
            bind_group,
            glyph_atlas: Atlas::new(PAGE, MAX_GLYPH_PAGES),
            image_atlas: Atlas::new(PAGE, MAX_IMAGE_PAGES),
            pictures: HashMap::new(),
            lives: HashMap::new(),
            no_picture,
            instance_buffer: instance_buffer(device, MIN_INSTANCES),
            frame: Frame::default(),
        }
    }

    /// What to draw a picture to. The size must be usable.
    pub fn live_target(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        live: &LivePicture,
        samples: u32,
    ) -> LiveTarget {
        self.forget_lives();
        let (key, size) = (Arc::as_ptr(live.data()).addr(), live.size());
        if let Some(known) = self.lives.get(&key).filter(|known| known.size == size) {
            return known.target.clone();
        }
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("rust3d live picture"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
            .create_view(&Default::default());
        // Only used while drawing, so pictures of the same size can share them.
        let same = self.lives.values().find(|other| other.size == size);
        let attachments = match same {
            Some(other) => other.target.attachments.clone(),
            None => Attachments::new(device, format, size, samples),
        };
        let target = LiveTarget { view, attachments };
        let bind_group = bind_view(device, &self.picture_layout, &target.view);
        let source = Arc::downgrade(live.data());
        self.lives.insert(key, Live { source, size, target: target.clone(), bind_group });
        target
    }

    /// Frees the pictures that the program has dropped.
    pub fn forget_lives(&mut self) {
        self.lives.retain(|_, live| live.source.strong_count() > 0);
    }

    /// Gets everything ready to draw an overlay on an output of some size.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        overlay: &Overlay,
        (width, height): (u32, u32),
        max_size: u32,
    ) -> Result<(), RenderError> {
        self.glyph_atlas.next_frame();
        self.image_atlas.next_frame();
        self.image_atlas.retain(|source| source.strong_count() > 0);
        self.pictures.retain(|_, (source, _)| source.strong_count() > 0);
        self.forget_lives();
        self.frame.instances.clear();
        self.frame.batches.clear();
        self.frame.screen = Rect::new(0.0, 0.0, width as f32, height as f32);

        let mut added = Ok(());
        for item in overlay.items() {
            added = self.add(device, queue, item, max_size);
            if added.is_err() {
                break;
            }
        }
        // Also after an error, because the atlases already count on it.
        self.upload(device, queue);
        added?;

        let instances = &self.frame.instances;
        if self.instance_buffer.size() < size_of_val(&instances[..]) as u64 {
            self.instance_buffer = instance_buffer(device, instances.len().next_power_of_two());
        }
        queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(instances));
        let view = [width as f32, height as f32, 0.0, 0.0];
        queue.write_buffer(&self.view, 0, bytemuck::cast_slice(&view));
        Ok(())
    }

    /// Draws what was prepared.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rust3d overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
        let mut start = 0;
        for batch in &self.frame.batches {
            let picture = match batch.picture {
                None => &self.no_picture,
                Some(Separate::Image(key)) => &self.pictures[&key].1,
                Some(Separate::Live(key)) => &self.lives[&key].bind_group,
            };
            pass.set_bind_group(1, picture, &[]);
            pass.draw(0..4, start..batch.end);
            start = batch.end;
        }
    }

    fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        item: &Item,
        max_size: u32,
    ) -> Result<(), RenderError> {
        let Rect { x, y, width, height } = item.rect;
        let visible = item.clip.map_or(self.frame.screen, |c| c.intersection(self.frame.screen));
        if visible.is_empty() || ![x, y, width, height].iter().all(|v| v.is_finite()) {
            return Ok(());
        }
        match &item.kind {
            ItemKind::Shape(shape) => self.frame.add_shape(item, shape, visible),
            ItemKind::Picture(picture) => {
                let unseen = item.rect.intersection(visible).is_empty();
                if !unseen {
                    self.add_picture(device, queue, item, picture, visible, max_size)?;
                }
            }
            ItemKind::Text(..) => {
                for run in item.text_runs() {
                    self.add_text(&run, visible)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn add_text(&mut self, run: &TextRun<'_>, visible: Rect) -> Result<(), RenderError> {
        let size = run.size();
        // Letters may stick out of their box, but hardly by more than their size.
        if run.bounds().grown(size).intersection(visible).is_empty() {
            return Ok(());
        }
        if size > PAGE as f32 {
            return Err(RenderError::TextSize { size, max: PAGE });
        }
        let (font, (left, baseline)) = (run.font(), run.origin());
        let color = premultiplied(run.paint, run.opacity());
        let lightness = lightness(run.paint.color);
        for glyph in &run.line().glyphs {
            let steps = if size < FINE_TEXT { 4.0 } else { 1.0 };
            let x = ((left + glyph.x) * steps).round() / steps;
            let shift = x - x.floor();
            let key = (font.id(), glyph.id, size.to_bits(), (shift * 4.0) as u8);
            let known = self.glyph_atlas.get(&key).map(|(slot, place)| (slot, *place));
            let (slot, (from_x, above)) = match known {
                Some(known) => known,
                None => match font.rasterize(glyph.id, size, shift) {
                    None => {
                        self.glyph_atlas.insert_empty(key, (0, 0));
                        continue;
                    }
                    Some(image) => {
                        let (width, height) = (image.width, image.height);
                        if width > PAGE || height > PAGE {
                            return Err(RenderError::TextSize { size, max: PAGE });
                        }
                        let place = (image.left, image.top);
                        let slot = self
                            .glyph_atlas
                            .insert(key, place, width, height)
                            .ok_or(RenderError::OverlayFull)?;
                        self.frame.glyphs.push(Upload { slot, levels: vec![image.coverage] });
                        (Some(slot), place)
                    }
                },
            };
            let Some(slot) = slot else { continue };
            let place = Rect::new(
                x.floor() + from_x as f32,
                baseline - glyph.y.round() - above as f32,
                slot.width as f32,
                slot.height as f32,
            );
            let source = [slot.x, slot.y, slot.width, slot.height].map(|v| v as f32);
            self.frame.push(place, visible, None, |area| {
                [
                    area,
                    corners(place),
                    [0.0; 4],
                    color,
                    [0.0; 4],
                    source,
                    corners(visible),
                    [GLYPH, slot.page as f32, lightness, 0.0],
                ]
            });
        }
        Ok(())
    }

    fn add_picture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        item: &Item,
        picture: &Picture,
        visible: Rect,
        max_size: u32,
    ) -> Result<(), RenderError> {
        let texture = match &picture.source {
            PictureSource::Texture(texture) => texture,
            PictureSource::Live(live) => {
                self.add_live(item, picture, live, visible);
                return Ok(());
            }
            _ => return Ok(()),
        };
        let data = texture.data();
        let (width, height) = (data.width(), data.height());
        let key = Arc::as_ptr(data).addr();
        let (kind, page, x, y, levels, separate) = if width.max(height) <= MAX_IMAGE {
            let slot = match self.image_atlas.get(&key) {
                Some((slot, _)) => slot,
                None => {
                    let pixels = Pixels::with_margin(texture);
                    let slot = self
                        .image_atlas
                        .insert(key, Arc::downgrade(data), pixels.width, pixels.height)
                        .ok_or(RenderError::OverlayFull)?;
                    self.frame.images.push(Upload { slot, levels: pixels.levels(LEVELS) });
                    Some(slot)
                }
            };
            let Some(slot) = slot else { return Ok(()) };
            (IMAGE, slot.page, slot.x + MARGIN, slot.y + MARGIN, LEVELS, None)
        } else {
            if width.max(height) > max_size {
                return Err(RenderError::OverlayImageSize { width, height, max: max_size });
            }
            self.pictures.entry(key).or_insert_with(|| {
                let pixels = Pixels::new(width, height, data.pixels());
                let bind_group = bind_picture(device, queue, &self.picture_layout, pixels);
                (Arc::downgrade(data), bind_group)
            });
            (PICTURE, 0, 0, 0, width.max(height).ilog2() + 1, Some(Separate::Image(key)))
        };
        let rect = item.rect;
        let source = [x, y, width, height].map(|v| v as f32);
        // How often the image is halved to get near the size on the screen.
        let detail = 0.5 * (source[2] / rect.width * (source[3] / rect.height)).log2();
        let detail = if detail <= 0.0 && texture.filter == Filter::Nearest {
            -1.0
        } else {
            detail.clamp(0.0, (levels - 1) as f32)
        };
        let color = premultiplied(picture.tint, picture.tint.opacity * item.opacity);
        self.frame.push(rect, visible, separate, |area| {
            [
                area,
                corners(rect),
                usable_radii(picture.radii, rect),
                color,
                [0.0; 4],
                source,
                corners(visible),
                [kind, page as f32, detail, 0.0],
            ]
        });
        Ok(())
    }

    /// Adds what was last drawn of a scene, if it ever was.
    fn add_live(&mut self, item: &Item, picture: &Picture, live: &LivePicture, visible: Rect) {
        let key = Arc::as_ptr(live.data()).addr();
        let Some(known) = self.lives.get(&key) else { return };
        let source = [0.0, 0.0, known.size.0 as f32, known.size.1 as f32];
        let color = premultiplied(picture.tint, picture.tint.opacity * item.opacity);
        self.frame.push(item.rect, visible, Some(Separate::Live(key)), |area| {
            [
                area,
                corners(item.rect),
                usable_radii(picture.radii, item.rect),
                color,
                [0.0; 4],
                source,
                corners(visible),
                [PICTURE, 0.0, 0.0, 0.0],
            ]
        });
    }

    /// Copies new glyphs and images to graphics memory.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let glyphs = self.glyphs.enlarge(device, queue, self.glyph_atlas.pages(), 1);
        let images = self.images.enlarge(device, queue, self.image_atlas.pages(), LEVELS);
        if glyphs || images {
            let (view, sampler) = (&self.view, &self.sampler);
            self.bind_group = bind(device, &self.layout, view, sampler, &self.glyphs, &self.images);
        }
        for upload in self.frame.glyphs.drain(..) {
            self.glyphs.write(queue, &upload);
        }
        for upload in self.frame.images.drain(..) {
            self.images.write(queue, &upload);
        }
    }

    #[cfg(test)]
    pub fn draw_calls(&self) -> usize {
        self.frame.batches.len()
    }

    #[cfg(test)]
    pub fn instances(&self) -> usize {
        self.frame.instances.len()
    }

    /// The sizes of all pictures of scenes.
    #[cfg(test)]
    pub fn live_sizes(&self) -> Vec<(u32, u32)> {
        self.lives.values().map(|live| live.size).collect()
    }

    /// Glyphs, images in the atlas, and images outside it.
    #[cfg(test)]
    pub fn stored(&self) -> [usize; 3] {
        [self.glyph_atlas.len(), self.image_atlas.len(), self.pictures.len()]
    }
}

impl Frame {
    fn add_shape(&mut self, item: &Item, shape: &Shape, visible: Rect) {
        let rect = item.rect;
        let radii = usable_radii(shape.radii, rect);
        let fill = premultiplied(shape.fill, shape.fill.opacity * item.opacity);
        let (width, border) = match shape.border {
            Some(border) if border.width > 0.0 => {
                let paint = border.paint;
                (border.width, premultiplied(paint, paint.opacity * item.opacity))
            }
            _ => (0.0, fill),
        };
        if let Some(shadow) = shape.shadow {
            let [right, down] = shadow.offset;
            let place = Rect { x: rect.x + right, y: rect.y + down, ..rect }.grown(shadow.spread);
            let grown = radii.map(|r| if r > 0.0 { r + shadow.spread } else { 0.0 });
            let color = premultiplied(shadow.paint, shadow.paint.opacity * item.opacity);
            let deviation = shadow.blur.max(0.0) / 2.0;
            // Not hidden under opaque shapes, because that would leave a gap along the edge.
            let hide = if fill[3] < 1.0 || border[3] < 1.0 { 1.0 } else { 0.0 };
            if !place.is_empty() && place.x.is_finite() && place.y.is_finite() {
                self.push(place.grown(3.0 * deviation), visible, None, |area| {
                    [
                        area,
                        corners(place),
                        usable_radii(grown, place),
                        color,
                        [deviation, shadow.spread, hide, 0.0],
                        corners(rect),
                        corners(visible),
                        [SHADOW, 0.0, 0.0, 0.0],
                    ]
                });
            }
        }
        self.push(rect, visible, None, |area| {
            [
                area,
                corners(rect),
                radii,
                fill,
                border,
                [0.0; 4],
                corners(visible),
                [SHAPE, 0.0, width, 0.0],
            ]
        });
    }

    /// Adds an instance, given the pixels to draw to, if there are any.
    fn push(
        &mut self,
        rect: Rect,
        visible: Rect,
        picture: Option<Separate>,
        instance: impl FnOnce([f32; 4]) -> Instance,
    ) {
        let seen = rect.intersection(visible);
        if seen.is_empty() {
            return;
        }
        let [left, top, right, bottom] = corners(seen);
        self.instances.push(instance([left.floor(), top.floor(), right.ceil(), bottom.ceil()]));
        let end = self.instances.len() as u32;
        match self.batches.last_mut() {
            // Whatever is not a separate picture does not mind which one is bound.
            Some(last) if picture.is_none() || last.picture.is_none_or(|p| Some(p) == picture) => {
                last.end = end;
                last.picture = last.picture.or(picture);
            }
            _ => self.batches.push(Batch { end, picture }),
        }
    }
}

fn corners(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.right(), rect.bottom()]
}

fn usable_radii(radii: [f32; 4], rect: Rect) -> [f32; 4] {
    let most = (rect.width.min(rect.height) / 2.0).max(0.0);
    radii.map(|radius| radius.max(0.0).min(most))
}

fn premultiplied(paint: Paint, opacity: f32) -> [f32; 4] {
    let a = opacity.clamp(0.0, 1.0);
    [paint.color.r * a, paint.color.g * a, paint.color.b * a, a]
}

/// How light a colour looks, from 0 to 1.
fn lightness(color: Color) -> f32 {
    let light = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
    f32::from(Color::linear(light, light, light).to_srgb8()[0]) / 255.0
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rust3d overlay"),
        size: (count.max(MIN_INSTANCES) * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    glyphs: &Pages,
    images: &Pages,
) -> wgpu::BindGroup {
    let resources = [
        view.as_entire_binding(),
        wgpu::BindingResource::Sampler(sampler),
        wgpu::BindingResource::TextureView(&glyphs.view),
        wgpu::BindingResource::TextureView(&images.view),
    ];
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rust3d overlay"),
        layout,
        entries: &entries,
    })
}

/// Uploads an image on its own.
fn bind_picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    pixels: Pixels,
) -> wgpu::BindGroup {
    let (width, height) = (pixels.width, pixels.height);
    let count = width.max(height).ilog2() + 1;
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("rust3d overlay picture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        },
        wgpu::wgt::TextureDataOrder::LayerMajor,
        &pixels.levels(count).concat(),
    );
    bind_view(device, layout, &texture.create_view(&Default::default()))
}

fn bind_view(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rust3d overlay picture"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

/// The pages of an atlas in graphics memory.
struct Pages {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// How many are in use: none at first.
    count: u32,
}

impl Pages {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: u32,
        count: u32,
        levels: u32,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rust3d overlay atlas"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: count },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            // WebGL has to know this from the start, also for a single page.
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Self { texture, view, count: if size == PAGE { count } else { 0 } }
    }

    /// Makes room for this many pages. Tells whether there is a new texture to bind.
    fn enlarge(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        count: u32,
        levels: u32,
    ) -> bool {
        if count <= self.count {
            return false;
        }
        let larger = Self::new(device, self.texture.format(), PAGE, count, levels);
        if self.count > 0 {
            let mut encoder = device.create_command_encoder(&Default::default());
            for mip_level in 0..levels {
                let side = PAGE >> mip_level;
                let at = |texture| wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                };
                encoder.copy_texture_to_texture(
                    at(&self.texture),
                    at(&larger.texture),
                    wgpu::Extent3d { width: side, height: side, depth_or_array_layers: self.count },
                );
            }
            // Now, or it would overwrite what is written from here on.
            queue.submit([encoder.finish()]);
        }
        *self = larger;
        true
    }

    fn write(&self, queue: &wgpu::Queue, upload: &Upload) {
        let Slot { page, x, y, width, height } = upload.slot;
        let bytes = self.texture.format().block_copy_size(None).unwrap_or(4);
        for (level, data) in (0..).zip(&upload.levels) {
            let (width, height) = (width >> level, height >> level);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: level,
                    origin: wgpu::Origin3d { x: x >> level, y: y >> level, z: page },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * bytes),
                    rows_per_image: None,
                },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
    }
}

/// Linear colours multiplied by their opacity, so that they can be averaged.
struct Pixels {
    width: u32,
    height: u32,
    values: Vec<[f32; 4]>,
}

/// Linear light of each sRGB code.
static DECODED: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|code| Color::hex(code as u32).b));

/// The sRGB code of each 65535th of white.
static ENCODED: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let code = |i: u16| Color::linear(0.0, 0.0, f32::from(i) / 65535.0).to_srgb8()[2];
    (0..=u16::MAX).map(code).collect()
});

impl Pixels {
    fn new(width: u32, height: u32, pixels: &[[u8; 4]]) -> Self {
        let decoded = &*DECODED;
        let values = pixels.iter().map(|&[r, g, b, a]| {
            let a = f32::from(a) / 255.0;
            let [r, g, b] = [r, g, b].map(|c| decoded[usize::from(c)] * a);
            [r, g, b, a]
        });
        Self { width, height, values: values.collect() }
    }

    /// The image with its edge repeated around it, in a size that can be halved.
    fn with_margin(texture: &Texture) -> Self {
        let data = texture.data();
        let (width, height) = (data.width(), data.height());
        let padded = |side: u32| (side + 2 * MARGIN).next_multiple_of(MARGIN);
        let inside = |i: u32, side: u32| i.saturating_sub(MARGIN).min(side - 1);
        let mut pixels = Vec::with_capacity((padded(width) * padded(height)) as usize);
        for y in 0..padded(height) {
            let row = (inside(y, height) * width) as usize;
            let row = &data.pixels()[row..row + width as usize];
            pixels.extend((0..padded(width)).map(|x| row[inside(x, width) as usize]));
        }
        Self::new(padded(width), padded(height), &pixels)
    }

    /// The image in several sizes, each half as large as the one before.
    fn levels(mut self, count: u32) -> Vec<Vec<u8>> {
        let mut levels = vec![self.encoded()];
        for _ in 1..count {
            self = self.halved();
            levels.push(self.encoded());
        }
        levels
    }

    fn encoded(&self) -> Vec<u8> {
        let codes = &*ENCODED;
        let encode = |c: f32| codes[(c * 65535.0 + 0.5) as usize];
        let pixels = self
            .values
            .iter()
            .flat_map(|&[r, g, b, a]| [encode(r), encode(g), encode(b), (a * 255.0 + 0.5) as u8]);
        pixels.collect()
    }

    fn halved(&self) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let (columns, rows) = (footprints(self.width, width), footprints(self.height, height));
        let mut values = Vec::with_capacity((width * height) as usize);
        for row in &rows {
            for column in &columns {
                let mut sum = [0.0f32; 4];
                for &(y, weight_y) in row {
                    for &(x, weight_x) in column {
                        let value = self.values[y * self.width as usize + x];
                        for (sum, value) in sum.iter_mut().zip(value) {
                            *sum += value * weight_x * weight_y;
                        }
                    }
                }
                values.push(sum.map(|value| value.min(1.0)));
            }
        }
        Self { width, height, values }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_and_renderer_agree() {
        let shader = include_str!("overlay.wgsl");
        for (name, value) in [
            ("SHAPE", SHAPE),
            ("SHADOW", SHADOW),
            ("GLYPH", GLYPH),
            ("IMAGE", IMAGE),
            ("PICTURE", PICTURE),
        ] {
            assert!(shader.contains(&format!("const {name}: u32 = {value:.0}u;")), "{name}");
        }
    }

    #[test]
    fn invisible_pixels_do_not_darken_their_neighbours() {
        // White next to transparent black: half as opaque, but just as white. The light of
        // that is half of white, which is 188.
        let pixels = Pixels::new(2, 1, &[[255; 4], [0; 4]]);
        assert_eq!(
            pixels.levels(2),
            [vec![255, 255, 255, 255, 0, 0, 0, 0], vec![188, 188, 188, 128]]
        );
    }

    #[test]
    fn margins_repeat_the_edge() {
        let texture = Texture::new(2, 1, vec![[255, 0, 0, 255], [0, 255, 0, 255]]).unwrap();
        let pixels = Pixels::with_margin(&texture);
        // 2 + 16 and 1 + 16, and then the next multiple of 8.
        assert_eq!((pixels.width, pixels.height), (24, 24));
        let red = [1.0, 0.0, 0.0, 1.0];
        let row = |y: usize| &pixels.values[y * 24..(y + 1) * 24];
        for y in [0, 8, 23] {
            assert!(row(y)[..9].iter().all(|value| *value == red));
            assert!(row(y)[9..].iter().all(|value| *value == [0.0, 1.0, 0.0, 1.0]));
        }
    }

    #[test]
    fn only_separate_pictures_need_another_draw_call() {
        let mut frame = Frame { screen: Rect::new(0.0, 0.0, 9.0, 9.0), ..Default::default() };
        let rect = Rect::new(0.0, 0.0, 1.0, 1.0);
        let (a, b) = (Separate::Image(1), Separate::Live(1));
        for picture in [None, Some(a), None, Some(a), Some(b), None, Some(a)] {
            frame.push(rect, frame.screen, picture, |_| Default::default());
        }
        let batch = |end, picture| Batch { end, picture: Some(picture) };
        assert_eq!(frame.batches, [batch(4, a), batch(6, b), batch(7, a)]);
        frame.push(Rect::new(20.0, 0.0, 1.0, 1.0), frame.screen, Some(b), |_| Default::default());
        assert_eq!(frame.instances.len(), 7);
    }
}
