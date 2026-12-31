use std::f32::consts::PI;

use crate::{Color, Texture};

/// How a mesh's surface looks.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Material {
    /// Unlit flat colour.
    Basic(BasicMaterial),
    /// Physically based metallic-roughness surface.
    Standard(StandardMaterial),
}

/// What transparency does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(rename_all = "snake_case"))]
pub enum AlphaMode {
    /// Mixes the surface with what is behind it, if it or its texture is not
    /// fully opaque.
    #[default]
    Blend,
    /// Leaves out what is less opaque than this and draws the rest solid. Best
    /// for leaves and fences: they hide each other properly and cast shadows.
    Cutoff(f32),
    /// Draws everything solid.
    Opaque,
    /// Adds the colour to what is behind it, as light does: for glows, beams and fire. Black
    /// adds nothing, and the order of such surfaces does not matter. In fog they fade away.
    Add,
}

/// What a texture is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapSlot {
    /// [`StandardMaterial::color_map`]
    Color,
    /// [`StandardMaterial::metallic_roughness_map`]
    MetallicRoughness,
    /// [`StandardMaterial::normal_map`]
    Normal,
    /// [`StandardMaterial::occlusion_map`]
    Occlusion,
    /// [`StandardMaterial::emissive_map`]
    Emissive,
    /// [`StandardMaterial::light_map`]
    Light,
    /// [`StandardMaterial::height_map`]
    Height,
}

impl MapSlot {
    /// Every slot, in the order of their values as integers.
    pub const ALL: [Self; 7] = [
        Self::Color,
        Self::MetallicRoughness,
        Self::Normal,
        Self::Occlusion,
        Self::Emissive,
        Self::Light,
        Self::Height,
    ];

    /// Whether the texture holds sRGB colours, as opposed to plain numbers.
    pub fn is_srgb(self) -> bool {
        matches!(self, Self::Color | Self::Emissive | Self::Light)
    }

    /// The name of the slot in scene files, e.g. `normal_map`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Color => "color_map",
            Self::MetallicRoughness => "metallic_roughness_map",
            Self::Normal => "normal_map",
            Self::Occlusion => "occlusion_map",
            Self::Emissive => "emissive_map",
            Self::Light => "light_map",
            Self::Height => "height_map",
        }
    }
}

/// A flat colour that ignores lights.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct BasicMaterial {
    /// Surface colour.
    pub color: Color,
    /// Image that `color` is multiplied with; see [`Material::is_transparent`].
    pub color_map: Option<Texture>,
    /// `1.0` is opaque, `0.0` invisible.
    pub opacity: f32,
    /// What transparency does.
    pub alpha_mode: AlphaMode,
    /// Draw triangle edges instead of filled triangles.
    pub wireframe: bool,
    /// Draw back faces too.
    pub double_sided: bool,
    /// Whether the scene's [`Fog`](crate::Fog) covers it.
    pub fog: bool,
    /// Whether it hides what is drawn behind it later; `None` for the usual. See
    /// [`Material::writes_depth`].
    pub depth_write: Option<bool>,
}

/// A physically based surface: GGX specular over Lambertian diffuse.
///
/// A metallic surface shows only what it reflects. Without a
/// [`Scene::environment`](crate::Scene::environment), that is just the highlights of lights,
/// and it otherwise looks black.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct StandardMaterial {
    /// Base colour.
    pub color: Color,
    /// Image that `color` is multiplied with; see [`Material::is_transparent`].
    pub color_map: Option<Texture>,
    /// `0.0` is a mirror, `1.0` is fully matte.
    pub roughness: f32,
    /// `0.0` for plastic, wood or stone; `1.0` for metal.
    pub metalness: f32,
    /// Image whose green channel `roughness` is multiplied with, and whose blue
    /// channel `metalness` is.
    pub metallic_roughness_map: Option<Texture>,
    /// Image of small bumps: red, green and blue are the direction the surface
    /// faces, to the right, up and outwards. Green is up, as in OpenGL and glTF.
    pub normal_map: Option<Texture>,
    /// How much bumps stand out.
    pub normal_scale: f32,
    /// Image whose red channel tells how much ambient light reaches the surface.
    pub occlusion_map: Option<Texture>,
    /// Light the surface gives off by itself. Does not illuminate other objects.
    pub emissive: Color,
    /// Image that `emissive` is multiplied with.
    pub emissive_map: Option<Texture>,
    /// Image of the light that arrives, worked out beforehand; see
    /// [`light_map`](Self::light_map()).
    pub light_map: Option<Texture>,
    /// Brightness of the light map's white, in the units of lights.
    pub light_map_intensity: f32,
    /// Image whose red channel is the height of the surface; see
    /// [`height_map`](Self::height_map()).
    pub height_map: Option<Texture>,
    /// How far black in the height map lies below white, in the units of the scene.
    pub relief: f32,
    /// `1.0` is opaque, `0.0` invisible.
    pub opacity: f32,
    /// What transparency does.
    pub alpha_mode: AlphaMode,
    /// Draw triangle edges instead of filled triangles.
    pub wireframe: bool,
    /// Draw back faces too.
    pub double_sided: bool,
    /// Whether the scene's [`Fog`](crate::Fog) covers it.
    pub fog: bool,
    /// Whether it hides what is drawn behind it later; `None` for the usual. See
    /// [`Material::writes_depth`].
    pub depth_write: Option<bool>,
}

