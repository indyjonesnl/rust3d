use glam::Vec3;

use crate::Color;

/// A light source.
///
/// Intensities use three.js units, so values can be copied across: a
/// directional light of intensity π fully lights a white surface facing it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Light {
    /// Uniform light from everywhere.
    Ambient(AmbientLight),
    /// Light from the sky above and the ground below.
    Hemisphere(HemisphereLight),
    /// Parallel rays, like the sun.
    Directional(DirectionalLight),
    /// Light radiating from a point.
    Point(PointLight),
    /// A cone of light, as from a headlight or a torch.
    Spot(SpotLight),
}

/// Light that reaches every surface equally, whatever its orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientLight {
    /// Light colour.
    pub color: Color,
    /// Brightness multiplier.
    pub intensity: f32,
}

/// Light from the sky above and, reflected, from the ground below: soft light outdoors that
/// costs no more than ambient light.
///
/// A surface that faces up gets the colour of the sky, one that faces down that of the ground,
/// and others a mix. Up is the object's local +Y, so rotate it to change that; unlike in
/// three.js, its position does not matter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemisphereLight {
    /// Colour of the light from above.
    pub color: Color,
    /// Colour of the light from below.
    pub ground_color: Color,
    /// Brightness multiplier. As with ambient light, π shows a surface in its own colour.
    pub intensity: f32,
}

impl HemisphereLight {
    /// Creates the light from the colours of the sky and the ground.
    pub fn new(sky: impl Into<Color>, ground: impl Into<Color>, intensity: f32) -> Self {
        Self { color: sky.into(), ground_color: ground.into(), intensity }
    }
}

impl From<HemisphereLight> for Light {
    fn from(light: HemisphereLight) -> Self {
        Self::Hemisphere(light)
    }
}

/// Parallel light travelling along the object's local -Z axis.
///
/// Place it with `.at(..)` and aim it with `.looking_at(..)`; only the
/// resulting direction matters, not the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight {
    /// Light colour.
    pub color: Color,
    /// Brightness multiplier.
    pub intensity: f32,
    /// Whether opaque meshes block this light. One light per scene can do this.
    pub cast_shadow: bool,
    /// How wide the light looks from the scene, in degrees. See [`Self::angular_size`].
    pub angular_size: f32,
    /// Whether light maps contain this light already. See [`Self::baked`].
    pub baked: bool,
    /// The only place with shadows, or `None` for the whole scene. See [`Self::shadow_area`].
    pub shadow_area: Option<ShadowArea>,
}

/// Where a [`DirectionalLight`] casts shadows: a square, seen from the light, and everything in
/// front of and behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowArea {
    /// Its middle, in the coordinates of the world.
    pub center: Vec3,
    /// From the middle to each side. On the ground, it covers at least this far around.
    pub half_size: f32,
}

/// Light radiating from the object's position with inverse-square falloff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    /// Light colour.
    pub color: Color,
    /// Luminous intensity: the brightness at a distance of one metre.
    pub intensity: f32,
    /// Whether opaque meshes block this light. See [`Self::cast_shadow`].
    pub cast_shadow: bool,
    /// How large the bulb is, in metres from its centre. See [`Self::radius`].
    pub radius: f32,
    /// Whether light maps contain this light already. See [`Self::baked`].
    pub baked: bool,
}

/// A cone of light from the object's position along its local -Z axis, with inverse-square
/// falloff: headlights, torches, stage lights.
///
/// Place it with `.at(..)` and aim it with `.looking_at(..)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotLight {
    /// Light colour.
    pub color: Color,
    /// Luminous intensity: the brightness in the middle at a distance of one metre.
    pub intensity: f32,
    /// From the middle of the cone to its edge, in degrees. See [`Self::angle`].
    pub angle: f32,
    /// How much of the cone fades towards its edge. See [`Self::penumbra`].
    pub penumbra: f32,
    /// Whether opaque meshes block this light. See [`Self::cast_shadow`].
    pub cast_shadow: bool,
    /// How large the bulb is, in metres from its centre. See [`PointLight::radius`].
    pub radius: f32,
    /// Whether light maps contain this light already. See [`Self::baked`].
    pub baked: bool,
}

/// How wide the sun looks from the earth, in degrees.
pub(crate) const SUN_SIZE: f32 = 0.53;
/// How large a bulb is, in metres from its centre.
pub(crate) const BULB_RADIUS: f32 = 0.05;
/// From the middle of a spotlight to its edge, in degrees, as in three.js.
pub(crate) const SPOT_ANGLE: f32 = 60.0;

macro_rules! light {
    ($type:ident, $variant:ident $(, $field:ident: $default:expr)*) => {
        impl $type {
            /// Creates the light.
            pub fn new(color: impl Into<Color>, intensity: f32) -> Self {
                Self { color: color.into(), intensity $(, $field: $default)* }
            }
        }

        impl From<$type> for Light {
            fn from(light: $type) -> Self {
                Self::$variant(light)
            }
        }
    };
}

light!(AmbientLight, Ambient);
light!(DirectionalLight, Directional, cast_shadow: false, angular_size: SUN_SIZE, baked: false,
    shadow_area: None);
light!(PointLight, Point, cast_shadow: false, radius: BULB_RADIUS, baked: false);
light!(SpotLight, Spot, angle: SPOT_ANGLE, penumbra: 0.0, cast_shadow: false,
    radius: BULB_RADIUS, baked: false);

