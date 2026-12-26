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

/// A flat colour that ignores lights.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct BasicMaterial {
    /// Surface colour.
    pub color: Color,
    /// Image that `color` is multiplied with; see [`Material::is_transparent`].
    pub color_map: Option<Texture>,
    /// `1.0` is opaque; anything lower is alpha blended.
    pub opacity: f32,
    /// Draw triangle edges instead of filled triangles.
    pub wireframe: bool,
    /// Draw back faces too.
    pub double_sided: bool,
}

/// A physically based surface: GGX specular over Lambertian diffuse.
///
/// There are no environment maps yet, so a fully metallic surface shows only
/// the highlights of direct lights and otherwise looks black.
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
    /// Light the surface gives off by itself. Does not illuminate other objects.
    pub emissive: Color,
    /// `1.0` is opaque; anything lower is alpha blended.
    pub opacity: f32,
    /// Draw triangle edges instead of filled triangles.
    pub wireframe: bool,
    /// Draw back faces too.
    pub double_sided: bool,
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

        /// Sets the opacity; below `1.0` the surface is alpha blended.
        pub fn opacity(mut self, opacity: f32) -> Self {
            self.opacity = opacity;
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
    };
}

impl BasicMaterial {
    /// Opaque white.
    pub fn new() -> Self {
        Self {
            color: Color::WHITE,
            color_map: None,
            opacity: 1.0,
            wireframe: false,
            double_sided: false,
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
            emissive: Color::BLACK,
            opacity: 1.0,
            wireframe: false,
            double_sided: false,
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

    /// The image that the base colour is multiplied with.
    pub fn color_map(&self) -> Option<&Texture> {
        match self {
            Self::Basic(m) => m.color_map.as_ref(),
            Self::Standard(m) => m.color_map.as_ref(),
        }
    }

    /// Whether anything behind the surface can show through, because of its
    /// opacity or its texture. Such surfaces are blended and cast no shadow.
    pub fn is_transparent(&self) -> bool {
        self.opacity() < 1.0 || self.color_map().is_some_and(|map| !map.data().is_opaque())
    }

    /// The opacity, `1.0` being opaque.
    pub fn opacity(&self) -> f32 {
        match self {
            Self::Basic(m) => m.opacity,
            Self::Standard(m) => m.opacity,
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
