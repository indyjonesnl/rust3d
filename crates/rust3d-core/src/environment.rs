use std::{f32::consts::PI, fmt, sync::Arc};

use glam::Vec3;

use crate::Color;

/// Light that arrives from all around: what shiny surfaces reflect, and soft
/// light for all others. Metal looks nearly black without it.
///
/// It is not drawn behind the objects; that is [`Scene::background`](crate::Scene::background).
/// Clones are cheap and share their contents.
///
/// ```
/// use rust3d_core::{Environment, Scene};
///
/// let mut scene = Scene::new();
/// scene.environment = Some(Environment::studio().intensity(0.8));
/// ```
#[derive(Clone)]
pub struct Environment {
    radiance: Arc<[Color]>,
    /// Brightness multiplier.
    pub intensity: f32,
}

impl Environment {
    /// Width of [`radiance`](Self::radiance).
    pub const WIDTH: usize = 512;
    /// Height of [`radiance`](Self::radiance).
    pub const HEIGHT: usize = 256;

    /// An environment from a function that gives the light arriving from a
    /// direction, which is a unit vector in the world. Colours may be brighter
    /// than white.
    pub fn from_fn(light: impl Fn(Vec3) -> Color) -> Self {
        let pixels = (0..Self::HEIGHT).flat_map(|y| (0..Self::WIDTH).map(move |x| (x, y)));
        let radiance = pixels.map(|(x, y)| light(Self::direction(x, y))).collect();
        Self { radiance, intensity: 1.0 }
    }

    /// A photo studio: a grey room with a large lamp above, one at the front left,
    /// and a narrow one at the right. Suits single objects.
    pub fn studio() -> Self {
        // A rectangle that faces the origin, with soft edges.
        let lamp = |d: Vec3, towards: Vec3, half_width: f32, half_height: f32| {
            let towards = towards.normalize();
            let right = towards.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            let ahead = d.dot(towards);
            if ahead <= 0.0 {
                return 0.0;
            }
            let x = d.dot(right).abs() / ahead;
            let y = d.dot(right.cross(towards)).abs() / ahead;
            smooth(half_width * 1.1, half_width * 0.9, x)
                * smooth(half_height * 1.1, half_height * 0.9, y)
        };
        Self::from_fn(|d| {
            let room = 0.18 + 0.32 * smooth(-0.6, 0.9, d.y);
            let light = room
                + 4.0 * lamp(d, Vec3::Y, 0.7, 0.7)
                + 5.0 * lamp(d, Vec3::new(-1.0, 0.5, 1.0), 0.45, 0.6)
                + 3.0 * lamp(d, Vec3::new(1.0, 0.25, 0.2), 0.15, 0.8);
            Color::linear(light, light, light)
        })
    }

    /// Open air: from `horizon` to `sky` overhead, and `ground` below.
    pub fn sky(sky: impl Into<Color>, horizon: impl Into<Color>, ground: impl Into<Color>) -> Self {
        let (sky, horizon, ground) = (sky.into(), horizon.into(), ground.into());
        Self::from_fn(|d| {
            if d.y >= 0.0 {
                mix(horizon, sky, d.y.sqrt())
            } else {
                mix(horizon, ground, smooth(0.0, 0.1, -d.y))
            }
        })
    }

    /// Sets the brightness multiplier.
    #[must_use]
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity;
        self
    }

    /// The light from every direction, without [`intensity`](Self::intensity), as an
    /// equirectangular image: rows from straight up to straight down.
    pub fn radiance(&self) -> &Arc<[Color]> {
        &self.radiance
    }

    /// The direction of the centre of a pixel of [`radiance`](Self::radiance). As in
    /// three.js, the middle of the image is +X and +Z is to its right.
    pub fn direction(x: usize, y: usize) -> Vec3 {
        let around = ((x as f32 + 0.5) / Self::WIDTH as f32 - 0.5) * 2.0 * PI;
        let down = (y as f32 + 0.5) / Self::HEIGHT as f32 * PI;
        Vec3::new(around.cos() * down.sin(), down.cos(), around.sin() * down.sin())
    }
}

impl fmt::Debug for Environment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Environment").field("intensity", &self.intensity).finish_non_exhaustive()
    }
}

/// How brightness beyond white is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum ToneMapping {
    /// Not at all: every channel stops at its maximum, as in three.js by default.
    #[default]
    None,
    /// Compresses highlights and keeps other colours as they are, except for being
    /// slightly darker. This is Khronos' PBR Neutral. Basic materials and the
    /// background do not change.
    Neutral,
    /// As film: more contrast, and bright colours turn white. This is Stephen Hill's fit of
    /// the ACES curve. three.js calls it `ACESFilmicToneMapping`, and brightens the picture
    /// by 1/0.6 first; use [`Look::exposure`](crate::Look::exposure) for that. Basic
    /// materials and the background do not change.
    Film,
}

/// 0 before `from`, 1 after `to`, and smooth in between. `from` may be larger.
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Color::linear(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_follow_three_js() {
        let near = |x, y, expected: Vec3| {
            assert!(Environment::direction(x, y).distance(expected) < 0.02, "{x}, {y}");
        };
        near(256, 128, Vec3::X);
        near(384, 128, Vec3::Z);
        near(128, 128, Vec3::NEG_Z);
        near(0, 128, Vec3::NEG_X);
        near(100, 0, Vec3::Y);
    }

    #[test]
    fn the_sky_is_above_the_ground() {
        let sky = Environment::sky(0x0000ff, 0xffffff, 0x00ff00);
        let last = Environment::WIDTH * Environment::HEIGHT - 1;
        assert!(sky.radiance()[0].b > 0.99 && sky.radiance()[0].r < 0.01);
        assert_eq!(sky.radiance()[last], Color::hex(0x00ff00));
    }
}
