use rust3d_core::{Camera, Color, Fog, Light, ObjectId};

/// Part of the output, in pixels from the top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    /// Distance from the left.
    pub x: u32,
    /// Distance from the top.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

impl Viewport {
    /// Creates a viewport.
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// Width divided by height, for the camera.
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }
}

/// One of several looks at a scene in the same frame: for a split screen, a map in a corner, or
/// rooms far apart that each have their own light. See
/// [`Renderer::render_views`](crate::Renderer::render_views).
///
/// Whatever is not set is as in the scene.
#[derive(Clone)]
#[must_use]
pub struct View<'a> {
    pub(crate) camera: &'a dyn Camera,
    pub(crate) viewport: Option<Viewport>,
    pub(crate) hidden: Vec<ObjectId>,
    pub(crate) background: Option<Color>,
    pub(crate) fog: Option<Option<Fog>>,
    pub(crate) lights: Vec<(ObjectId, Light)>,
    pub(crate) environment_intensity: Option<f32>,
}

impl<'a> View<'a> {
    /// What a camera sees, on the whole output.
    pub fn new(camera: &'a dyn Camera) -> Self {
        Self {
            camera,
            viewport: None,
            hidden: Vec::new(),
            background: None,
            fog: None,
            lights: Vec::new(),
            environment_intensity: None,
        }
    }

    /// Sets which part of the output it covers. Where views overlap, later ones are on top.
    /// The camera's aspect ratio is up to you; see [`Viewport::aspect`].
    pub fn viewport(mut self, viewport: Viewport) -> Self {
        self.viewport = Some(viewport);
        self
    }

    /// Leaves out objects and everything below them: meshes are not drawn, and lights are off.
    /// Shadows are shared by all views, so hidden meshes still cast them.
    pub fn hide(mut self, objects: impl IntoIterator<Item = ObjectId>) -> Self {
        self.hidden.extend(objects);
        self
    }

    /// Sets what is drawn where there are no objects.
    pub fn background(mut self, color: impl Into<Color>) -> Self {
        self.background = Some(color.into());
        self
    }

    /// Sets the fog, or with `None` that there is none.
    pub fn fog(mut self, fog: Option<Fog>) -> Self {
        self.fog = Some(fog);
        self
    }

    /// Replaces a light of the scene, which stays where it is: for another colour or intensity.
    /// It has shadows only if the light in the scene has them too, and in the same area.
    pub fn light(mut self, object: ObjectId, light: impl Into<Light>) -> Self {
        self.lights.push((object, light.into()));
        self
    }

    /// Sets the brightness of the scene's [`Environment`](rust3d_core::Environment).
    pub fn environment_intensity(mut self, intensity: f32) -> Self {
        self.environment_intensity = Some(intensity);
        self
    }

    /// The light as this view has it.
    pub(crate) fn light_of(&self, object: ObjectId, light: Light) -> Light {
        let replaced = self.lights.iter().rev().find(|(other, _)| *other == object);
        replaced.map_or(light, |(_, light)| *light)
    }
}
