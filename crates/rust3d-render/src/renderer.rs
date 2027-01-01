use std::{
    collections::{HashMap, HashSet},
    f32::consts::FRAC_PI_2,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicU32, Ordering},
    },
};

use rust3d_core::{
    Aabb, AlphaMode, Camera, ClipPlane, Color, Environment, Fog, Geometry, Influences, Lens, Light,
    Look, MapSlot, Material, Mesh, ObjectId, ObjectKind, Scene, ShadowArea, ToneMapping,
    math::{Mat4, Vec3, Vec4},
};
use wgpu::util::DeviceExt;

use crate::{
    Quality, RenderError, View, Viewport,
    adapter::{self, AdapterInfo, AdapterPreference},
    environment::{self, SoftLight},
    film::{self, Film},
    lens,
    occlusion::Occlusion,
    photo::{self, Exposure, Photo},
    texture::{MaterialKey, Textures, material_key},
};

#[cfg(feature = "overlay")]
mod live;
#[cfg(feature = "overlay")]
mod overlay;
mod readback;
mod window;

pub use readback::ImageFuture;
pub use window::AndroidWindow;
#[cfg(target_family = "wasm")]
pub use window::Canvas;

/// Most directional lights, point lights and spotlights a scene can have together. Must match
/// the shader.
pub const MAX_LIGHTS: usize = 16;

/// Most point lights and spotlights that can cast shadows. Must match the shader.
pub const MAX_LAMP_SHADOWS: usize = 4;

/// Most views in one frame.
pub const MAX_VIEWS: usize = 32;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// `Frame` in the shader, in floats.
const FRAME_FLOATS: usize = LAMPS + MAX_LAMP_SHADOWS * 4 + 3 * 4 + 16 + 4 + 4 + 4;
/// Where `lamps` starts in `Frame`.
const LAMPS: usize = 16 + 4 + 4 + 4 + 16 + 4 + 9 * 4 + MAX_LIGHTS * 12 + 4;
/// Room for one `Frame`, in floats: a multiple of 256 bytes, as `OBJECT_STRIDE`.
const FRAME_STRIDE: usize = FRAME_FLOATS.next_multiple_of(64);
/// How many `Frame`s there is room for: the first view, each direction around each lamp, and
/// the other views.
const FRAMES: usize = 6 * MAX_LAMP_SHADOWS + MAX_VIEWS;

/// Where the `Frame` of a view is, in bytes.
fn view_offset(view: usize) -> u32 {
    let index = if view == 0 { 0 } else { 6 * MAX_LAMP_SHADOWS + view };
    (index * FRAME_STRIDE * size_of::<f32>()) as u32
}

/// `Object` in the shader, in floats: 256 bytes, the largest alignment any adapter may
/// require of dynamic offsets, so that a draw can start at any object.
const OBJECT_STRIDE: usize = 64;
/// Most objects in one draw: 16 KiB, the largest binding that WebGL guarantees. Must
/// match the shader.
const MAX_INSTANCES: usize = 64;
/// `objects` in the shader, in floats.
const OBJECTS_FLOATS: usize = MAX_INSTANCES * OBJECT_STRIDE;
/// Matrices in each row of the texture with joints.
const JOINTS_PER_ROW: usize = 256;
/// Bytes per instance of the buffer that stands in for what a mesh lacks: enough for any of
/// the layouts below.
const STAND_IN_BYTES: usize = 24;
/// Floats per joint: three texels, the upper rows of a matrix.
const JOINT_FLOATS: usize = 12;

/// Configures a [`Renderer`].
#[derive(Clone, Debug)]
#[must_use]
pub struct RendererBuilder {
    width: u32,
    height: u32,
    quality: Quality,
    adapter: AdapterPreference,
    present_mode: wgpu::PresentMode,
}

impl RendererBuilder {
    /// Sets how good pictures look, and thereby how long they take. A driver may not
    /// be capable of all of it; [`Renderer::quality`] tells what it does.
    pub fn quality(mut self, quality: Quality) -> Self {
        self.quality = quality;
        self
    }

    /// Sets which graphics driver to use.
    pub fn adapter(mut self, adapter: AdapterPreference) -> Self {
        self.adapter = adapter;
        self
    }

    /// Sets when frames are shown in a window; see [`Renderer::set_present_mode`].
    pub fn present_mode(mut self, mode: wgpu::PresentMode) -> Self {
        self.present_mode = mode;
        self
    }

    /// Creates a renderer that draws into memory.
    ///
    /// # Errors
    ///
    /// Fails if there is no suitable driver or the size is unusable.
    #[cfg(not(target_family = "wasm"))]
    pub fn build(self) -> Result<Renderer, RenderError> {
        pollster::block_on(self.build_with(&|_| Ok(None)))
    }

    /// Creates a renderer that draws to a window, such as an
    /// `Arc<winit::window::Window>` or an [`AndroidWindow`]. The program keeps calling
    /// [`resize`](Renderer::resize) when the size changes.
    ///
    /// # Errors
    ///
    /// Fails if there is no driver that can draw to the window.
    #[cfg(not(target_family = "wasm"))]
    pub fn build_for_window<W>(self, window: W) -> Result<Renderer, RenderError>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + Clone,
    {
        pollster::block_on(self.build_for_window_async(window))
    }

    /// As `build_for_window`, without blocking. Browsers have only this, and there
    /// the window can also be a `Canvas`.
    ///
    /// # Errors
    ///
    /// Fails if there is no driver that can draw to the window.
    pub async fn build_for_window_async<W>(self, window: W) -> Result<Renderer, RenderError>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + Clone,
    {
        self.build_with(&|instance| Ok(Some(instance.create_surface(window.clone())?))).await
    }

    async fn build_with(
        self,
        create_surface: &dyn Fn(
            &wgpu::Instance,
        ) -> Result<Option<wgpu::Surface<'static>>, RenderError>,
    ) -> Result<Renderer, RenderError> {
        if !matches!(self.quality.samples, 1 | 4) {
            return Err(RenderError::Samples(self.quality.samples));
        }
        let selection = adapter::select(&self.adapter, create_surface).await?;
        let limits = if selection.adapter.get_info().backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::downlevel_defaults()
        };
        let limits = limits.using_resolution(selection.adapter.limits());
        let max_size = limits.max_texture_dimension_2d;
        check_size(self.width, self.height, max_size)?;
        let flags = selection.adapter.get_downlevel_capabilities().flags;
        let can_anisotropy = flags.contains(wgpu::DownlevelFlags::ANISOTROPIC_FILTERING);
        let light = selection.adapter.get_texture_format_features(film::LIGHT_FORMAT);
        let can_film = light.flags.contains(
            wgpu::TextureFormatFeatureFlags::FILTERABLE
                | wgpu::TextureFormatFeatureFlags::BLENDABLE,
        ) && light.flags.sample_count_supported(self.quality.samples)
            && light.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
        let quality = self.quality.limited(max_size, can_anisotropy, can_film);
        let (device, queue) = selection
            .adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rust3d"),
                required_limits: limits,
                ..Default::default()
            })
            .await?;

        // wgpu's default is to panic. Keep the first error for `check` instead.
        let error = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&error);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            slot.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| e.to_string());
        }));

        let output = match selection.surface {
            None => {
                Output::Offscreen(offscreen_texture(&device, COLOR_FORMAT, self.width, self.height))
            }
            Some(surface) => {
                let size = (self.width, self.height);
                let config = window::configuration(
                    &surface,
                    &selection.adapter,
                    size,
                    self.present_mode,
                    |_| true,
                )?;
                surface.configure(&device, &config);
                Output::Window { surface: Some(surface), config }
            }
        };

        let textures = Textures::new(&device, &queue, quality.anisotropy);
        let pipelines = Pipelines::new(&device, &textures.layout, output.view_format(), quality);
        let frame_uniforms =
            Uniforms::new(&device, &pipelines.frame_layout, FRAME_STRIDE * FRAMES, FRAME_FLOATS);
        let joints = joint_texture(&device, 1);
        let object_uniforms = Uniforms::with_texture(
            &device,
            &pipelines.object_layout,
            OBJECTS_FLOATS * 2,
            OBJECTS_FLOATS,
            Some(&joints.create_view(&Default::default())),
        );
        // White, for as many instances as one draw can have.
        let stand_in: Vec<f32> = (0..MAX_INSTANCES * STAND_IN_BYTES / size_of::<f32>())
            .map(|i| if i % 4 == 3 { 0.0 } else { 1.0 })
            .collect();
        let stand_in = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rust3d stand-in"),
            contents: bytemuck::cast_slice(&stand_in),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let renderer = Renderer {
            attachments: Attachments::new(
                &device,
                output.view_format(),
                (self.width, self.height),
                quality.samples,
            ),
            adapter: selection.info,
            instance: selection.instance,
            gpu: selection.adapter,
            wanted_present_mode: self.present_mode,
            size: (self.width, self.height),
            quality,
            frame_quality: quality,
            max_size,
            can_light: can_film,
            geometries: HashMap::new(),
            textures,
            surroundings: Surroundings::new(&device, &queue, &pipelines.surroundings_layout),
            pipelines,
            film: None,
            depth: None,
            occlusion: None,
            #[cfg(feature = "overlay")]
            painter: None,
            frame_uniforms,
            object_uniforms,
            joints,
            stand_in,
            draw_calls: AtomicU32::new(0),
            output,
            error,
            queue,
            device,
        };
        renderer.check()?;
        Ok(renderer)
    }
}

/// Draws scenes, into memory or to a window.
///
/// ```no_run
/// use rust3d_core::*;
/// use rust3d_render::Renderer;
///
/// let mut scene = Scene::new();
/// scene.add(Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), BasicMaterial::new()));
/// let camera = PerspectiveCamera::new(50.0, 16.0 / 9.0, 0.1, 100.0).at(0.0, 0.0, 3.0);
///
/// let mut renderer = Renderer::new(1280, 720)?;
/// renderer.render_image(&scene, &camera)?.save_png("box.png")?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: AdapterInfo,
    /// These two are for windows that appear later.
    instance: wgpu::Instance,
    gpu: wgpu::Adapter,
    wanted_present_mode: wgpu::PresentMode,
    output: Output,
    attachments: Attachments,
    size: (u32, u32),
    quality: Quality,
    /// What the last frame did of it.
    frame_quality: Quality,
    max_size: u32,
    /// Whether it can draw light beyond white.
    can_light: bool,
    pipelines: Pipelines,
    /// Exists once a scene needs it.
    film: Option<Film>,
    /// How far away what the camera sees is. Exists once a scene needs it.
    depth: Option<wgpu::TextureView>,
    /// Exists once a scene needs it.
    occlusion: Option<Occlusion>,
    /// Exists once there is an overlay.
    #[cfg(feature = "overlay")]
    painter: Option<crate::overlay::Painter>,
    frame_uniforms: Uniforms,
    object_uniforms: Uniforms,
    /// The matrices of all joints in the frame, bound with `object_uniforms`.
    joints: wgpu::Texture,
    /// Vertex data for what a mesh lacks; see `extra_vertex_buffers`.
    stand_in: wgpu::Buffer,
    surroundings: Surroundings,
    /// Uploaded geometries by address. The `Weak` inside keeps the address from
    /// being reused while the entry exists.
    geometries: HashMap<usize, GpuGeometry>,
    textures: Textures,
    /// In the last frame.
    draw_calls: AtomicU32,
    error: Arc<Mutex<Option<String>>>,
}

impl Renderer {
    /// Creates a renderer that draws into memory, with default settings.
    ///
    /// # Errors
    ///
    /// See [`RendererBuilder::build`].
    #[cfg(not(target_family = "wasm"))]
    pub fn new(width: u32, height: u32) -> Result<Self, RenderError> {
        Self::builder(width, height).build()
    }

    /// Starts configuring a renderer.
    pub fn builder(width: u32, height: u32) -> RendererBuilder {
        let (quality, adapter) = (Quality::default(), AdapterPreference::Auto);
        let present_mode = wgpu::PresentMode::AutoVsync;
        RendererBuilder { width, height, quality, adapter, present_mode }
    }

    /// The quality in use. It is lower than what was asked for where the driver is not
    /// capable of that.
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// What the last frame did of [`quality`](Self::quality). It is lower if something that
    /// the scene would have had was left out: [occlusion](Quality::occlusion_samples) and the
    /// blur of a [lens](Quality::lens_samples), in frames with several views. That is also
    /// logged as a warning when it starts.
    pub fn frame_quality(&self) -> Quality {
        self.frame_quality
    }

    /// The graphics driver in use.
    pub fn adapter(&self) -> &AdapterInfo {
        &self.adapter
    }

