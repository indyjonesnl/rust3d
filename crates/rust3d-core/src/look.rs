/// What a camera and film do to the picture as a whole.
///
/// ```
/// use rust3d_core::{Look, Scene, ToneMapping};
///
/// let mut scene = Scene::new();
/// scene.tone_mapping = ToneMapping::Film;
/// scene.look = Look::new().exposure(1.5).bloom(0.05).vignette(0.2);
/// ```
///
/// Bloom, vignette and grain need another pass over the picture, which only scenes that
/// use them pay for. Renderers can be told to leave them out.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(default, deny_unknown_fields))]
pub struct Look {
    /// See [`Self::exposure`].
    pub exposure: f32,
    /// See [`Self::bloom`].
    pub bloom: f32,
    /// See [`Self::vignette`].
    pub vignette: f32,
    /// See [`Self::grain`].
    pub grain: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self::new()
    }
}

impl Look {
    /// The picture as it is.
    pub const fn new() -> Self {
        Self { exposure: 1.0, bloom: 0.0, vignette: 0.0, grain: 0.0 }
    }

    /// Sets what light is multiplied with, before tone mapping. The default is 1. As with
    /// tone mapping, basic materials and the background do not change.
    #[must_use]
    pub fn exposure(mut self, exposure: f32) -> Self {
        self.exposure = exposure;
        self
    }

    /// Sets how much bright things glow, as light that a lens scatters does. This follows
    /// from how bright they really are, also beyond white: 0.05 is hardly visible on a
    /// white wall, but clear around a lamp. The default is 0.
    #[must_use]
    pub fn bloom(mut self, bloom: f32) -> Self {
        self.bloom = bloom;
        self
    }

    /// Sets how much darker the corners are than the middle, from 0 to 1. The default is 0.
    #[must_use]
    pub fn vignette(mut self, vignette: f32) -> Self {
        self.vignette = vignette;
        self
    }

    /// Sets how much pixels differ at random, as part of the way from black to white. Film
    /// has about 0.01; the default is 0. The same pixel always differs as much, so that
    /// pictures can be compared.
    #[must_use]
    pub fn grain(mut self, grain: f32) -> Self {
        self.grain = grain;
        self
    }
}
