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
    /// Parallel rays, like the sun.
    Directional(DirectionalLight),
    /// Light radiating from a point.
    Point(PointLight),
}

/// Light that reaches every surface equally, whatever its orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientLight {
    /// Light colour.
    pub color: Color,
    /// Brightness multiplier.
    pub intensity: f32,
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
}

/// Light radiating from the object's position with inverse-square falloff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    /// Light colour.
    pub color: Color,
    /// Luminous intensity: the brightness at a distance of one metre.
    pub intensity: f32,
}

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
light!(DirectionalLight, Directional, cast_shadow: false);
light!(PointLight, Point);

impl DirectionalLight {
    /// Sets whether opaque meshes block this light. The shadowed volume is
    /// fitted to the scene, so there is nothing else to configure.
    #[must_use]
    pub fn cast_shadow(mut self, cast_shadow: bool) -> Self {
        self.cast_shadow = cast_shadow;
        self
    }
}

impl Light {
    /// The light's colour and intensity.
    pub fn color_and_intensity(&self) -> (Color, f32) {
        match self {
            Self::Ambient(l) => (l.color, l.intensity),
            Self::Directional(l) => (l.color, l.intensity),
            Self::Point(l) => (l.color, l.intensity),
        }
    }
}