    /// Output width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Changes the output size. Remember to update the camera's aspect ratio.
    ///
    /// # Errors
    ///
    /// Fails if either side is zero or larger than the adapter supports.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        check_size(width, height, self.max_size)?;
        if (width, height) == self.size {
            return Ok(());
        }
        match &mut self.output {
            Output::Offscreen(texture) => {
                *texture = offscreen_texture(&self.device, texture.format(), width, height);
            }
            Output::Window { surface, config } => {
                (config.width, config.height) = (width, height);
                if let Some(surface) = surface {
                    surface.configure(&self.device, config);
                }
            }
        }
        self.size = (width, height);
        let (format, samples) = (self.output.view_format(), self.quality.samples);
        self.attachments = Attachments::new(&self.device, format, self.size, samples);
        self.film = None;
        self.depth = None;
        self.occlusion = None;
        self.check()
    }

    /// Draws a frame. In a window it is also presented; if the window cannot
    /// currently be drawn to, for example because it is hidden, the frame is
    /// skipped.
    ///
    /// # Errors
    ///
    /// Fails if the scene has too many lights or shadow-casting lights, a texture
    /// is too large, the camera or a transform is not finite, or the driver
    /// reports an error.
    pub fn render(&mut self, scene: &Scene, camera: &dyn Camera) -> Result<(), RenderError> {
        self.render_views(scene, &[View::new(camera)])
    }

    /// How often the last frame told the GPU to draw meshes, for all views and shadow maps
    /// together. Fewer is faster, mostly in browsers. Up to 64 meshes that share a
    /// `Geometry`, textures and the kind of material are drawn at once.
    pub fn draw_calls(&self) -> u32 {
        self.draw_calls.load(Ordering::Relaxed)
    }

    /// As [`render`](Self::render), with several looks at the scene in one frame, each on its
    /// own part of the output. The first is drawn first. Shadow maps are drawn only once.
    ///
    /// ```no_run
    /// use rust3d_core::*;
    /// use rust3d_render::{Renderer, View, Viewport};
    ///
    /// # let (scene, roof) = (Scene::new(), Scene::new().add(Object3D::group()));
    /// let (left, right) = (Viewport::new(0, 0, 640, 720), Viewport::new(640, 0, 640, 720));
    /// let outside = PerspectiveCamera::new(50.0, left.aspect(), 0.1, 100.0).at(0.0, 2.0, 9.0);
    /// let inside = PerspectiveCamera::new(50.0, right.aspect(), 0.1, 100.0).at(0.0, 9.0, 0.1);
    ///
    /// let mut renderer = Renderer::new(1280, 720)?;
    /// renderer.render_views(
    ///     &scene,
    ///     &[
    ///         View::new(&outside).viewport(left),
    ///         View::new(&inside).viewport(right).hide([roof]).background(0x000000).fog(None),
    ///     ],
    /// )?;
    /// # Ok::<(), rust3d_render::RenderError>(())
    /// ```
    ///
    /// Outside the views is the background of the scene. Its [`Look`] is that of the whole
    /// picture. [Occlusion](Quality::occlusion_samples) and the
    /// blur of a [lens](Quality::lens_samples) are left out, unless there is one view
    /// without a viewport; [`frame_quality`](Self::frame_quality) tells.
    ///
    /// # Errors
    ///
    /// As `render`, and if there are no views, more than [`MAX_VIEWS`], or a viewport is not
    /// entirely on the output.
    pub fn render_views(&mut self, scene: &Scene, views: &[View<'_>]) -> Result<(), RenderError> {
        self.render_layers(scene, views, |_, _| {})
    }

    /// Draws a frame, and then whatever `over` adds to it.
    fn render_layers(
        &mut self,
        scene: &Scene,
        views: &[View<'_>],
        over: impl FnOnce(&Self, &wgpu::TextureView),
    ) -> Result<(), RenderError> {
        self.draw_calls.store(0, Ordering::Relaxed);
        let (width, height) = self.size;
        for viewport in views.iter().filter_map(|view| view.viewport) {
            let fits = |start: u32, length: u32, size: u32| {
                length > 0 && start.checked_add(length).is_some_and(|end| end <= size)
            };
            if !fits(viewport.x, viewport.width, width)
                || !fits(viewport.y, viewport.height, height)
            {
                return Err(RenderError::Viewport { viewport, width, height });
            }
        }
        let film = self.quality.film && film::is_used(&scene.look);
        let split = is_split(views);
        let projections = views.iter().map(|view| view.camera.projection_matrix());
        let lens = scene.lens.filter(|lens| {
            self.quality.lens_samples > 0 && projections.clone().any(|p| lens::is_used(lens, &p))
        });
        let light = lens.is_some() && !split || film && scene.look.bloom > 0.0;
        let mut frame = FrameData::collect(scene, views, self.max_size, &self.quality, light)?;
        self.note_quality(frame.lacks_occlusion, lens.is_some() && split, frame.lacks_lit_fog);
        if let Some(environment) = &scene.environment {
            let layout = &self.pipelines.surroundings_layout;
            self.surroundings.set_environment(&self.device, &self.queue, layout, environment);
            frame.set_environment(environment.intensity, &self.surroundings.soft_light);
        }
        let Some((surface_texture, view)) = self.acquire()? else { return self.check() };
        let effects = Effects {
            look: film.then_some(&scene.look),
            projection: views[0].camera.projection_matrix(),
            occlusion_radius: frame.occlusion.then_some(scene.occlusion_radius),
            lens: lens.filter(|_| !split),
            exposure: None,
        };
        let background =
            if frame.is_split() { scene.background } else { frame.views[0].background };
        let target = Target {
            view: &view,
            attachments: self.attachments.clone(),
            size: self.size,
            clear: opaque(background),
        };
        self.draw(&frame, &effects, &target);
        over(self, &view);
        self.finish(surface_texture)
    }

    /// Remembers what a frame leaves out, and warns when that starts.
    fn note_quality(&mut self, lacks_occlusion: bool, lacks_lens: bool, lacks_lit_fog: bool) {
        let mut drawn = self.quality;
        if lacks_occlusion {
            drawn.occlusion_samples = 0;
            if self.frame_quality.occlusion_samples != 0 {
                log::warn!("occlusion is left out of frames with several views");
            }
        }
        if lacks_lens {
            drawn.lens_samples = 0;
            if self.frame_quality.lens_samples != 0 {
                log::warn!("the blur of the lens is left out of frames with several views");
            }
        }
        if lacks_lit_fog {
            drawn.fog_samples = 0;
            if self.frame_quality.fog_samples != 0 {
                log::warn!("the light of lamps in fog is left out of frames with several views");
            }
        }
        self.frame_quality = drawn;
    }

    /// Shows a frame that has been drawn.
    fn finish(&mut self, surface_texture: Option<wgpu::SurfaceTexture>) -> Result<(), RenderError> {
        if let Some(texture) = surface_texture {
            self.queue.present(texture);
        }
        self.geometries.retain(|_, g| g.source.strong_count() > 0);
        self.textures.clean_up();
        #[cfg(feature = "overlay")]
        if let Some(painter) = &mut self.painter {
            painter.forget_lives();
        }
        self.check()
    }

    /// Draws a frame and returns it.
    ///
    /// # Errors
    ///
    /// As [`render`](Self::render) and [`read_image`](Self::read_image).
    #[cfg(not(target_family = "wasm"))]
    pub fn render_image(
        &mut self,
        scene: &Scene,
        camera: &dyn Camera,
    ) -> Result<crate::Image, RenderError> {
        self.render(scene, camera)?;
        self.read_image()
    }

    /// Returns the first error wgpu has reported since the last check.
    fn check(&self) -> Result<(), RenderError> {
        match self.error.lock().unwrap_or_else(PoisonError::into_inner).take() {
            Some(message) => Err(RenderError::Gpu(message)),
            None => Ok(()),
        }
    }

    /// Draws the average of many pictures, as a camera does while its shutter is open: a photo
    /// mode. Each is taken through another point of the scene's [`Lens`](rust3d_core::Lens), if
    /// it has one, and another point of each pixel, so what is out of focus is blurred as in
    /// reality, edges are smooth, and soft shadows lose their grain. That takes about as long as
    /// that many frames, so it is for pictures of things that stand still.
    ///
    /// 64 pictures do for small blurs; strong ones need hundreds. With that many, one
    /// [sample](Quality::samples) per pixel is as smooth as four, faster, and keeps small lamps
    /// that are out of focus brighter. This does not depend on
    /// [`lens_samples`](Quality::lens_samples), which is for the quick way that
    /// [`render`](Self::render) does it.
    ///
    /// ```no_run
    /// use rust3d_core::*;
    /// use rust3d_render::{Quality, Renderer};
    ///
    /// # let mut scene = Scene::new();
    /// # let camera = PerspectiveCamera::new(50.0, 1.5, 0.1, 100.0);
    /// scene.lens = Some(Lens::new(3.0, 0.02));
    /// let mut renderer = Renderer::builder(1920, 1280).quality(Quality::HIGH).build()?;
    /// renderer.render_photo(&scene, &camera, 200)?;
    /// renderer.read_image()?.save_png("photo.png")?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`render`](Self::render). Also fails if the driver cannot draw to 32-bit numbers, which
    /// some phones and browsers cannot.
    pub fn render_photo(
        &mut self,
        scene: &Scene,
        camera: &dyn Camera,
        pictures: u32,
    ) -> Result<(), RenderError> {
        let sums = self.gpu.get_texture_format_features(photo::SUM_FORMAT);
        if !self.can_light || !sums.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return Err(RenderError::Photo);
        }
        self.draw_calls.store(0, Ordering::Relaxed);
        self.note_quality(false, false, false);
        let Some((surface_texture, view)) = self.acquire()? else { return self.check() };
        let lens = scene.lens.filter(|lens| lens::is_used(lens, &camera.projection_matrix()));
        let count = pictures.max(1);
        for index in 0..count {
            let exposure = Exposure { index, count };
            let camera = exposure.camera(camera, lens.as_ref(), self.size);
            let views = [View::new(&camera)];
            let mut frame = FrameData::collect(scene, &views, self.max_size, &self.quality, true)?;
            if let Some(turn) = frame.views[0].uniforms.last_mut() {
                *turn = exposure.turn();
            }
            if let Some(environment) = &scene.environment {
                let layout = &self.pipelines.surroundings_layout;
                self.surroundings.set_environment(&self.device, &self.queue, layout, environment);
                frame.set_environment(environment.intensity, &self.surroundings.soft_light);
            }
            let effects = Effects {
                look: Some(&scene.look).filter(|look| self.quality.film && film::is_used(look)),
                projection: camera.projection_matrix(),
                occlusion_radius: frame.occlusion.then_some(scene.occlusion_radius),
                lens: None,
                exposure: Some(exposure),
            };
            let target = Target {
                view: &view,
                attachments: self.attachments.clone(),
                size: self.size,
                clear: opaque(scene.background),
            };
            self.draw(&frame, &effects, &target);
        }
        self.finish(surface_texture)
    }

    /// Draws to a target. Effects need textures of the size of the output, so they are only for
    /// that.
    fn draw(&mut self, frame: &FrameData<'_>, effects: &Effects<'_>, target: &Target<'_>) {
        let output = target.view;
        let Effects { look, projection, occlusion_radius, lens, exposure } = *effects;
        let with_film = look.is_some() || lens.is_some() || exposure.is_some();
        let plain = Look::new();
        let look = look.unwrap_or(&plain);
        let with_light = look.bloom > 0.0 || lens.is_some() || exposure.is_some();
        let (format, samples) = (self.output.view_format(), self.quality.samples);
        if with_film && self.film.as_ref().is_none_or(|film| film.light.is_some() != with_light) {
            self.film = Some(Film::new(&self.device, format, self.size, samples, with_light));
        }
        let with_depth = occlusion_radius.is_some() || lens.is_some() || frame.lit_fog;
        if with_depth && self.depth.is_none() {
            let depth = depth_target(&self.device, self.size);
            let layout = &self.pipelines.surroundings_layout;
            self.surroundings.set_depth(&self.device, layout, &depth);
            self.depth = Some(depth);
        }
        let depth = self.depth.clone().filter(|_| with_depth);
        if let (Some(depth), None, Some(_)) = (&depth, &self.occlusion, occlusion_radius) {
            let samples = self.quality.occlusion_samples;
            let occlusion = Occlusion::new(&self.device, self.size, samples, depth);
            let layout = &self.pipelines.surroundings_layout;
            self.surroundings.set_occlusion(&self.device, layout, [&occlusion.open, depth]);
            self.occlusion = Some(occlusion);
        }
        if let (Some(film), Some(depth), Some(_)) = (&mut self.film, &depth, lens) {
            let samples = self.quality.lens_samples;
            film.prepare_blur(&self.device, format, self.size, samples, depth);
        }
        if let (Some(film), Some(_)) = (&mut self.film, exposure)
            && let (None, Some(picture)) = (&film.photo, film.picture())
        {
            film.photo = Some(Photo::new(&self.device, format, self.size, picture));
        }
        for (i, view) in frame.views.iter().enumerate() {
            let (buffer, offset) = (&self.frame_uniforms.buffer, u64::from(view_offset(i)));
            self.queue.write_buffer(buffer, offset, bytemuck::cast_slice(&view.uniforms));
        }
        for (i, face) in frame.lamp_faces.iter().enumerate() {
            let Some(face) = face else { continue };
            let mut uniforms = frame.views[0].uniforms.clone();
            uniforms[SHADOW_FROM_WORLD..][..16].copy_from_slice(&face.to_cols_array());
            let offset = ((1 + i) * FRAME_STRIDE * size_of::<f32>()) as u64;
            let buffer = &self.frame_uniforms.buffer;
            self.queue.write_buffer(buffer, offset, bytemuck::cast_slice(&uniforms));
        }
        self.reserve_objects(frame);
        self.write_joints(&frame.joints);
        self.queue.write_buffer(
            &self.object_uniforms.buffer,
            0,
            bytemuck::cast_slice(&frame.objects),
        );
        if frame.is_split() {
            self.pipelines.prepare_background(&self.device, with_light);
        }
        let fog_key = (with_light, !frame.lamp_faces.is_empty());
        if frame.lit_fog {
            self.pipelines.prepare_lit_fog(&self.device, fog_key);
        }
        for draw in frame.views.iter().flat_map(|view| &view.draws) {
            if draw.visible > 0 {
                self.pipelines.prepare(&self.device, draw.pipeline);
                if with_depth && draw.pipeline.is_seen() {
                    self.pipelines.prepare_shadow(&self.device, draw.depth_pipeline());
                }
            }
            if frame.casts_shadows() && draw.casts_shadow {
                self.pipelines.prepare_shadow(&self.device, draw.shadow_pipeline());
            }
            self.geometries
                .entry(address(&draw.mesh.geometry))
                .or_insert_with(|| GpuGeometry::new(&self.device, &draw.mesh.geometry))
                .prepare(&self.device, &draw.mesh.geometry, draw.pipeline);
            self.textures.prepare(&self.device, &self.queue, &draw.mesh.material);
        }

        let mut encoder = self.device.create_command_encoder(&Default::default());
        // Those of the first picture of a photo will do for the others.
        let new_shadows = exposure.is_none_or(|exposure| exposure.index == 0);
        if new_shadows && frame.sun_shadow.is_some() {
            self.draw_shadows(frame, &mut encoder);
        }
        if new_shadows && !frame.lamp_faces.is_empty() {
            self.draw_lamp_shadows(frame, &mut encoder);
        }
        if let Some(depth) = &depth {
            self.draw_depth(frame, &mut encoder, depth);
        }
        if let Some((occlusion, radius)) = self.occlusion.as_ref().zip(occlusion_radius) {
            let turn = exposure.map_or(0.0, Exposure::turn);
            occlusion.draw(&self.queue, &mut encoder, projection, radius, turn);
        }
        // The scene goes to the film first, if there is one.
        let film = self.film.as_ref().filter(|_| with_film);
        let view = film.map_or(output, |film| &film.color);
        let (color, resolve_target) = match &target.attachments.multisampled {
            Some(multisampled) => (multisampled, Some(view)),
            None => (view, None),
        };
        let attachment = |view, resolve_target: Option<_>| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(target.clear),
                    store: match resolve_target {
                        Some(_) => wgpu::StoreOp::Discard,
                        None => wgpu::StoreOp::Store,
                    },
                },
            })
        };
        let mut attachments = vec![attachment(color, resolve_target)];
        if let Some(light) = film.and_then(|film| film.light.as_ref()) {
            attachments.push(attachment(&light.target, light.resolve_target.as_ref()));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rust3d scene"),
            color_attachments: &attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.attachments.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        for (i, view) in frame.views.iter().enumerate() {
            pass.set_bind_group(0, &self.frame_uniforms.bind_group, &[view_offset(i)]);
            if frame.is_split() {
                let (width, height) = target.size;
                let all = Viewport::new(0, 0, width, height);
                let Viewport { x, y, width, height } = view.viewport.unwrap_or(all);
                pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
                pass.set_scissor_rect(x, y, width, height);
                pass.set_pipeline(&self.pipelines.backgrounds[&with_light]);
                pass.draw(0..3, 0..1);
            }
            pass.set_bind_group(2, &self.surroundings.bind_group, &[]);
            for draw in view.draws.iter().filter(|draw| draw.visible > 0) {
                pass.set_pipeline(&self.pipelines.cache[&draw.pipeline]);
                pass.set_bind_group(3, self.textures.bind_group(&draw.textures), &[]);
                self.draw_meshes(&mut pass, draw, draw.visible);
            }
        }
        if frame.lit_fog {
            pass.set_pipeline(&self.pipelines.lit_fog[&fog_key]);
            pass.set_bind_group(0, &self.frame_uniforms.bind_group, &[view_offset(0)]);
            pass.set_bind_group(2, &self.surroundings.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        drop(pass);
        if let Some(film) = film {
            if let Some((photo, exposure)) = film.photo.as_ref().zip(exposure) {
                photo.expose(&mut encoder, exposure);
            }
            if let Some(((blur, _), lens)) = film.blur.as_ref().zip(lens) {
                blur.draw(&self.queue, &mut encoder, projection, &lens);
            }
            if exposure.is_none_or(|exposure| exposure.index + 1 == exposure.count) {
                film.develop(&self.queue, &mut encoder, look, lens.is_some(), output);
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Makes room for all objects and joints of a frame.
    fn reserve_objects(&mut self, frame: &FrameData<'_>) {
        let rows = frame.joints.len().div_ceil(JOINTS_PER_ROW * JOINT_FLOATS) as u32;
        let floats = self.object_uniforms.floats();
        // The shader sees a whole array, also from the last object on.
        let needed = frame.objects.len() + OBJECTS_FLOATS;
        let enlarge_joints = rows > self.joints.height();
        if !enlarge_joints && needed <= floats {
            return;
        }
        if enlarge_joints {
            let rows = rows.next_power_of_two().min(self.max_size).max(rows);
            self.joints = joint_texture(&self.device, rows);
        }
        self.object_uniforms = Uniforms::with_texture(
            &self.device,
            &self.pipelines.object_layout,
            needed.next_power_of_two().max(floats),
            OBJECTS_FLOATS,
            Some(&self.joints.create_view(&Default::default())),
        );
    }

    fn write_joints(&self, joints: &[f32]) {
        if joints.is_empty() {
            return;
        }
        let row = JOINTS_PER_ROW * JOINT_FLOATS;
        let mut padded = joints.to_vec();
        padded.resize(joints.len().next_multiple_of(row), 0.0);
        self.queue.write_texture(
            self.joints.as_image_copy(),
            bytemuck::cast_slice(&padded),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((row * size_of::<f32>()) as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: self.joints.width(),
                height: (padded.len() / row) as u32,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Fills the shadow map with the distance from the light to whatever it
    /// reaches first.
    fn draw_shadows(&mut self, frame: &FrameData<'_>, encoder: &mut wgpu::CommandEncoder) {
        let layout = &self.pipelines.surroundings_layout;
        self.surroundings.enlarge_shadow_map(&self.device, layout, self.quality.shadow_size);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rust3d shadows"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.surroundings.shadow_map,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.frame_uniforms.bind_group, &[0]);
        // The outermost texels stay empty, so that nothing beyond the map is in shadow.
        if let Some(inner @ 1..) = self.quality.shadow_size.checked_sub(2) {
            pass.set_scissor_rect(1, 1, inner, inner);
        }
        let sun = frame.sun_shadow.unwrap_or_default();
        for draw in frame.shadow_draws().filter(|draw| may_be_in_view(sun, &draw.bounds)) {
            self.draw_shadow(&mut pass, draw);
        }
    }

    /// Fills the shadow map of point lights and spotlights: a row for each, with what is in each
    /// of the six directions around it, as far as it shines there.
    fn draw_lamp_shadows(&mut self, frame: &FrameData<'_>, encoder: &mut wgpu::CommandEncoder) {
        let layout = &self.pipelines.surroundings_layout;
        let size = self.quality.lamp_shadow_size;
        let rows = (frame.lamp_faces.len() / 6) as u32;
        self.surroundings.enlarge_lamp_shadows(&self.device, layout, size, rows);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rust3d lamp shadows"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.surroundings.lamp_shadows,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        for (i, face) in (0..).zip(&frame.lamp_faces) {
            let Some(face) = *face else { continue };
            let (x, y) = (i % 6 * size, i / 6 * size);
            pass.set_viewport(x as f32, y as f32, size as f32, size as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, size, size);
            let offset = (1 + i as usize) * FRAME_STRIDE * size_of::<f32>();
            pass.set_bind_group(0, &self.frame_uniforms.bind_group, &[offset as u32]);
            let reached = |draw: &&Draw<'_>| may_be_in_view(face, &draw.bounds);
            for draw in frame.shadow_draws().filter(reached) {
                self.draw_shadow(&mut pass, draw);
            }
        }
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, draw: &Draw<'_>) {
        if matches!(draw.mesh.material.alpha_mode(), AlphaMode::Cutoff(_)) {
            pass.set_bind_group(3, self.textures.bind_group(&draw.textures), &[]);
        }
        pass.set_pipeline(&self.pipelines.shadows[&draw.shadow_pipeline()]);
        self.draw_meshes(pass, draw, draw.count);
    }

    /// Fills a texture with the depth of whatever the camera sees first.
    fn draw_depth(
        &self,
        frame: &FrameData<'_>,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rust3d depth"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.frame_uniforms.bind_group, &[0]);
        let solid = |draw: &&Draw<'_>| draw.visible > 0 && draw.pipeline.is_seen();
        for draw in frame.views[0].draws.iter().filter(solid) {
            if matches!(draw.mesh.material.alpha_mode(), AlphaMode::Cutoff(_)) {
                pass.set_bind_group(3, self.textures.bind_group(&draw.textures), &[]);
            }
            pass.set_pipeline(&self.pipelines.shadows[&draw.depth_pipeline()]);
            self.draw_meshes(&mut pass, draw, draw.visible);
        }
    }

    /// Draws the first `count` meshes with whichever pipeline is set.
    fn draw_meshes(&self, pass: &mut wgpu::RenderPass<'_>, draw: &Draw<'_>, count: u32) {
        let geometry = &self.geometries[&address(&draw.mesh.geometry)];
        let indices = if draw.pipeline.lines { &geometry.lines } else { &geometry.triangles };
        let Some((indices, length)) = indices else { return };
        let offset = draw.first * OBJECT_STRIDE * size_of::<f32>();
        pass.set_bind_group(1, &self.object_uniforms.bind_group, &[offset as u32]);
        pass.set_vertex_buffer(0, geometry.vertices.slice(..));
        let influences = geometry.influences.as_ref().filter(|_| draw.pipeline.posed);
        let light_uvs = geometry.light_uvs.as_ref().filter(|_| draw.pipeline.light_map);
        if draw.pipeline.is_extra() {
            for (slot, buffer) in (1..).zip([influences, light_uvs, geometry.colors.as_ref()]) {
                pass.set_vertex_buffer(slot, buffer.unwrap_or(&self.stand_in).slice(..));
            }
        } else {
            for (slot, buffer) in (1..).zip([influences, light_uvs].into_iter().flatten()) {
                pass.set_vertex_buffer(slot, buffer.slice(..));
            }
        }
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..*length, 0, 0..count);
        self.draw_calls.fetch_add(1, Ordering::Relaxed);
    }
}

fn check_size(width: u32, height: u32, max: u32) -> Result<(), RenderError> {
    if (1..=max).contains(&width) && (1..=max).contains(&height) {
        Ok(())
    } else {
        Err(RenderError::Size { width, height, max })
    }
}

fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format != format.remove_srgb_suffix()
}

/// Where finished frames go.
#[derive(Debug)]
enum Output {
    Offscreen(wgpu::Texture),
    /// Without a surface while there is no window.
    Window {
        surface: Option<wgpu::Surface<'static>>,
        config: wgpu::SurfaceConfiguration,
    },
}

impl Output {
    /// Always an sRGB format, so that the hardware encodes linear colours.
    fn view_format(&self) -> wgpu::TextureFormat {
        match self {
            Self::Offscreen(texture) => texture.format(),
            Self::Window { config, .. } => config.format.add_srgb_suffix(),
        }
    }
}

fn offscreen_texture(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rust3d output"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}

/// Where a scene is drawn.
struct Target<'a> {
    view: &'a wgpu::TextureView,
    attachments: Attachments,
    size: (u32, u32),
    /// Where there are no objects.
    clear: wgpu::Color,
}

/// Per-size textures that are not kept after a frame.
#[derive(Clone, Debug)]
pub(crate) struct Attachments {
    depth: wgpu::TextureView,
    multisampled: Option<wgpu::TextureView>,
}

impl Attachments {
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        samples: u32,
    ) -> Self {
        let create = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    texture_binding_view_dimension: None,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Self {
            depth: create("rust3d depth", DEPTH_FORMAT),
            multisampled: (samples > 1).then(|| create("rust3d multisampled", format)),
        }
    }
}

/// An environment in graphics memory.
#[derive(Clone, Debug)]
struct PreparedEnvironment {
    source: Weak<[Color]>,
    reflections: wgpu::TextureView,
    soft_light: SoftLight,
}

/// What surrounds the objects: the shadow map, and what mirrors show. Always bound,
/// so it must exist, but full size only once it is used.
#[derive(Debug)]
struct Surroundings {
    shadow_map: wgpu::TextureView,
    shadow_size: u32,
    /// Those of point lights; see `Renderer::draw_lamp_shadows`.
    lamp_shadows: wgpu::TextureView,
    /// How many it has room for.
    lamp_rows: u32,
    reflections: wgpu::TextureView,
    soft_light: SoftLight,
    /// The environment in `reflections`. The `Weak` keeps its address from being
    /// reused.
    source: Weak<[Color]>,
    /// All environments that still exist, because preparing one takes long, and pictures in
    /// overlays can have others than the scene.
    prepared: Vec<PreparedEnvironment>,
    /// How much light from all around reaches each pixel, and the depth of what is there.
    occlusion: [wgpu::TextureView; 2],
    bind_group: wgpu::BindGroup,
}

impl Surroundings {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout) -> Self {
        let shadow_map = shadow_map(device, 1, 1);
        let lamp_shadows = self::shadow_map(device, 1, 1);
        let reflections = reflection_map(device, queue, 1, 1, &[[0; 4]; 6]);
        // Not looked at until there is something to see.
        let occlusion = [self::shadow_map(device, 1, 1), self::shadow_map(device, 1, 1)];
        let bind_group =
            Self::bind(device, layout, &shadow_map, &lamp_shadows, &reflections, &occlusion);
        let source = Weak::<[Color; 0]>::new();
        let soft_light = SoftLight::default();
        Self {
            shadow_map,
            shadow_size: 1,
            lamp_shadows,
            lamp_rows: 0,
            reflections,
            soft_light,
            source,
            prepared: Vec::new(),
            occlusion,
            bind_group,
        }
    }

    fn set_occlusion(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        open_and_depth: [&wgpu::TextureView; 2],
    ) {
        self.occlusion = open_and_depth.map(Clone::clone);
        self.rebind(device, layout);
    }

    fn set_depth(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        depth: &wgpu::TextureView,
    ) {
        self.occlusion[1] = depth.clone();
        self.rebind(device, layout);
    }

    fn rebind(&mut self, device: &wgpu::Device, layout: &wgpu::BindGroupLayout) {
        self.bind_group = Self::bind(
            device,
            layout,
            &self.shadow_map,
            &self.lamp_shadows,
            &self.reflections,
            &self.occlusion,
        );
    }

    /// `size` must be the same each time.
    fn enlarge_lamp_shadows(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        size: u32,
        rows: u32,
    ) {
        if self.lamp_rows < rows {
            self.lamp_shadows = shadow_map(device, 6 * size, rows * size);
            self.lamp_rows = rows;
            self.rebind(device, layout);
        }
    }

    fn enlarge_shadow_map(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        size: u32,
    ) {
        if self.shadow_size != size {
            self.shadow_map = shadow_map(device, size, size);
            self.shadow_size = size;
            self.rebind(device, layout);
        }
    }

    fn set_environment(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        environment: &Environment,
    ) {
        let source = Arc::downgrade(environment.radiance());
        if self.source.ptr_eq(&source) {
            return;
        }
        self.prepared.retain(|prepared| prepared.source.strong_count() > 0);
        let known = self.prepared.iter().find(|prepared| prepared.source.ptr_eq(&source));
        let prepared = known.cloned().unwrap_or_else(|| {
            let pixels = environment::reflections(environment);
            let (size, levels) = (environment::face_size(), environment::LEVELS as u32);
            let prepared = PreparedEnvironment {
                source: source.clone(),
                reflections: reflection_map(device, queue, size, levels, &pixels),
                soft_light: environment::soft_light(environment),
            };
            self.prepared.push(prepared.clone());
            prepared
        });
        self.reflections = prepared.reflections;
        self.soft_light = prepared.soft_light;
        self.source = source;
        self.rebind(device, layout);
    }

    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        shadow_map: &wgpu::TextureView,
        lamp_shadows: &wgpu::TextureView,
        reflections: &wgpu::TextureView,
        [open, depth]: &[wgpu::TextureView; 2],
    ) -> wgpu::BindGroup {
        let linear = wgpu::SamplerDescriptor {
            label: Some("rust3d surroundings"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        };
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..linear.clone()
        });
        let reflection_sampler = device.create_sampler(&linear);
        let nearest_sampler = crate::nearest_sampler(device);
        let resources = [
            wgpu::BindingResource::TextureView(shadow_map),
            wgpu::BindingResource::Sampler(&shadow_sampler),
            wgpu::BindingResource::TextureView(reflections),
            wgpu::BindingResource::Sampler(&reflection_sampler),
            wgpu::BindingResource::TextureView(shadow_map),
            wgpu::BindingResource::TextureView(open),
            wgpu::BindingResource::TextureView(depth),
            wgpu::BindingResource::TextureView(lamp_shadows),
            wgpu::BindingResource::TextureView(lamp_shadows),
            wgpu::BindingResource::Sampler(&nearest_sampler),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rust3d surroundings"),
            layout,
            entries: &entries,
        })
    }
}

