use crate::Color;

/// Haze that hides what is far away.
///
/// ```
/// use rust3d_core::{Fog, Scene};
///
/// let mut scene = Scene::new();
/// scene.background = 0xa8e0f7.into();
/// // The same colour, so that distant things fade into the background.
/// scene.fog = Some(Fog::new(scene.background, 20.0, 80.0));
/// ```
///
/// As three.js's `Fog`: the distance is measured along the direction in which the camera looks, and
/// between `near` and `far` it sets in and ends smoothly. It covers all materials except those
/// that opt out with `fog(false)`, but not the background. Tone mapping does not change its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(deny_unknown_fields))]
pub struct Fog {
    /// Its colour, usually that of the background.
    pub color: Color,
    /// Up to this distance there is none.
    pub near: f32,
    /// From this distance on there is nothing else.
    pub far: f32,
    /// How much lamps light it up. See [`Self::scatter`].
    #[cfg_attr(feature = "json", serde(default))]
    pub scatter: f32,
}

impl Fog {
    /// Creates fog that sets in at `near` and hides everything from `far` on.
    pub fn new(color: impl Into<Color>, near: f32, far: f32) -> Self {
        Self { color: color.into(), near, far, scatter: 0.0 }
    }

    /// Lets point lights and spotlights light up the fog itself: lamps get a glow around them,
    /// headlights a beam, and what blocks a lamp that casts shadows leaves a dark shaft.
    ///
    /// This is the part of passing light that each metre of fog sends elsewhere, most of it
    /// roughly onwards, so lamps that shine towards the camera glow most. 0.01 is a haze and
    /// 0.1 is thick fog. The default is 0. This fog is equally thick everywhere, whatever
    /// `near` is.
    ///
    /// Only renderers that can draw this look at it. With `rust3d-render`, set
    /// `Quality::fog_samples`, or use anything but `Quality::FAST`.
    #[must_use]
    pub fn scatter(mut self, scatter: f32) -> Self {
        self.scatter = scatter;
        self
    }
}