macro_rules! baked {
    ($type:ident) => {
        impl $type {
            /// Sets whether this light is already in the scene's
            /// [light maps](crate::StandardMaterial::light_map).
            ///
            /// Surfaces with a light map then get only their shine from it, because the
            /// map has the rest. Surfaces without one, such as things that move, are
            /// lit as usual.
            #[must_use]
            pub fn baked(mut self, baked: bool) -> Self {
                self.baked = baked;
                self
            }
        }
    };
}

baked!(DirectionalLight);
baked!(PointLight);
baked!(SpotLight);

impl DirectionalLight {
    /// Sets whether opaque meshes block this light. The shadowed volume is fitted to the scene.
    /// If that is very large, choose a [`shadow_area`](Self::shadow_area()).
    #[must_use]
    pub fn cast_shadow(mut self, cast_shadow: bool) -> Self {
        self.cast_shadow = cast_shadow;
        self
    }

    /// Limits shadows to a square around a point of the world, seen from the light: for sharp
    /// shadows near the player on a large map. Move it along with what is in view; edges of
    /// shadows do not shimmer when you do. Elsewhere, nothing is in shadow.
    ///
    /// Things outside that throw their shadow into the area still do. The map has a fixed number
    /// of texels, so shadows get twice as sharp in an area half as large.
    #[must_use]
    pub fn shadow_area(mut self, center: Vec3, half_size: f32) -> Self {
        self.shadow_area = Some(ShadowArea { center, half_size });
        self
    }

    /// Sets how wide the light looks from the scene, in degrees: from 0 to 90. The default
    /// is that of the sun, 0.53. Shadows get blurrier with distance from what casts them,
    /// and more so if the light is wider: use 5 to 20 for a lamp with a shade or a window.
    ///
    /// Only renderers that draw soft shadows look at this. With `rust3d-render`, set
    /// `Quality::shadow_samples`, or use `Quality::HIGH`.
    #[must_use]
    pub fn angular_size(mut self, degrees: f32) -> Self {
        self.angular_size = degrees;
        self
    }
}

impl PointLight {
    /// Sets whether opaque meshes block this light, in all directions. Each such light draws
    /// the scene around it up to six times, so `rust3d-render` allows four in a scene.
    ///
    /// Give what surrounds the light, such as the glass of a lamp,
    /// [`Mesh::cast_shadow(false)`](crate::Mesh::cast_shadow()), or no light gets out.
    #[must_use]
    pub fn cast_shadow(mut self, cast_shadow: bool) -> Self {
        self.cast_shadow = cast_shadow;
        self
    }

    /// Sets how large the bulb is, in metres from its centre. The default is 0.05. Shadows get
    /// blurrier with distance from what casts them, and more so if the bulb is larger. What is
    /// nearer to the light than this casts no shadow.
    ///
    /// Only renderers that draw soft shadows make them blurrier. With `rust3d-render`, set
    /// `Quality::shadow_samples`, or use `Quality::HIGH`.
    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl SpotLight {
    /// Sets the angle from the middle of the cone to its edge, in degrees up to 90. The default
    /// is 60. The cone is twice as wide.
    #[must_use]
    pub fn angle(mut self, degrees: f32) -> Self {
        self.angle = degrees;
        self
    }

    /// Sets how much of the cone fades towards its edge: 0, the default, for a sharp edge, up to
    /// 1 for light that fades from the middle on.
    #[must_use]
    pub fn penumbra(mut self, part: f32) -> Self {
        self.penumbra = part;
        self
    }

    /// Sets whether opaque meshes block this light. It counts as one of the four
    /// [point lights](PointLight::cast_shadow()) that can do so, but costs less, because the
    /// scene is drawn only in the directions in which it shines.
    #[must_use]
    pub fn cast_shadow(mut self, cast_shadow: bool) -> Self {
        self.cast_shadow = cast_shadow;
        self
    }

    /// Sets how large the bulb is, in metres from its centre, as
    /// [`PointLight::radius`](PointLight::radius()) does.
    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl Light {
    /// Whether opaque meshes block this light.
    pub fn casts_shadow(&self) -> bool {
        match self {
            Self::Ambient(_) | Self::Hemisphere(_) => false,
            Self::Directional(l) => l.cast_shadow,
            Self::Point(l) => l.cast_shadow,
            Self::Spot(l) => l.cast_shadow,
        }
    }

    /// The light's colour and intensity. Of a hemisphere light, the colour of the sky.
    pub fn color_and_intensity(&self) -> (Color, f32) {
        match self {
            Self::Ambient(l) => (l.color, l.intensity),
            Self::Hemisphere(l) => (l.color, l.intensity),
            Self::Directional(l) => (l.color, l.intensity),
            Self::Point(l) => (l.color, l.intensity),
            Self::Spot(l) => (l.color, l.intensity),
        }
    }

    /// Whether light maps contain this light already.
    pub fn is_baked(&self) -> bool {
        match self {
            // Light maps replace ambient light altogether.
            Self::Ambient(_) | Self::Hemisphere(_) => false,
            Self::Directional(l) => l.baked,
            Self::Point(l) => l.baked,
            Self::Spot(l) => l.baked,
        }
    }
}