fn shadow_map(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("rust3d shadow map"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A cube map of half floats.
fn reflection_map(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: u32,
    levels: u32,
    pixels: &[[u16; 4]],
) -> wgpu::TextureView {
    let descriptor = wgpu::TextureDescriptor {
        label: Some("rust3d reflections"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 6 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::Cube),
        view_formats: &[],
    };
    let order = wgpu::util::TextureDataOrder::LayerMajor;
    device
        .create_texture_with_data(queue, &descriptor, order, bytemuck::cast_slice(pixels))
        .create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        })
}

fn joint_texture(device: &wgpu::Device, rows: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rust3d joints"),
        size: wgpu::Extent3d {
            width: JOINTS_PER_ROW as u32 * 3,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}

/// How a shadow map lies in the world.
struct ShadowFit {
    /// To its clip space.
    clip_from_world: Mat4,
    /// Its width.
    extent: f32,
    /// From its nearest to its farthest distance.
    depth: f32,
}

/// Fits the shadow map around everything that casts shadows.
///
/// Or around an area; then it is empty beyond. `size` is that of the map in texels.
fn fit_shadow(
    towards_light: Vec3,
    casters: &[Aabb],
    area: Option<ShadowArea>,
    size: u32,
) -> Option<ShadowFit> {
    let forward = -towards_light.try_normalize()?;
    let (right, up) = forward.any_orthonormal_pair();
    let axes = Mat4::from_cols(right.extend(0.0), up.extend(0.0), forward.extend(0.0), Vec4::W);
    let light_from_world = axes.transpose();
    let seen = casters.iter().map(|bounds| bounds.transformed(light_from_world));
    // Its middle and width.
    let square = area.map(|ShadowArea { center, half_size }| {
        let extent = half_size * 2.0;
        // In whole texels, or edges of shadows would shimmer when it moves.
        let texel = extent / size as f32;
        let centre = light_from_world.transform_point3(center).truncate();
        ((centre / texel).round() * texel, extent)
    });
    let bounds = match square {
        None => seen.reduce(|a, b| a.union(&b))?,
        Some((centre, extent)) => {
            let (min, max) = (centre - extent * 0.5, centre + extent * 0.5);
            if !(extent > 0.0 && min.is_finite() && max.is_finite()) {
                return None;
            }
            let reaches =
                |b: &Aabb| b.min.truncate().cmple(max).all() && b.max.truncate().cmpge(min).all();
            let all = seen.filter(reaches).reduce(|a, b| a.union(&b))?;
            Aabb { min: min.extend(all.min.z), max: max.extend(all.max.z) }
        }
    };
    // A margin keeps the outermost texels empty, and flat scenes from having
    // no depth.
    let size = (bounds.max - bounds.min) * 1.02 + 1e-3;
    let extent = square.map_or(size.x.max(size.y), |(_, extent)| extent);
    let scale = Vec3::new(2.0 / extent, 2.0 / extent, 1.0 / size.z);
    let centre = (bounds.min + bounds.max) * 0.5;
    let offset = Vec3::new(0.0, 0.0, 0.5) - centre * scale;
    let clip_from_light = Mat4::from_translation(offset) * Mat4::from_scale(scale);
    let clip_from_world = clip_from_light * light_from_world;
    Some(ShadowFit { clip_from_world, extent, depth: size.z })
}

/// The shadow map of a point light.
struct LampFit {
    /// To the clip space of each part: along x, -x, y, -y, z and -z.
    faces: [Mat4; 6],
    /// Between which distances it sees things.
    near: f32,
    far: f32,
}

/// Fits the shadow map of a point light or spotlight around everything that casts shadows. Must match
/// `lamp_place` and `lamp_depth` in the shader.
fn fit_lamp(position: Vec3, radius: f32, casters: &[Aabb], size: u32) -> Option<LampFit> {
    let farthest =
        |bounds: &Aabb| (bounds.max - position).abs().max((bounds.min - position).abs()).length();
    let far = casters.iter().map(farthest).reduce(f32::max)? * 1.01 + 1e-3;
    // Not 0, or all depths would be the same.
    let near = radius.max(far * 1e-3);
    if near >= far {
        return None;
    }
    // Lamps often hang exactly below or above a corner of something, which then is at infinity
    // for the directions to the sides. SwiftShader, which Chrome uses without a GPU, leaves out
    // such triangles. So look from very slightly beside the light.
    let position = position + Vec3::new(1.0, 0.7, 0.4) * far * 1e-5;
    // Neighbours get mixed, so the outermost texels belong to the next direction.
    let scale = (size as f32 - 4.0) / size as f32;
    let range = far / (far - near);
    let faces = [0, 1, 2, 3, 4, 5].map(|face| {
        let axis = face / 2;
        let mut forward = Vec3::ZERO;
        forward[axis] = if face % 2 == 0 { 1.0 } else { -1.0 };
        let (mut right, mut up) = (Vec3::ZERO, Vec3::ZERO);
        right[(axis + 1) % 3] = scale;
        up[(axis + 2) % 3] = scale;
        let rows = Mat4::from_cols(
            right.extend(0.0),
            up.extend(0.0),
            (forward * range).extend(-range * near),
            forward.extend(0.0),
        );
        rows.transpose() * Mat4::from_translation(-position)
    });
    Some(LampFit { faces, near, far })
}

/// Whether a cone of light may reach one of the faces of `fit_lamp`: `way` is its middle, and
/// `angle` from there to its edge, in radians.
fn reaches_face(face: usize, way: Vec3, angle: f32) -> bool {
    if angle >= FRAC_PI_2 {
        return true;
    }
    let side = if face % 2 == 0 { 1.0 } else { -1.0 };
    let mut forward = Vec3::ZERO;
    forward[face / 2] = side;
    // The corners of the face are farthest from its middle: one along each axis.
    let corner = (1.0 / 3f32.sqrt()).acos();
    if way.angle_between(forward) > angle + corner {
        return false;
    }
    // What the face sees is between four planes at 45 degrees. The cone is outside if it is
    // entirely behind one of them.
    [1, 2].into_iter().flat_map(|next| [(next, 1.0), (next, -1.0)]).all(|(next, sign)| {
        let mut inwards = forward;
        inwards[(face / 2 + next) % 3] = sign;
        way.dot(inwards.normalize()) >= -angle.sin()
    })
}

/// A uniform buffer bound at a dynamic offset.
#[derive(Debug)]
struct Uniforms {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Uniforms {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        floats: usize,
        binding_floats: usize,
    ) -> Self {
        Self::with_texture(device, layout, floats, binding_floats, None)
    }

    fn with_texture(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        floats: usize,
        binding_floats: usize,
        texture: Option<&wgpu::TextureView>,
    ) -> Self {
        let bytes = |floats: usize| (floats * size_of::<f32>()) as u64;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rust3d uniforms"),
            size: bytes(floats),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(bytes(binding_floats)),
            }),
        }];
        entries.extend(texture.map(|view| wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::TextureView(view),
        }));
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rust3d uniforms"),
            layout,
            entries: &entries,
        });
        Self { buffer, bind_group }
    }

    fn floats(&self) -> usize {
        self.buffer.size() as usize / size_of::<f32>()
    }
}

