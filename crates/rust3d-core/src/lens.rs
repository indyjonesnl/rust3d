/// The opening of a camera that light comes in through. What lies nearer or farther than the
/// focus is blurred, as in a photograph. Without one, everything is sharp.
///
/// ```
/// use rust3d_core::{Lens, Scene};
///
/// let mut scene = Scene::new();
/// // Sharp at 3 metres, through an opening of 2 centimetres.
/// scene.lens = Some(Lens::new(3.0, 0.02));
/// ```
///
/// Only perspective cameras use it. Renderers can be told to leave it out.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(deny_unknown_fields))]
pub struct Lens {
    /// How far in front of the camera things are sharp, along its view.
    pub focus: f32,
    /// How wide the opening is, in the units of the scene. Wider blurs more. In metres, that
    /// of a phone is about 0.003, and that of a portrait lens 0.03 to 0.06.
    pub aperture: f32,
}

impl Lens {
    /// A lens that is sharp at a distance, and as wide as `aperture`.
    pub const fn new(focus: f32, aperture: f32) -> Self {
        Self { focus, aperture }
    }
}
