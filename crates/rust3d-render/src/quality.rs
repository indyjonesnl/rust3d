use std::str::FromStr;

/// What a picture may cost: how good it looks against how long it takes.
///
/// Start from [`FAST`](Self::FAST), [`STANDARD`](Self::STANDARD) or [`HIGH`](Self::HIGH)
/// and change what matters to you. This is about the machine that draws, so it belongs to
/// the renderer: one scene can be shown quickly on a phone and beautifully on a desktop.
/// What is turned off costs nothing.
///
/// ```
/// use rust3d_render::Quality;
///
/// // A game with a floor that stays sharp in the distance.
/// let quality = Quality { anisotropy: 4, ..Quality::FAST };
/// ```
///
/// New fields may appear, so end with `..` as above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Samples per pixel: 4 for smooth edges, or 1.
    pub samples: u32,
    /// How sharp textures stay when seen at a shallow angle, such as a floor's: from 1,
    /// which blurs them, to 16. Textures with [`Filter::Nearest`](rust3d_core::Filter) ignore this.
    pub anisotropy: u16,
    /// Width and height of the shadow map in pixels. Shadows have finer edges if it is
    /// larger. Costs nothing if no light casts shadows.
    pub shadow_size: u32,
    /// Makes shadows blurrier with distance from what casts them, as real ones are: how
    /// often to look for each pixel, up to 64. More is smoother; 16 shows some grain.
    /// With 0, all shadows have the same narrow edge. How blurry they get is up to
    /// [`DirectionalLight::angular_size`](rust3d_core::DirectionalLight::angular_size) and
    /// [`PointLight::radius`](rust3d_core::PointLight::radius()).
    pub shadow_samples: u32,
    /// Width and height in pixels of the shadow map for each of the six directions around a
    /// [point light](rust3d_core::PointLight::cast_shadow()). Spotlights use it too. Costs nothing if none casts shadows.
    pub lamp_shadow_size: u32,
    /// How often to look for each pixel of a surface with a
    /// [`height_map`](rust3d_core::StandardMaterial::height_map()), up to 128, and again for
    /// each light on it. Few leave steps where relief is deep and seen at a shallow angle.
    /// With 0 it is flat, but still lit as if it were not. Costs nothing on other surfaces.
    pub relief_samples: u32,
    /// Darkens corners and places where objects touch, where less light from all around
    /// arrives: how often to look for each pixel, up to 64 in steps of 8. How near things
    /// must be is up to [`Scene::occlusion_radius`](rust3d_core::Scene::occlusion_radius).
    /// Costs nothing with 0, or in scenes without such light. Lights and light maps have
    /// shadows of their own, so this does not change them.
    pub occlusion_samples: u32,
    /// Whether to draw the bloom, vignette and grain of a scene's
    /// [`Look`](rust3d_core::Look). Costs nothing in scenes without those.
    pub film: bool,
    /// Blurs what a scene's [`Lens`](rust3d_core::Lens) has out of focus: how often to look for
    /// each pixel, up to 128. More is smoother; 32 shows some grain where things blur a lot.
    /// Costs nothing with 0, or in scenes without a lens.
    pub lens_samples: u32,
    /// Lets lamps light up fog with [`Fog::scatter`](rust3d_core::Fog::scatter()): how often to look
    /// along the view for each pixel and lamp, up to 64. Few show grain at the edges of beams and
    /// shadows in them. Costs nothing with 0, or in scenes without such fog or lamps.
    pub fog_samples: u32,
}

impl Quality {
    /// For phones, browsers and large scenes.
    pub const FAST: Self = Self {
        samples: 4,
        anisotropy: 1,
        shadow_size: 1024,
        shadow_samples: 0,
        lamp_shadow_size: 256,
        relief_samples: 0,
        occlusion_samples: 0,
        film: false,
        lens_samples: 0,
        fog_samples: 0,
    };
    /// The default.
    pub const STANDARD: Self = Self {
        samples: 4,
        anisotropy: 1,
        shadow_size: 2048,
        shadow_samples: 0,
        lamp_shadow_size: 512,
        relief_samples: 32,
        occlusion_samples: 0,
        film: true,
        lens_samples: 32,
        fog_samples: 12,
    };
    /// For detailed models on a good GPU.
    pub const HIGH: Self = Self {
        samples: 4,
        anisotropy: 16,
        shadow_size: 4096,
        shadow_samples: 32,
        lamp_shadow_size: 1024,
        relief_samples: 64,
        occlusion_samples: 16,
        film: true,
        lens_samples: 64,
        fog_samples: 24,
    };

    /// The nearest that a device can do.
    pub(crate) fn limited(self, max_size: u32, can_anisotropy: bool, can_film: bool) -> Self {
        Self {
            samples: self.samples,
            anisotropy: if can_anisotropy { self.anisotropy.clamp(1, 16) } else { 1 },
            shadow_size: self.shadow_size.clamp(1, max_size),
            shadow_samples: self.shadow_samples.min(64),
            // Six are next to each other. Smaller ones have no room for soft edges.
            lamp_shadow_size: self.lamp_shadow_size.clamp(16, max_size / 6),
            relief_samples: self.relief_samples.min(128),
            occlusion_samples: self.occlusion_samples.min(64).next_multiple_of(8),
            film: self.film && can_film,
            lens_samples: if can_film { self.lens_samples.min(128) } else { 0 },
            fog_samples: self.fog_samples.min(64),
        }
    }
}

impl Default for Quality {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// A name was not that of a [`Quality`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown quality {0:?}: expected fast, standard or high")]
pub struct ParseQualityError(String);

impl FromStr for Quality {
    type Err = ParseQualityError;

    /// `fast`, `standard` or `high`.
    fn from_str(name: &str) -> Result<Self, ParseQualityError> {
        match name {
            "fast" => Ok(Self::FAST),
            "standard" => Ok(Self::STANDARD),
            "high" => Ok(Self::HIGH),
            _ => Err(ParseQualityError(name.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_limit_quality() {
        let wanted = Quality {
            anisotropy: 99,
            shadow_size: 9000,
            shadow_samples: 99,
            lamp_shadow_size: 2048,
            ..Quality::HIGH
        };
        let expected = Quality {
            samples: 4,
            anisotropy: 16,
            shadow_size: 8192,
            shadow_samples: 64,
            lamp_shadow_size: 1365,
            relief_samples: 64,
            occlusion_samples: 16,
            film: true,
            lens_samples: 64,
            fog_samples: 24,
        };
        assert_eq!(wanted.limited(8192, true, true), expected);
        assert_eq!(wanted.limited(8192, false, true).anisotropy, 1);
        let without = wanted.limited(8192, true, false);
        assert_eq!((without.film, without.lens_samples), (false, 0));
        let nothing = Quality { anisotropy: 0, shadow_size: 0, ..Quality::FAST };
        assert_eq!(nothing.limited(8192, true, true), Quality { shadow_size: 1, ..Quality::FAST });
    }

    #[test]
    fn names_are_read() {
        assert_eq!("fast".parse(), Ok(Quality::FAST));
        assert_eq!("standard".parse(), Ok(Quality::default()));
        assert!("ultra".parse::<Quality>().is_err());
    }
}