/// Vertex data in graphics memory. Indices and light map coordinates get there when
/// first needed.
#[derive(Debug)]
struct GpuGeometry {
    source: Weak<rust3d_core::GeometryData>,
    vertices: wgpu::Buffer,
    influences: Option<wgpu::Buffer>,
    colors: Option<wgpu::Buffer>,
    light_uvs: Option<wgpu::Buffer>,
    triangles: Option<(wgpu::Buffer, u32)>,
    lines: Option<(wgpu::Buffer, u32)>,
}

/// Whether vertices have colours, of their own or of the mesh.
fn has_colors(geometry: &Geometry) -> bool {
    !geometry.colors().is_empty() || !geometry.tint_mask().is_empty()
}

fn address(geometry: &Geometry) -> usize {
    Arc::as_ptr(geometry.as_arc()).addr()
}

impl GpuGeometry {
    fn new(device: &wgpu::Device, geometry: &Geometry) -> Self {
        let attributes = geometry.positions().iter().zip(geometry.normals()).zip(geometry.uvs());
        let vertices: Vec<[f32; 8]> = attributes
            .map(|((&[x, y, z], &[nx, ny, nz]), &[u, v])| [x, y, z, nx, ny, nz, u, v])
            .collect();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rust3d vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let influences: Vec<[u32; 6]> = geometry.influences().iter().map(pack_influences).collect();
        let influences = (!influences.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("rust3d influences"),
                contents: bytemuck::cast_slice(&influences),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let colors = has_colors(geometry).then(|| {
            let color = |i| geometry.colors().get(i).copied().unwrap_or(Color::WHITE);
            let amount = |i| geometry.tint_mask().get(i).copied().unwrap_or(0.0);
            let colors: Vec<[f32; 4]> = (0..geometry.positions().len())
                .map(|i| (color(i), amount(i)))
                .map(|(c, amount)| [c.r, c.g, c.b, amount])
                .collect();
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("rust3d vertex colours"),
                contents: bytemuck::cast_slice(&colors),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let source = Arc::downgrade(geometry.as_arc());
        Self { source, vertices, influences, colors, light_uvs: None, triangles: None, lines: None }
    }

    fn prepare(&mut self, device: &wgpu::Device, geometry: &Geometry, pipeline: PipelineKey) {
        let upload = |indices: &[u32]| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("rust3d indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            (buffer, indices.len() as u32)
        };
        if pipeline.light_map {
            self.light_uvs.get_or_insert_with(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rust3d light map coordinates"),
                    contents: bytemuck::cast_slice(geometry.light_uvs()),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
        }
        if pipeline.lines {
            self.lines.get_or_insert_with(|| upload(edges(geometry.indices()).as_flattened()));
        } else {
            self.triangles.get_or_insert_with(|| upload(geometry.indices()));
        }
    }
}

/// Four 16-bit integers and four floats.
fn pack_influences(influences: &Influences) -> [u32; 6] {
    let [a, b, c, d] = influences.joints;
    let [ab, cd] = [[a, b], [c, d]].map(bytemuck::cast::<[u16; 2], u32>);
    let [w0, w1, w2, w3] = influences.weights.map(f32::to_bits);
    [ab, cd, w0, w1, w2, w3]
}

/// Every edge of every triangle once.
fn edges(indices: &[u32]) -> Vec<[u32; 2]> {
    let mut seen = HashSet::new();
    let triangles = indices.as_chunks::<3>().0.iter();
    triangles
        .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
        .map(|[a, b]| [a.min(b), a.max(b)])
        .filter(|&edge| seen.insert(edge))
        .collect()
}

/// Fixed-function state that varies between draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PipelineKey {
    lines: bool,
    transparent: bool,
    /// Adds its colour to what is there.
    additive: bool,
    /// Hides what is drawn behind it later.
    depth_write: bool,
    double_sided: bool,
    /// The transform mirrors, which reverses the winding.
    mirrored: bool,
    /// There are textures other than of colour and light.
    detailed: bool,
    /// Most of the light comes from a texture.
    light_map: bool,
    /// There is a height map.
    relief: bool,
    /// Joints move the vertices.
    posed: bool,
    /// See `has_colors`.
    colors: bool,
    /// Planes cut off parts of it.
    clipped: bool,
    /// Also draws light, for bloom and lenses.
    bloom: bool,
    /// Light from all around is dimmed by [`Occlusion`].
    occlusion: bool,
    /// Point lights cast shadows.
    lamp_shadows: bool,
    /// There are hemisphere lights.
    hemisphere: bool,
    /// There is fog, and the material takes part.
    fog: bool,
}

/// What varies between the pipelines that draw only depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ShadowKey {
    /// The material has holes.
    cutout: bool,
    /// Planes cut off parts of it.
    clipped: bool,
    posed: bool,
    /// Draws what the camera sees instead of a shadow, and which sides of triangles it sees:
    /// whether both, and whether they are mirrored.
    seen: Option<(bool, bool)>,
}

impl PipelineKey {
    /// Whether it needs what `vertex_extra` in the shader does.
    fn is_extra(self) -> bool {
        self.colors || self.clipped
    }

    /// Whether it belongs in the depth of what the camera sees.
    fn is_seen(self) -> bool {
        self.is_solid() && self.depth_write
    }

    fn is_solid(self) -> bool {
        !self.lines && !self.transparent
    }
}

/// Positions, normals and texture coordinates, interleaved.
const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'_> = wgpu::VertexBufferLayout {
    array_stride: 32,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
};

/// Joints and weights; see `pack_influences`.
const INFLUENCE_LAYOUT: wgpu::VertexBufferLayout<'_> = wgpu::VertexBufferLayout {
    array_stride: 24,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![3 => Uint16x4, 4 => Float32x4],
};