macro_rules! common_setters {
    () => {
        /// Sets the colour, e.g. from `0x44aa88`.
        pub fn color(mut self, color: impl Into<Color>) -> Self {
            self.color = color.into();
            self
        }

        /// Puts an image on the surface, multiplied with the colour.
        pub fn color_map(mut self, texture: impl Into<Texture>) -> Self {
            self.color_map = Some(texture.into());
            self
        }

        /// Sets the opacity.
        pub fn opacity(mut self, opacity: f32) -> Self {
            self.opacity = opacity;
            self
        }

        /// Sets what transparency does.
        pub fn alpha_mode(mut self, mode: AlphaMode) -> Self {
            self.alpha_mode = mode;
            self
        }

        /// Draws triangle edges instead of filled triangles.
        pub fn wireframe(mut self, wireframe: bool) -> Self {
            self.wireframe = wireframe;
            self
        }

        /// Draws back faces too.
        pub fn double_sided(mut self, double_sided: bool) -> Self {
            self.double_sided = double_sided;
            self
        }

        /// Sets whether the scene's [`Fog`](crate::Fog) covers it, which is the default.
        pub fn fog(mut self, fog: bool) -> Self {
            self.fog = fog;
            self
        }

        /// Sets whether it hides what is drawn behind it later. By default opaque surfaces do
        /// and transparent ones do not. Turn it on for something transparent whose own parts
        /// should hide each other, and off for flat things that lie on others.
        pub fn depth_write(mut self, depth_write: bool) -> Self {
            self.depth_write = Some(depth_write);
            self
        }
    };
}

impl BasicMaterial {
    /// Opaque white.
    pub fn new() -> Self {
        Self {
            color: Color::WHITE,
            color_map: None,
            opacity: 1.0,
            alpha_mode: AlphaMode::Blend,
            wireframe: false,
            double_sided: false,
            fog: true,
            depth_write: None,
        }
    }

    common_setters!();
}

impl StandardMaterial {
    /// Opaque white, fully rough, non-metallic.
    pub fn new() -> Self {
        Self {
            color: Color::WHITE,
            color_map: None,
            roughness: 1.0,
            metalness: 0.0,
            metallic_roughness_map: None,
            normal_map: None,
            normal_scale: 1.0,
            occlusion_map: None,
            emissive: Color::BLACK,
            emissive_map: None,
            light_map: None,
            light_map_intensity: PI,
            height_map: None,
            relief: 0.02,
            opacity: 1.0,
            alpha_mode: AlphaMode::Blend,
            wireframe: false,
            double_sided: false,
            fog: true,
            depth_write: None,
        }
    }

    common_setters!();

    /// Sets the roughness.
    pub fn roughness(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
        self
    }

    /// Sets the metalness.
    pub fn metalness(mut self, metalness: f32) -> Self {
        self.metalness = metalness;
        self
    }

    /// Sets the emitted colour.
    pub fn emissive(mut self, emissive: impl Into<Color>) -> Self {
        self.emissive = emissive.into();
        self
    }

    /// Takes roughness from the green and metalness from the blue channel of an
    /// image. Also sets both numbers to 1, so that the image counts as it is.
    pub fn metallic_roughness_map(mut self, texture: impl Into<Texture>) -> Self {
        self.metallic_roughness_map = Some(texture.into());
        (self.roughness, self.metalness) = (1.0, 1.0);
        self
    }

    /// Adds small bumps.
    pub fn normal_map(mut self, texture: impl Into<Texture>) -> Self {
        self.normal_map = Some(texture.into());
        self
    }

    /// Sets how much bumps stand out.
    pub fn normal_scale(mut self, scale: f32) -> Self {
        self.normal_scale = scale;
        self
    }

    /// Darkens ambient light by the red channel of an image.
    pub fn occlusion_map(mut self, texture: impl Into<Texture>) -> Self {
        self.occlusion_map = Some(texture.into());
        self
    }

    /// Makes the surface glow with an image. Also sets the emitted colour to
    /// white, so that the image counts as it is.
    pub fn emissive_map(mut self, texture: impl Into<Texture>) -> Self {
        self.emissive_map = Some(texture.into());
        self.emissive = Color::WHITE;
        self
    }

