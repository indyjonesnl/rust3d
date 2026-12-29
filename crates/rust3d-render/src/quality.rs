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
}

impl Quality {
    /// For phones, browsers and large scenes.
    pub const FAST: Self = Self { samples: 4, anisotropy: 1, shadow_size: 1024 };
    /// The default.
    pub const STANDARD: Self = Self { samples: 4, anisotropy: 1, shadow_size: 2048 };
    /// For detailed models on a good GPU.
    pub const HIGH: Self = Self { samples: 4, anisotropy: 16, shadow_size: 4096 };

    /// The nearest that a device can do.
    pub(crate) fn limited(self, max_size: u32, can_anisotropy: bool) -> Self {
        Self {
            samples: self.samples,
            anisotropy: if can_anisotropy { self.anisotropy.clamp(1, 16) } else { 1 },
            shadow_size: self.shadow_size.clamp(1, max_size),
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
        let wanted = Quality { anisotropy: 99, shadow_size: 9000, ..Quality::HIGH };
        let expected = Quality { samples: 4, anisotropy: 16, shadow_size: 8192 };
        assert_eq!(wanted.limited(8192, true), expected);
        assert_eq!(wanted.limited(8192, false).anisotropy, 1);
        let nothing = Quality { anisotropy: 0, shadow_size: 0, ..Quality::FAST };
        assert_eq!(nothing.limited(8192, true), Quality { shadow_size: 1, ..Quality::FAST });
    }

    #[test]
    fn names_are_read() {
        assert_eq!("fast".parse(), Ok(Quality::FAST));
        assert_eq!("standard".parse(), Ok(Quality::default()));
        assert!("ultra".parse::<Quality>().is_err());
    }
}