/// Coordinates in a light map.
const LIGHT_LAYOUT: wgpu::VertexBufferLayout<'_> = wgpu::VertexBufferLayout {
    array_stride: 8,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![5 => Float32x2],
};

fn vertex_buffers(posed: bool, light_map: bool) -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let mut buffers = vec![Some(VERTEX_LAYOUT)];
    buffers.extend(posed.then_some(Some(INFLUENCE_LAYOUT)));
    buffers.extend(light_map.then_some(Some(LIGHT_LAYOUT)));
    buffers
}

/// Colours of vertices, and how much of the mesh's tint they take.
const COLOR_LAYOUT: wgpu::VertexBufferLayout<'_> = wgpu::VertexBufferLayout {
    array_stride: 16,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![6 => Float32x4],
};

/// For `vertex_extra`, which always has all buffers. What a mesh lacks is the same for all of
/// its vertices.
fn extra_vertex_buffers(key: PipelineKey) -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let others =
        [(key.posed, INFLUENCE_LAYOUT), (key.light_map, LIGHT_LAYOUT), (key.colors, COLOR_LAYOUT)];
    let mut buffers = vec![Some(VERTEX_LAYOUT)];
    buffers.extend(others.into_iter().map(|(has, layout)| Some(or_stand_in(has, layout))));
    buffers
}

/// The layout for what a mesh has, or of what stands in for it.
fn or_stand_in(
    has: bool,
    layout: wgpu::VertexBufferLayout<'static>,
) -> wgpu::VertexBufferLayout<'static> {
    let step_mode = wgpu::VertexStepMode::Instance;
    if has { layout } else { wgpu::VertexBufferLayout { step_mode, ..layout } }
}