    /// Uses light that was worked out beforehand, with soft shadows and light that
    /// bounces. Costs hardly any time to draw, also on phones, but is only right as
    /// long as lights and objects stay where they are.
    ///
    /// The image shows the light that falls on the surface, not the surface's own colour, and is placed
    /// by [`BufferGeometry::light_uvs`](crate::BufferGeometry::light_uvs). It replaces
    /// ambient light and the soft light of an environment, which still gives reflections.
    /// Other lights are added, unless they are marked as
    /// [`baked`](crate::DirectionalLight::baked()).
    pub fn light_map(mut self, texture: impl Into<Texture>) -> Self {
        self.light_map = Some(texture.into());
        self
    }

    /// Sets how much light the white of the light map stands for. By default that is
    /// π, which shows a surface in its own colour. A higher number makes room for light that is brighter.
    pub fn light_map_intensity(mut self, intensity: f32) -> Self {
        self.light_map_intensity = intensity;
        self
    }

    /// Gives the surface depth, as of bricks and the mortar between them: nearer parts hide
    /// others and cast shadows on them, from every light. White in the red channel is where
    /// the geometry is, and black is [`relief`](Self::relief()) below it.
    ///
    /// Without a normal map, the light on slopes follows from the heights. Heights in 8 bits
    /// have steps, so add a normal map for what is smooth. Outlines stay those of the
    /// geometry.
    pub fn height_map(mut self, texture: impl Into<Texture>) -> Self {
        self.height_map = Some(texture.into());
        self
    }

    /// Sets how far black in the height map lies below white, in the units of the scene. The
    /// default is 0.02.
    pub fn relief(mut self, depth: f32) -> Self {
        self.relief = depth;
        self
    }
}

impl Default for BasicMaterial {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for StandardMaterial {
    fn default() -> Self {
        Self::new()
    }
}

impl From<BasicMaterial> for Material {
    fn from(material: BasicMaterial) -> Self {
        Self::Basic(material)
    }
}

impl From<StandardMaterial> for Material {
    fn from(material: StandardMaterial) -> Self {
        Self::Standard(material)
    }
}

impl Material {
    /// The base colour.
    pub fn color(&self) -> Color {
        match self {
            Self::Basic(m) => m.color,
            Self::Standard(m) => m.color,
        }
    }

    /// The texture in a slot, if there is one.
    pub fn map(&self, slot: MapSlot) -> Option<&Texture> {
        match (self, slot) {
            (Self::Basic(m), MapSlot::Color) => m.color_map.as_ref(),
            (Self::Basic(_), _) => None,
            (Self::Standard(m), slot) => match slot {
                MapSlot::Color => &m.color_map,
                MapSlot::MetallicRoughness => &m.metallic_roughness_map,
                MapSlot::Normal => &m.normal_map,
                MapSlot::Occlusion => &m.occlusion_map,
                MapSlot::Emissive => &m.emissive_map,
                MapSlot::Light => &m.light_map,
                MapSlot::Height => &m.height_map,
            }
            .as_ref(),
        }
    }

    /// Every texture and what it is used for.
    pub fn maps(&self) -> impl Iterator<Item = (MapSlot, &Texture)> {
        MapSlot::ALL.into_iter().filter_map(|slot| Some((slot, self.map(slot)?)))
    }

    /// What transparency does.
    pub fn alpha_mode(&self) -> AlphaMode {
        match self {
            Self::Basic(m) => m.alpha_mode,
            Self::Standard(m) => m.alpha_mode,
        }
    }

    /// Whether anything behind the surface can show through it. Such surfaces
    /// are blended and cast no shadow.
    pub fn is_transparent(&self) -> bool {
        let map = self.map(MapSlot::Color);
        match self.alpha_mode() {
            AlphaMode::Blend => {
                self.opacity() < 1.0 || map.is_some_and(|map| !map.data().is_opaque())
            }
            AlphaMode::Add => true,
            AlphaMode::Cutoff(_) | AlphaMode::Opaque => false,
        }
    }

    /// Whether it hides what is drawn behind it later: as set with `depth_write`, or else
    /// if it is not [transparent](Self::is_transparent).
    pub fn writes_depth(&self) -> bool {
        let choice = match self {
            Self::Basic(m) => m.depth_write,
            Self::Standard(m) => m.depth_write,
        };
        choice.unwrap_or(!self.is_transparent())
    }

    /// The opacity, `1.0` being opaque.
    pub fn opacity(&self) -> f32 {
        match self {
            Self::Basic(m) => m.opacity,
            Self::Standard(m) => m.opacity,
        }
    }

    /// Whether the scene's [`Fog`](crate::Fog) covers it.
    pub fn has_fog(&self) -> bool {
        match self {
            Self::Basic(m) => m.fog,
            Self::Standard(m) => m.fog,
        }
    }

    /// Whether only triangle edges are drawn.
    pub fn is_wireframe(&self) -> bool {
        match self {
            Self::Basic(m) => m.wireframe,
            Self::Standard(m) => m.wireframe,
        }
    }

    /// Whether back faces are drawn.
    pub fn is_double_sided(&self) -> bool {
        match self {
            Self::Basic(m) => m.double_sided,
            Self::Standard(m) => m.double_sided,
        }
    }
}