#[derive(Debug)]
struct Pipelines {
    shader: wgpu::ShaderModule,
    frame_layout: wgpu::BindGroupLayout,
    object_layout: wgpu::BindGroupLayout,
    surroundings_layout: wgpu::BindGroupLayout,
    /// For shadows, without and with the material's textures.
    shadow_layouts: [wgpu::PipelineLayout; 2],
    shadows: HashMap<ShadowKey, wgpu::RenderPipeline>,
    /// What clears one of several views, by whether it also draws light.
    backgrounds: HashMap<bool, wgpu::RenderPipeline>,
    /// What adds the light of lamps in fog, by whether it also draws light and whether lamps cast
    /// shadows.
    lit_fog: HashMap<(bool, bool), wgpu::RenderPipeline>,
    layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    quality: Quality,
    cache: HashMap<PipelineKey, wgpu::RenderPipeline>,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        texture_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        quality: Quality,
    ) -> Self {
        let bind_group_layout = |floats: usize, texture: Option<wgpu::BindGroupLayoutEntry>| {
            let mut entries = vec![wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new((floats * size_of::<f32>()) as u64),
                },
                count: None,
            }];
            entries.extend(texture);
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rust3d uniforms"),
                entries: &entries,
            })
        };
        let frame_layout = bind_group_layout(FRAME_FLOATS, None);
        let joints = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let object_layout = bind_group_layout(OBJECTS_FLOATS, Some(joints));
        let numbers = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let surroundings_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rust3d surroundings"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::Cube,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    // The shadow map again. In WebGL, a texture that is compared with
                    // cannot also be read.
                    numbers(4),
                    // Occlusion, and the depth that belongs to it.
                    numbers(5),
                    numbers(6),
                    // The shadow map of point lights, in the same two ways.
                    wgpu::BindGroupLayoutEntry {
                        binding: 7,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    numbers(8),
                    wgpu::BindGroupLayoutEntry {
                        binding: 9,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                        count: None,
                    },
                ],
            });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rust3d"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&object_layout),
                Some(&surroundings_layout),
                Some(texture_layout),
            ],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let (frame, object) = (Some(&frame_layout), Some(&object_layout));
        // Without the shadow map, which these draw to.
        let shadow_layouts = [&[frame, object][..], &[frame, object, None, Some(texture_layout)]];
        let shadow_layouts = shadow_layouts.map(|bind_group_layouts| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d shadows"),
                bind_group_layouts,
                immediate_size: 0,
            })
        });
        Self {
            shader,
            frame_layout,
            object_layout,
            surroundings_layout,
            shadow_layouts,
            shadows: HashMap::new(),
            backgrounds: HashMap::new(),
            lit_fog: HashMap::new(),
            layout,
            format,
            quality,
            cache: HashMap::new(),
        }
    }

    fn prepare_shadow(&mut self, device: &wgpu::Device, key: ShadowKey) {
        let layout = &self.shadow_layouts[usize::from(key.cutout)];
        let shader = &self.shader;
        self.shadows.entry(key).or_insert_with(|| shadow_pipeline(device, shader, layout, key));
    }

    fn prepare_background(&mut self, device: &wgpu::Device, bloom: bool) {
        let Self { shader, frame_layout, format, quality, backgrounds, .. } = self;
        backgrounds.entry(bloom).or_insert_with(|| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d background"),
                bind_group_layouts: &[Some(frame_layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d background"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vertex_background"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    // Also clears what an earlier view left there.
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: quality.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(match bloom {
                        true => "fragment_background_with_light",
                        false => "fragment_background",
                    }),
                    compilation_options: Default::default(),
                    targets: &[*format, film::LIGHT_FORMAT].map(|format| Some(format.into()))
                        [..if bloom { 2 } else { 1 }],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    fn prepare_lit_fog(&mut self, device: &wgpu::Device, key: (bool, bool)) {
        let Self { shader, frame_layout, surroundings_layout, format, quality, lit_fog, .. } = self;
        let (with_light, lamp_shadows) = key;
        lit_fog.entry(key).or_insert_with(|| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rust3d lit fog"),
                bind_group_layouts: &[Some(frame_layout), None, Some(surroundings_layout)],
                immediate_size: 0,
            });
            // On the screen, things get no brighter than white, so the alpha that this pass writes
            // is how much of them to take away first: none for light. WebGL needs the same blending
            // for both.
            let add = |src_factor, dst_factor| wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            let blend = wgpu::BlendState {
                color: add(wgpu::BlendFactor::One, wgpu::BlendFactor::OneMinusSrcAlpha),
                alpha: add(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One),
            };
            let targets = [*format, film::LIGHT_FORMAT].map(|format| {
                let write_mask = wgpu::ColorWrites::ALL;
                Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask })
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d lit fog"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vertex_background"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: quality.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(match with_light {
                        true => "fragment_light_in_fog",
                        false => "fragment_light_in_fog_without_light",
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[
                            ("FOG_SAMPLES", f64::from(quality.fog_samples)),
                            ("LAMP_SHADOWS", f64::from(u8::from(lamp_shadows))),
                        ],
                        ..Default::default()
                    },
                    targets: &targets[..if with_light { 2 } else { 1 }],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    fn prepare(&mut self, device: &wgpu::Device, key: PipelineKey) {
        let Self { shader, layout, format, quality, cache, .. } = self;
        cache.entry(key).or_insert_with(|| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rust3d mesh"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(match (key.posed, key.light_map) {
                        _ if key.is_extra() => "vertex_extra",
                        (false, false) => "vertex",
                        (true, false) => "vertex_posed",
                        (false, true) => "vertex_light_map",
                        (true, true) => "vertex_posed_light_map",
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[
                            ("POSED", f64::from(u8::from(key.posed))),
                            ("CLIPPED", f64::from(u8::from(key.clipped))),
                        ],
                        ..Default::default()
                    },
                    buffers: &match key.is_extra() {
                        true => extra_vertex_buffers(key),
                        false => vertex_buffers(key.posed, key.light_map),
                    },
                },
                primitive: wgpu::PrimitiveState {
                    topology: if key.lines {
                        wgpu::PrimitiveTopology::LineList
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    ..faces(key.double_sided || key.lines, key.mirrored)
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(key.depth_write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: quality.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(match (key.light_map, key.bloom) {
                        (_, false) if key.is_extra() => "fragment_extra",
                        (_, true) if key.is_extra() => "fragment_extra_with_light",
                        (false, false) => "fragment",
                        (true, false) => "fragment_light_map",
                        (false, true) => "fragment_with_light",
                        (true, true) => "fragment_light_map_with_light",
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[
                            ("DETAILED", f64::from(u8::from(key.detailed))),
                            ("SHADOW_SAMPLES", f64::from(quality.shadow_samples)),
                            ("RELIEF", f64::from(u8::from(key.relief))),
                            ("RELIEF_SAMPLES", f64::from(quality.relief_samples)),
                            ("OCCLUSION", f64::from(u8::from(key.occlusion))),
                            ("LAMP_SHADOWS", f64::from(u8::from(key.lamp_shadows))),
                            ("HEMISPHERE", f64::from(u8::from(key.hemisphere))),
                            ("FOG", f64::from(u8::from(key.fog))),
                            ("ADDITIVE", f64::from(u8::from(key.additive))),
                            ("CLIPPED", f64::from(u8::from(key.clipped))),
                            ("LIGHT_MAP", f64::from(u8::from(key.light_map))),
                        ],
                        ..Default::default()
                    },
                    targets: &[*format, film::LIGHT_FORMAT].map(|format| {
                        Some(wgpu::ColorTargetState {
                            format,
                            blend: match key.additive {
                                true => Some(ADDITIVE_BLENDING),
                                false => {
                                    key.transparent.then_some(wgpu::BlendState::ALPHA_BLENDING)
                                }
                            },
                            write_mask: wgpu::ColorWrites::ALL,
                        })
                    })[..if key.bloom { 2 } else { 1 }],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
    }
}

/// Adds colour, as much as it is opaque, and leaves the opacity of the picture alone.
const ADDITIVE_BLENDING: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::SrcAlpha,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

/// Which sides of triangles are drawn.
fn faces(both: bool, mirrored: bool) -> wgpu::PrimitiveState {
    wgpu::PrimitiveState {
        front_face: if mirrored { wgpu::FrontFace::Cw } else { wgpu::FrontFace::Ccw },
        cull_mode: (!both).then_some(wgpu::Face::Back),
        ..Default::default()
    }
}

/// Draws distances only.
fn shadow_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    key: ShadowKey,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("rust3d shadows"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(match (key.cutout, key.posed) {
                _ if key.clipped => "vertex_shadow_clipped",
                (false, false) => "vertex_shadow",
                (false, true) => "vertex_shadow_posed",
                (true, false) => "vertex_shadow_cutout",
                (true, true) => "vertex_shadow_cutout_posed",
            }),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("SEEN", f64::from(u8::from(key.seen.is_some()))),
                    ("POSED", f64::from(u8::from(key.posed))),
                ],
                ..Default::default()
            },
            buffers: &match key.clipped {
                true => vec![Some(VERTEX_LAYOUT), Some(or_stand_in(key.posed, INFLUENCE_LAYOUT))],
                false => vertex_buffers(key.posed, false),
            },
        },
        // Both sides block light, so that planes and open shapes work.
        primitive: key.seen.map_or_else(Default::default, |(both, mirrored)| faces(both, mirrored)),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            // Lookups reach up to two texels sideways. On a surface at a slant
            // to the light, the distance there differs by this much.
            bias: match key.seen {
                None => wgpu::DepthBiasState { constant: 0, slope_scale: 2.5, clamp: 0.0 },
                Some(_) => Default::default(),
            },
        }),
        multisample: Default::default(),
        fragment: (key.cutout || key.clipped).then(|| wgpu::FragmentState {
            module: shader,
            entry_point: Some(match (key.cutout, key.clipped) {
                (true, true) => "fragment_shadow_clipped_cutout",
                (false, true) => "fragment_shadow_clipped",
                (_, false) => "fragment_shadow_cutout",
            }),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// What meshes must have in common to be drawn together: pipeline, whether there are
/// holes and whether it casts shadows, address of the geometry, and textures.
type Group = (PipelineKey, [bool; 2], usize, MaterialKey);

/// One mesh in the scene.
struct Item<'a> {
    mesh: &'a Mesh,
    world: Mat4,
    first_joint: usize,
    /// Where its clip planes are, as if they were joints.
    first_plane: usize,
    pipeline: PipelineKey,
    textures: MaterialKey,
    /// Number of its `Group`, in order of appearance.
    group: usize,
    casts_shadow: bool,
    bounds: Aabb,
    centre: Vec3,
    /// A bit for each view that hides it.
    hidden: u32,
}

/// Meshes to draw together.
struct Draw<'a> {
    /// One of them.
    mesh: &'a Mesh,
    pipeline: PipelineKey,
    textures: MaterialKey,
    casts_shadow: bool,
    /// Where all of them are.
    bounds: Aabb,
    /// Index of the first into `FrameData::objects`, in strides.
    first: usize,
    /// All of them, for shadows.
    count: u32,
    /// How many are in view. Those come first.
    visible: u32,
}

impl Draw<'_> {
    fn shadow_pipeline(&self) -> ShadowKey {
        let cutout = matches!(self.mesh.material.alpha_mode(), AlphaMode::Cutoff(_));
        let PipelineKey { clipped, posed, .. } = self.pipeline;
        ShadowKey { cutout, clipped, posed, seen: None }
    }

    /// To draw its depth as the camera sees it.
    fn depth_pipeline(&self) -> ShadowKey {
        let seen = Some((self.pipeline.double_sided, self.pipeline.mirrored));
        ShadowKey { seen, ..self.shadow_pipeline() }
    }
}

/// What to do to the picture beyond drawing the scene.
#[derive(Clone, Copy, Default)]
struct Effects<'a> {
    /// Bloom, vignette and grain.
    look: Option<&'a Look>,
    /// Of the camera, for occlusion and the lens.
    projection: Mat4,
    occlusion_radius: Option<f32>,
    /// Blurs what is out of focus.
    lens: Option<Lens>,
    /// Which picture of a photo this is. Only the last one goes to the output.
    exposure: Option<Exposure>,
}

/// Whether views cover parts of the output, instead of one all of it.
fn is_split(views: &[View<'_>]) -> bool {
    views.len() != 1 || views[0].viewport.is_some()
}

fn opaque(color: Color) -> wgpu::Color {
    wgpu::Color { r: color.r.into(), g: color.g.into(), b: color.b.into(), a: 1.0 }
}

/// To draw the depth of what the camera sees to, and read it.
fn depth_target(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("rust3d depth"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A light of the scene, for all views.
#[derive(Clone, Copy)]
struct SceneLight {
    object: ObjectId,
    light: Light,
    world: Mat4,
    /// A bit for each view that hides it.
    hidden: u32,
    /// Whether the shadow map of directional lights is this one's.
    has_map: bool,
    /// Its row in the shadow map of point lights, from 1, or 0 if it has none.
    lamp_row: usize,
}

impl SceneLight {
    /// As `Light::position` in the shader.
    fn position(&self) -> Vec4 {
        match self.light {
            Light::Point(_) | Light::Spot(_) => self.world.w_axis.truncate().extend(1.0),
            // The light travels along -Z, so +Z leads back to it.
            _ => self.world.transform_vector3(Vec3::Z).normalize_or_zero().extend(0.0),
        }
    }

    /// The radius of a point light or spotlight that casts shadows.
    fn lamp_radius(&self) -> Option<f32> {
        match self.light {
            Light::Point(l) if l.cast_shadow => Some(l.radius.max(0.0)),
            Light::Spot(l) if l.cast_shadow => Some(l.radius.max(0.0)),
            _ => None,
        }
    }

    /// The way a spotlight shines, and the angle from there to its edge in radians.
    fn cone(&self) -> Option<(Vec3, f32)> {
        let Light::Spot(l) = self.light else { return None };
        let forward = self.world.transform_vector3(Vec3::NEG_Z).normalize_or_zero();
        Some((forward, l.angle.clamp(0.0, 90.0).to_radians()))
    }

    /// As `Light::cone` in the shader.
    fn packed_cone(&self) -> Vec4 {
        let (Light::Spot(l), Some((forward, angle))) = (self.light, self.cone()) else {
            return Vec4::W;
        };
        let edge = angle.cos();
        let full = (angle * (1.0 - l.penumbra.clamp(0.0, 1.0))).cos();
        // Even a sharp edge needs some width.
        let steepness = 1.0 / (full - edge).max(1e-4);
        (forward * steepness).extend(-edge * steepness)
    }
}

/// A mesh as one view has it.
struct Placed<'b, 'a> {
    item: &'b Item<'a>,
    /// It may be in view. If not, its shadow still may.
    visible: bool,
    /// Distance in front of the camera.
    depth: f32,
}

/// What is different for each view.
struct ViewData<'a> {
    uniforms: Vec<f32>,
    draws: Vec<Draw<'a>>,
    background: Color,
    viewport: Option<Viewport>,
    environment_intensity: Option<f32>,
}

/// Everything the GPU needs to know about a frame.
struct FrameData<'a> {
    /// At least one. The draws of the first are also those for shadows.
    views: Vec<ViewData<'a>>,
    objects: Vec<f32>,
    /// The matrices of all joints.
    joints: Vec<f32>,
    /// To the clip space of the directional light's shadow map, if there is one.
    sun_shadow: Option<Mat4>,
    /// To the clip space of each part of the lamps' shadow map: six for each light.
    /// Nothing for directions in which a spotlight does not shine.
    lamp_faces: Vec<Option<Mat4>>,
    /// Whether light from all around is dimmed by [`Occlusion`].
    occlusion: bool,
    /// Whether it would be, if there were only one view.
    lacks_occlusion: bool,
    /// The same for fog that lamps light up.
    lit_fog: bool,
    lacks_lit_fog: bool,
}

impl<'a> FrameData<'a> {
    fn collect(
        scene: &'a Scene,
        views: &[View<'_>],
        max_texture_size: u32,
        quality: &Quality,
        with_light: bool,
    ) -> Result<Self, RenderError> {
        if !(1..=MAX_VIEWS).contains(&views.len()) {
            return Err(RenderError::Views { count: views.len(), max: MAX_VIEWS });
        }
        let mut lights: Vec<SceneLight> = Vec::new();
        let mut groups: HashMap<Group, usize> = HashMap::new();
        let mut joints: Vec<f32> = Vec::new();
        let mut items = Vec::new();
        let mut casters = Vec::new();
        let hides: Vec<HashSet<ObjectId>> =
            views.iter().map(|view| view.hidden.iter().copied().collect()).collect();
        // For each view, the depth of the hidden object that the walk is at or below.
        let mut hidden_from = vec![None; views.len()];
        for visit in scene.traverse() {
            // A bit for each view.
            let mut hidden = 0_u32;
            for (i, (hides, from)) in hides.iter().zip(&mut hidden_from).enumerate() {
                if from.is_some_and(|depth| visit.depth <= depth) {
                    *from = None;
                }
                if from.is_none() && hides.contains(&visit.id) {
                    *from = Some(visit.depth);
                }
                hidden |= u32::from(from.is_some()) << i;
            }
            if !visit.visible {
                continue;
            }
            if !visit.world.is_finite() {
                return Err(RenderError::Transform { name: visit.object.name.clone() });
            }
            match &visit.object.kind {
                ObjectKind::Light(light) => lights.push(SceneLight {
                    object: visit.id,
                    light: *light,
                    world: visit.world,
                    hidden,
                    has_map: matches!(light, Light::Directional(l) if l.cast_shadow),
                    lamp_row: 0,
                }),
                ObjectKind::Mesh(mesh) => {
                    for (_, map) in mesh.material.maps() {
                        let (width, height) = (map.data().width(), map.data().height());
                        if width.max(height) > max_texture_size {
                            let (name, max) = (visit.object.name.clone(), max_texture_size);
                            return Err(RenderError::TextureSize { name, width, height, max });
                        }
                    }
                    let pose = scene.joint_matrices(mesh);
                    let first_joint = joints.len() / JOINT_FLOATS;
                    let (bounds, mirrored) = match &pose {
                        Some(pose) => {
                            if !pose.iter().all(Mat4::is_finite) {
                                let name = visit.object.name.clone();
                                return Err(RenderError::Transform { name });
                            }
                            let rows = pose.iter().map(Mat4::transpose);
                            joints.extend(
                                rows.flat_map(|m| {
                                    [m.x_axis, m.y_axis, m.z_axis].map(|row| row.to_array())
                                })
                                .flatten(),
                            );
                            (mesh.geometry.posed_bounds(pose), pose[0].determinant() < 0.0)
                        }
                        None => (
                            mesh.geometry.bounds().transformed(visit.world),
                            visit.world.determinant() < 0.0,
                        ),
                    };
                    let planes = &mesh.clip_planes;
                    if planes.len() > ClipPlane::MAX {
                        let (name, count) = (visit.object.name.clone(), planes.len());
                        return Err(RenderError::TooManyClipPlanes {
                            name,
                            count,
                            max: ClipPlane::MAX,
                        });
                    }
                    if planes.iter().any(|plane| plane.hides(&bounds)) {
                        continue;
                    }
                    let first_plane = joints.len() / JOINT_FLOATS;
                    if !planes.is_empty() {
                        // Those that are missing cut off nothing.
                        let nothing = ClipPlane::new(Vec3::ZERO, 1.0);
                        for i in 0..ClipPlane::MAX {
                            let plane = planes.get(i).unwrap_or(&nothing);
                            joints.extend(plane.normal.extend(plane.constant).to_array());
                        }
                        joints.resize(joints.len().next_multiple_of(JOINT_FLOATS), 0.0);
                    }
                    let centre = (bounds.min + bounds.max) * 0.5;
                    let pipeline = PipelineKey {
                        lines: mesh.material.is_wireframe(),
                        transparent: mesh.material.is_transparent(),
                        additive: mesh.material.alpha_mode() == AlphaMode::Add,
                        depth_write: mesh.material.writes_depth(),
                        double_sided: mesh.material.is_double_sided(),
                        mirrored,
                        detailed: mesh
                            .material
                            .maps()
                            .any(|(slot, _)| !matches!(slot, MapSlot::Color | MapSlot::Light)),
                        light_map: mesh.material.map(MapSlot::Light).is_some(),
                        relief: mesh.material.map(MapSlot::Height).is_some(),
                        posed: pose.is_some(),
                        colors: has_colors(&mesh.geometry),
                        clipped: !planes.is_empty(),
                        bloom: with_light,
                        occlusion: false,
                        lamp_shadows: false,
                        hemisphere: false,
                        fog: mesh.material.has_fog(),
                    };
                    let casts_shadow = pipeline.is_solid() && mesh.cast_shadow;
                    if casts_shadow {
                        casters.push(bounds);
                    }
                    let cutout = matches!(mesh.material.alpha_mode(), AlphaMode::Cutoff(_));
                    let textures = material_key(&mesh.material);
                    let group =
                        (pipeline, [cutout, casts_shadow], address(&mesh.geometry), textures);
                    let next = groups.len();
                    items.push(Item {
                        mesh,
                        world: visit.world,
                        first_joint,
                        first_plane,
                        pipeline,
                        textures,
                        group: *groups.entry(group).or_insert(next),
                        casts_shadow,
                        bounds,
                        centre,
                        hidden,
                    });
                }
                _ => {}
            }
        }
        let max_joints = max_texture_size as usize * JOINTS_PER_ROW;
        if joints.len() / JOINT_FLOATS > max_joints {
            let count = joints.len() / JOINT_FLOATS;
            return Err(RenderError::TooManyJoints { count, max: max_joints });
        }
        let sun = |light: &Light| matches!(light, Light::Directional(l) if l.cast_shadow);
        let suns: Vec<_> = lights.iter().filter(|l| sun(&l.light)).collect();
        if suns.len() > 1 {
            return Err(RenderError::TooManyShadows { count: suns.len() });
        }
        let sun_fit = suns.first().and_then(|sun| {
            let area = match sun.light {
                Light::Directional(l) => l.shadow_area,
                _ => None,
            };
            fit_shadow(sun.position().truncate(), &casters, area, quality.shadow_size)
        });
        let count = lights.iter().filter(|l| l.lamp_radius().is_some()).count();
        if count > MAX_LAMP_SHADOWS {
            return Err(RenderError::TooManyLampShadows { count, max: MAX_LAMP_SHADOWS });
        }
        let mut lamp_faces = Vec::new();
        // How far beside a place the shader looks for soft shadows, and for a smooth edge.
        let blur = if quality.shadow_samples > 0 { 0.4f32.atan() } else { 0.02 };
        let mut lamp_uniforms: Vec<[f32; 4]> = Vec::new();
        for lamp in &mut lights {
            let Some(radius) = lamp.lamp_radius() else { continue };
            let position = lamp.position().truncate();
            if let Some(fit) = fit_lamp(position, radius, &casters, quality.lamp_shadow_size) {
                lamp_uniforms.push([fit.near, fit.far, radius, 0.0]);
                let cone = lamp.cone();
                lamp_faces.extend((0..).zip(fit.faces).map(|(i, face)| {
                    let shines = cone.is_none_or(|(way, angle)| reaches_face(i, way, angle + blur));
                    shines.then_some(face)
                }));
                lamp.lamp_row = lamp_uniforms.len();
            }
        }
        let mut frame = Self {
            views: Vec::with_capacity(views.len()),
            objects: Vec::with_capacity(items.len() * OBJECT_STRIDE),
            joints,
            sun_shadow: sun_fit.as_ref().map(|fit| fit.clip_from_world),
            lamp_faces,
            occlusion: false,
            lacks_occlusion: false,
            lit_fog: false,
            lacks_lit_fog: false,
        };
        let split = is_split(views);
        for (i, look) in views.iter().enumerate() {
            let view = frame.view(
                i,
                look,
                scene,
                quality,
                &lights,
                &items,
                sun_fit.as_ref(),
                &lamp_uniforms,
                split,
            )?;
            frame.views.push(view);
        }
        Ok(frame)
    }

    /// What only one view needs. Adds its objects to those of the frame.
    #[allow(clippy::too_many_arguments, reason = "all of it is what the views share")]
    fn view(
        &mut self,
        index: usize,
        look: &View<'_>,
        scene: &Scene,
        quality: &Quality,
        scene_lights: &[SceneLight],
        items: &[Item<'a>],
        sun_fit: Option<&ShadowFit>,
        lamp_uniforms: &[[f32; 4]],
        split: bool,
    ) -> Result<ViewData<'a>, RenderError> {
        let camera = look.camera;
        let view = camera.view_matrix();
        let projection = camera.projection_matrix();
        let clip_from_world = projection * view;
        if !clip_from_world.is_finite() {
            return Err(RenderError::Camera);
        }
        let shown = |hidden: u32| hidden >> index & 1 == 0;

        let mut ambient = Vec3::ZERO;
        // How ambient light changes along x, y and z of the normal.
        let mut hemisphere = [Vec3::ZERO; 3];
        let mut lights: Vec<[f32; 12]> = Vec::new();
        let mut shadow = None;
        for source in scene_lights.iter().filter(|light| shown(light.hidden)) {
            let light = look.light_of(source.object, source.light);
            let source = SceneLight { light, ..*source };
            let (color, intensity) = light.color_and_intensity();
            let color = Vec3::new(color.r, color.g, color.b) * intensity;
            let mut lamp_row = 0;
            match light {
                Light::Ambient(_) => {
                    ambient += color;
                    continue;
                }
                Light::Hemisphere(l) => {
                    // Halfway between the colours, and half their difference up and down.
                    let ground = l.ground_color;
                    let ground = Vec3::new(ground.r, ground.g, ground.b) * intensity;
                    ambient += (color + ground) * 0.5;
                    let up = source.world.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
                    for (change, up) in hemisphere.iter_mut().zip(up.to_array()) {
                        *change += (color - ground) * 0.5 * up;
                    }
                    continue;
                }
                Light::Directional(l) if l.cast_shadow && source.has_map => {
                    shadow = sun_fit.map(|fit| (lights.len(), fit, l.angular_size));
                }
                Light::Point(_) | Light::Spot(_) if light.casts_shadow() => {
                    lamp_row = source.lamp_row;
                }
                _ => {}
            }
            let mut packed = [0.0; 12];
            packed[..4].copy_from_slice(&source.position().to_array());
            packed[4..7].copy_from_slice(&color.to_array());
            // Which row of the shadow map is this light's, from 1.
            packed[7] = f32::from(u8::from(light.is_baked())) + 2.0 * lamp_row as f32;
            packed[8..].copy_from_slice(&source.packed_cone().to_array());
            lights.push(packed);
        }
        if lights.len() > MAX_LIGHTS {
            return Err(RenderError::TooManyLights { count: lights.len(), max: MAX_LIGHTS });
        }

        // The first view also has what only casts shadows, which are the same for all.
        let casts_shadows = index == 0 && self.casts_shadows();
        let mut placed: Vec<_> = items
            .iter()
            .map(|item| Placed {
                item,
                visible: shown(item.hidden) && may_be_in_view(clip_from_world, &item.bounds),
                depth: -view.transform_point3(item.centre).z,
            })
            .filter(|p| {
                p.visible
                    || (casts_shadows && p.item.casts_shadow && self.may_shade(&p.item.bounds))
            })
            .collect();
        // Dimming light from all around makes sense only if there is any.
        let occlusion = quality.occlusion_samples > 0
            && scene.occlusion_radius > 0.0
            && (ambient != Vec3::ZERO || scene.environment.is_some());
        self.occlusion |= occlusion && !split;
        self.lacks_occlusion |= occlusion && split;
        // Opaque meshes by group, then transparent ones from back to front.
        placed.sort_by(|a, b| match (a.item.pipeline.transparent, b.item.pipeline.transparent) {
            (true, true) => b.depth.total_cmp(&a.depth),
            (false, false) => (a.item.group, !a.visible).cmp(&(b.item.group, !b.visible)),
            (a, b) => a.cmp(&b),
        });
        let fog = look.fog.unwrap_or(scene.fog);
        // Only lamps have a position, and only those with any light matter.
        let lit_fog = quality.fog_samples > 0
            && fog.is_some_and(|fog| fog.scatter > 0.0)
            && lights.iter().any(|light| light[3] > 0.5 && light[4..7] != [0.0; 3]);
        self.lit_fog |= lit_fog && !split;
        self.lacks_lit_fog |= lit_fog && split;
        let mut draws = Vec::new();
        let together = placed.chunk_by(|a, b| a.item.group == b.item.group);
        for placed in together.flat_map(|placed| placed.chunks(MAX_INSTANCES)) {
            let first = placed[0].item;
            let lit = matches!(first.mesh.material, Material::Standard(_));
            draws.push(Draw {
                mesh: first.mesh,
                pipeline: PipelineKey {
                    occlusion: self.occlusion && lit && first.pipeline.is_seen(),
                    lamp_shadows: lit && !self.lamp_faces.is_empty(),
                    hemisphere: lit && hemisphere != [Vec3::ZERO; 3],
                    fog: first.pipeline.fog && fog.is_some(),
                    ..first.pipeline
                },
                textures: first.textures,
                casts_shadow: first.casts_shadow,
                bounds: placed[1..].iter().fold(first.bounds, |all, p| all.union(&p.item.bounds)),
                first: self.objects.len() / OBJECT_STRIDE,
                count: placed.len() as u32,
                visible: placed.iter().filter(|p| p.visible).count() as u32,
            });
            for Placed { item, .. } in placed {
                push_object(
                    &mut self.objects,
                    item.world,
                    item.mesh,
                    item.first_joint,
                    item.first_plane,
                );
            }
        }

        // Perspective cameras see each point from a different direction;
        // orthographic ones see every point from the same direction.
        let eye = if projection.w_axis.w == 0.0 {
            camera.transform().position.extend(1.0)
        } else {
            (camera.transform().rotation * Vec3::Z).extend(0.0)
        };
        let mut uniforms = Vec::with_capacity(FRAME_FLOATS);
        uniforms.extend(clip_from_world.to_cols_array());
        uniforms.extend(eye.to_array());
        uniforms.extend(ambient.extend(0.0).to_array());
        let (mut shadow_counts, mut shadow_from_world) = ([-1.0, 0.0, 0.0], Mat4::IDENTITY);
        if let Some((light, fit, angular_size)) = &shadow {
            let texel = fit.extent / quality.shadow_size as f32;
            // How far a shadow's edge spreads for each unit between it and its caster.
            let spread = (angular_size.clamp(0.0, 90.0).to_radians() / 2.0).tan();
            shadow_counts = [*light as f32, texel * 2.0, spread * fit.depth / fit.extent];
            shadow_from_world = fit.clip_from_world;
        }
        uniforms.push(lights.len() as f32);
        uniforms.extend(shadow_counts);
        debug_assert_eq!(uniforms.len(), SHADOW_FROM_WORLD);
        uniforms.extend(shadow_from_world.to_cols_array());
        let tone_mapping = match scene.tone_mapping {
            ToneMapping::Neutral => 1.0,
            ToneMapping::Film => 2.0,
            _ => 0.0,
        };
        let exposure = scene.look.exposure;
        debug_assert_eq!(uniforms.len(), Self::ENVIRONMENT);
        uniforms.extend([0.0, (environment::LEVELS - 1) as f32, tone_mapping, exposure]);
        uniforms.extend([0.0; 9 * 4]);
        uniforms.extend(lights.as_flattened());
        uniforms.resize(LAMPS - 4, 0.0);
        let inverse = projection.inverse();
        let (z, w) = (inverse.z_axis, inverse.w_axis);
        uniforms.extend([z.z, w.z, z.w, w.w]);
        uniforms.extend(lamp_uniforms.as_flattened());
        uniforms.resize(LAMPS + MAX_LAMP_SHADOWS * 4, 0.0);
        uniforms.extend(hemisphere.iter().flat_map(|change| change.extend(0.0).to_array()));
        uniforms.extend(clip_from_world.inverse().to_cols_array());
        uniforms.extend(fog.map_or([0.0; 8], |fog| fog_uniforms(&fog, view)));
        let background = look.background.unwrap_or(scene.background);
        uniforms.extend([background.r, background.g, background.b, 0.0]);
        debug_assert_eq!(uniforms.len(), FRAME_FLOATS);
        Ok(ViewData {
            uniforms,
            draws,
            background,
            viewport: look.viewport,
            environment_intensity: look.environment_intensity,
        })
    }

    /// Whether views cover parts of the output, instead of one all of it.
    fn is_split(&self) -> bool {
        self.views.len() > 1 || self.views[0].viewport.is_some()
    }

    /// The draws for shadows.
    fn shadow_draws(&self) -> impl Iterator<Item = &Draw<'a>> {
        self.views[0].draws.iter().filter(|draw| draw.casts_shadow)
    }

    /// Whether the shadow of something may be in a shadow map.
    fn may_shade(&self, bounds: &Aabb) -> bool {
        !self.lamp_faces.is_empty()
            || self.sun_shadow.is_some_and(|clip| may_be_in_view(clip, bounds))
    }

    fn casts_shadows(&self) -> bool {
        self.sun_shadow.is_some() || !self.lamp_faces.is_empty()
    }

    /// Where `environment` starts in `uniforms`.
    const ENVIRONMENT: usize = 16 + 4 + 4 + 4 + 16;

    fn set_environment(&mut self, intensity: f32, soft_light: &SoftLight) {
        for view in &mut self.views {
            view.uniforms[Self::ENVIRONMENT] = view.environment_intensity.unwrap_or(intensity);
            let (rows, _) = view.uniforms[Self::ENVIRONMENT + 4..].as_chunks_mut::<4>();
            for (row, light) in rows.iter_mut().zip(soft_light) {
                *row = light.extend(0.0).to_array();
            }
        }
    }
}

/// Where `shadow_from_world` starts in `FrameData::uniforms`.
const SHADOW_FROM_WORLD: usize = 16 + 4 + 4 + 4;

/// `fog` and `fog_depth` in the shader.
fn fog_uniforms(fog: &Fog, view: Mat4) -> [f32; 8] {
    // The camera looks along -Z.
    let mut depth = -view.row(2);
    depth.w -= fog.near;
    let [x, y, z, w] = (depth / (fog.far - fog.near).max(1e-6)).to_array();
    [fog.color.r, fog.color.g, fog.color.b, fog.scatter.max(0.0), x, y, z, w]
}

/// Whether any of a box can be in the picture. When in doubt, yes.
fn may_be_in_view(clip_from_world: Mat4, bounds: &Aabb) -> bool {
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| clip_from_world.row(i));
    // A little more than the picture, because of rounding and the width of lines.
    let edge = w * 1.01;
    let planes = [edge + x, edge - x, edge + y, edge - y, z + w * 0.01, edge - z];
    !planes.iter().any(|plane| {
        // The corner that is furthest inside.
        let normal = plane.truncate();
        let inside = (normal * bounds.min).max(normal * bounds.max);
        inside.element_sum() + plane.w < 0.0
    })
}

/// Appends an `Object` for the shader, padded to the stride.
fn push_object(
    objects: &mut Vec<f32>,
    world: Mat4,
    mesh: &Mesh,
    first_joint: usize,
    first_plane: usize,
) {
    let material = &mesh.material;
    let end = objects.len() + OBJECT_STRIDE;
    let (roughness, metalness, emissive, unlit) = match material {
        Material::Standard(m) => (m.roughness, m.metalness, m.emissive, 0.0),
        _ => (1.0, 0.0, Color::BLACK, 1.0),
    };
    // Without a normal map, its white stand-in must not tilt anything.
    let normal_scale = match material {
        Material::Standard(m) if m.normal_map.is_some() => m.normal_scale,
        _ => 0.0,
    };
    let cutoff = match material.alpha_mode() {
        AlphaMode::Cutoff(cutoff) => cutoff,
        AlphaMode::Opaque => 0.0,
        _ => -1.0,
    };
    let repeat = |slot| material.map(slot).map_or([1.0; 2], |map| map.repeat);
    let color = material.color();
    objects.extend(world.to_cols_array());
    for column in normal_matrix(world) {
        objects.extend(column.extend(0.0).to_array());
    }
    objects.extend([color.r, color.g, color.b, material.opacity()]);
    objects.extend([emissive.r, emissive.g, emissive.b, unlit]);
    objects.extend([roughness, metalness]);
    objects.extend(repeat(MapSlot::Color));
    objects.extend([normal_scale, cutoff, first_joint as f32, 0.0]);
    let others =
        [MapSlot::MetallicRoughness, MapSlot::Normal, MapSlot::Occlusion, MapSlot::Emissive];
    objects.extend(others.into_iter().flat_map(repeat));
    objects.extend(repeat(MapSlot::Light));
    objects.push(match material {
        Material::Standard(m) => m.light_map_intensity,
        _ => 0.0,
    });
    objects.push(0.0);
    if let Material::Standard(m) = material {
        objects.extend(repeat(MapSlot::Height));
        // Lying below by nothing would divide by it.
        objects.extend([m.relief.max(1e-6), f32::from(u8::from(m.normal_map.is_some()))]);
    }
    objects.resize(end - 4, 0.0);
    objects.extend([mesh.tint.r, mesh.tint.g, mesh.tint.b, first_plane as f32]);
}

/// Columns of a matrix that keeps normals perpendicular to surfaces, up to
/// length. This is the cofactor matrix: the usual inverse transpose, but also
/// defined for objects flattened by a zero scale.
fn normal_matrix(world: Mat4) -> [Vec3; 3] {
    let [x, y, z] = [world.x_axis, world.y_axis, world.z_axis].map(|c| c.truncate());
    let sign = if x.dot(y.cross(z)) < 0.0 { -1.0 } else { 1.0 };
    [y.cross(z) * sign, z.cross(x) * sign, x.cross(y) * sign]
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust3d_core::math::{Mat3, Quat};

    #[test]
    fn normal_matrix_is_parallel_to_the_inverse_transpose() {
        for scale in [Vec3::new(1.0, 2.0, 3.0), Vec3::new(-1.0, 2.0, 0.5)] {
            let world =
                Mat4::from_scale_rotation_translation(scale, Quat::from_rotation_y(0.7), Vec3::ONE);
            let expected = Mat3::from_mat4(world).inverse().transpose();
            let [x, y, z] = normal_matrix(world);
            let n = Vec3::new(1.0, 2.0, 3.0);
            let actual = (x * n.x + y * n.y + z * n.z).normalize();
            assert!(actual.abs_diff_eq((expected * n).normalize(), 1e-5), "{scale}: {actual}");
        }
    }

    #[test]
    fn geometries_are_shared_and_freed_when_dropped() {
        use rust3d_core::{BasicMaterial, OrthographicCamera, PlaneGeometry};

        let mut renderer = Renderer::new(8, 8).unwrap();
        let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let mut scene = Scene::new();
        let geometry = Geometry::from(PlaneGeometry::new(1.0, 1.0));
        let a = scene.add(Mesh::new(geometry.clone(), BasicMaterial::new()));
        let b = scene.add(Mesh::new(geometry, BasicMaterial::new()));
        renderer.render(&scene, &camera).unwrap();
        assert_eq!(renderer.geometries.len(), 1);
        scene.remove(a);
        scene.remove(b);
        renderer.render(&scene, &camera).unwrap();
        assert!(renderer.geometries.is_empty());
    }

    #[test]
    fn textures_are_shared_and_freed_when_dropped() {
        use rust3d_core::{BasicMaterial, Filter, OrthographicCamera, PlaneGeometry, Texture};

        let mut renderer = Renderer::new(8, 8).unwrap();
        let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let texture = Texture::new(1, 1, vec![[255; 4]]).unwrap();
        let mut scene = Scene::new();
        for map in [texture.clone(), texture.repeat(2.0, 2.0).filter(Filter::Nearest)] {
            let material = BasicMaterial::new().color_map(map);
            scene.add(Mesh::new(PlaneGeometry::new(1.0, 1.0), material));
        }
        renderer.render(&scene, &camera).unwrap();
        assert_eq!(renderer.textures.len(), 1);
        renderer.render(&Scene::new(), &camera).unwrap();
        assert_eq!(renderer.textures.len(), 1, "still in use by the first scene");
        drop(scene);
        renderer.render(&Scene::new(), &camera).unwrap();
        assert_eq!(renderer.textures.len(), 0);
    }

    #[test]
    fn boxes_out_of_view_are_recognised() {
        use rust3d_core::{OrthographicCamera, PerspectiveCamera};

        // Sees 45 degrees to each side, from z = -1 to -10.
        let perspective = PerspectiveCamera::new(90.0, 1.0, 1.0, 10.0);
        // Sees x and y from -5 to 5.
        let orthographic = OrthographicCamera::new(10.0, 1.0, 1.0, 10.0);
        let cameras: [&dyn Camera; 2] = [&perspective, &orthographic];
        for (centre, expected) in [
            ([0.0, 0.0, -5.0], [true, true]),
            // The edge of the view cuts through these.
            ([5.5, 0.0, -5.0], [true, true]),
            ([0.0, -5.5, -5.0], [true, true]),
            // Its nearest corner is at x = 7 and z = -9, inside only one of them.
            ([8.0, 0.0, -8.0], [true, false]),
            ([-8.0, 0.0, -5.0], [false, false]),
            ([0.0, 8.0, -5.0], [false, false]),
            // Behind the camera, too close, and too far.
            ([0.0, 0.0, 5.0], [false, false]),
            ([0.0, 0.0, 1.0], [false, false]),
            ([0.0, 0.0, -12.0], [false, false]),
        ] {
            let centre = Vec3::from(centre);
            let bounds = Aabb { min: centre - 1.0, max: centre + 1.0 };
            let actual =
                cameras.map(|c| may_be_in_view(c.projection_matrix() * c.view_matrix(), &bounds));
            assert_eq!(actual, expected, "{centre}");
        }
        // One that surrounds the camera.
        let bounds = Aabb { min: Vec3::splat(-99.0), max: Vec3::splat(99.0) };
        for camera in cameras {
            assert!(may_be_in_view(camera.projection_matrix() * camera.view_matrix(), &bounds));
        }
    }

    #[test]
    fn shadow_areas_move_in_whole_texels() {
        let casters = [
            Aabb { min: Vec3::splat(-1.0), max: Vec3::splat(1.0) },
            Aabb { min: Vec3::new(500.0, 0.0, 0.0), max: Vec3::new(501.0, 300.0, 1.0) },
        ];
        let fit = |center: Vec3| {
            let area = ShadowArea { center, half_size: 8.0 };
            fit_shadow(Vec3::new(1.0, 2.0, 3.0), &casters, Some(area), 256).unwrap()
        };
        // Where a point is on the map, in texels.
        let texel = |fit: &ShadowFit| fit.clip_from_world.project_point3(Vec3::ONE) * 128.0;
        let here = fit(Vec3::ZERO);
        assert_eq!(here.extent, 16.0);
        // Only as deep as what is near.
        assert!(here.depth < 4.0, "{}", here.depth);
        for i in 1..50 {
            let moved = texel(&fit(Vec3::new(0.013, -0.007, 0.021) * i as f32)) - texel(&here);
            for step in [moved.x, moved.y] {
                assert!((step - step.round()).abs() < 1e-3, "{i}: {step}");
            }
        }
        for (center, half_size) in [(Vec3::splat(99.0), 1.0), (Vec3::ZERO, 0.0), (Vec3::NAN, 1.0)] {
            let area = ShadowArea { center, half_size };
            assert!(fit_shadow(Vec3::Z, &casters, Some(area), 256).is_none());
        }
    }

    #[test]
    fn equal_meshes_are_drawn_together() {
        use rust3d_core::{
            BasicMaterial, DirectionalLight, IntoObject, OrthographicCamera, PlaneGeometry,
        };

        let camera = OrthographicCamera::new(10.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let geometry = Geometry::from(PlaneGeometry::new(1.0, 1.0));
        let mut scene = Scene::new();
        // Every third is out of view.
        for i in 0..150 {
            let material = BasicMaterial::new().color(i);
            let x = if i % 3 == 0 { 50.0 } else { 0.0 };
            scene.add(Mesh::new(geometry.clone(), material).at(x, 0.0, 0.0));
        }
        let glass = BasicMaterial::new().opacity(0.5);
        for z in [1.0, 3.0, 2.0] {
            scene.add(Mesh::new(geometry.clone(), glass.clone()).at(0.0, 0.0, z));
        }
        let other = Geometry::from(PlaneGeometry::new(1.0, 1.0));
        scene.add(Mesh::new(other, glass).at(0.0, 0.0, 2.5));
        let draws = |scene: &Scene| -> Vec<(u32, u32)> {
            let frame =
                FrameData::collect(scene, &[View::new(&camera)], 1024, &Quality::STANDARD, false)
                    .unwrap();
            frame.views[0].draws.iter().map(|draw| (draw.visible, draw.count)).collect()
        };
        // Glass from back to front: two of a kind, another, and the third.
        assert_eq!(draws(&scene), [(64, 64), (36, 36), (2, 2), (1, 1), (1, 1)]);
        // What is out of view still casts shadows.
        scene.add(DirectionalLight::new(Color::WHITE, 1.0).cast_shadow(true));
        assert_eq!(draws(&scene), [(64, 64), (36, 64), (0, 22), (2, 2), (1, 1), (1, 1)]);
    }

    #[test]
    fn meshes_with_different_tints_are_drawn_together() {
        use rust3d_core::{BasicMaterial, IntoObject, OrthographicCamera, PlaneGeometry};

        let camera = OrthographicCamera::new(10.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let geometry = Geometry::from(PlaneGeometry::new(1.0, 1.0)).tintable(1.0);
        let mut scene = Scene::new();
        for i in 0..50 {
            scene.add(Mesh::new(geometry.clone(), BasicMaterial::new()).tint(i).at(0.0, 0.0, 0.0));
        }
        let frame =
            FrameData::collect(&scene, &[View::new(&camera)], 1024, &Quality::STANDARD, false)
                .unwrap();
        assert_eq!(frame.views[0].draws.len(), 1);
    }

    #[test]
    fn shared_edges_are_listed_once() {
        assert_eq!(edges(&[0, 1, 2, 2, 1, 3]).len(), 5);
    }

    #[test]
    fn cones_reach_the_faces_that_see_some_of_them() {
        // All faces, along x, -x, y, -y, z and -z. Straight along z, the sides start at 45
        // degrees. Halfway between x and z, they do at 0, and y and -y at 45 or more.
        let faces = |way: Vec3, angle: f32| -> Vec<usize> {
            let reached = |face: &usize| reaches_face(*face, way.normalize(), angle.to_radians());
            (0..6).filter(reached).collect()
        };
        assert_eq!(faces(Vec3::Z, 44.0), [4]);
        assert_eq!(faces(Vec3::NEG_Z, 46.0), [0, 1, 2, 3, 5]);
        assert_eq!(faces(Vec3::new(1.0, 0.0, 1.0), 5.0), [0, 4]);
        assert_eq!(faces(Vec3::Z, 90.0), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn shader_and_renderer_agree_on_limits() {
        let declaration = format!("const MAX_LIGHTS = {MAX_LIGHTS}u;");
        assert!(include_str!("shader.wgsl").contains(&declaration));
        let declaration = format!("const MAX_LAMP_SHADOWS = {MAX_LAMP_SHADOWS}u;");
        assert!(include_str!("shader.wgsl").contains(&declaration));
        let declaration = format!("const MAX_INSTANCES = {MAX_INSTANCES}u;");
        assert!(include_str!("shader.wgsl").contains(&declaration));
    }
}
