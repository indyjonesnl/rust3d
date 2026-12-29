//! A camera with a real lens.

use rust3d::{
    core::math::{Mat4, Vec3},
    prelude::*,
};

use crate::noise::Random;

/// Looks through one point of a lens. Averaging many of them blurs whatever is not
/// in focus, and smooths edges on the way.
struct LensPoint {
    whole: PerspectiveCamera,
    transform: Transform,
    /// How far the picture shifts, in clip space.
    shift: (f32, f32),
}

impl Camera for LensPoint {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }

    fn projection_matrix(&self) -> Mat4 {
        let mut matrix = self.whole.projection_matrix();
        // Clip space is divided by the distance, which is -Z.
        matrix.z_axis.x -= self.shift.0;
        matrix.z_axis.y -= self.shift.1;
        matrix
    }

    fn set_aspect(&mut self, aspect: f32) {
        self.whole.aspect = aspect;
    }
}

pub struct Shot {
    pub camera: PerspectiveCamera,
    /// Radius of the opening in metres.
    pub aperture: f32,
    /// Distance at which things are sharp.
    pub focus: f32,
    pub frames: u32,
}

impl Shot {
    pub fn take(&self, renderer: &mut Renderer, scene: &Scene) -> rust3d::Result<Image> {
        let (width, height) = renderer.size();
        let linear: Vec<f32> = (0..=255u32).map(|c| Color::hex(c << 16).r).collect();
        let mut sum = vec![Vec3::ZERO; width as usize * height as usize];
        let projection = self.camera.projection_matrix();
        let turn = self.camera.transform.rotation;
        let mut random = Random::new(5);
        for frame in 0..self.frames {
            // A spiral like that of sunflower seeds fills the opening evenly.
            let radius = ((frame as f32 + 0.5) / self.frames as f32).sqrt() * self.aperture;
            let angle = frame as f32 * 2.399_963;
            let (x, y) = (radius * angle.cos(), radius * angle.sin());
            let mut transform = self.camera.transform;
            transform.position += turn * Vec3::new(x, y, 0.0);
            let shift = (
                x * projection.x_axis.x / self.focus + (random.next() - 0.5) * 2.0 / width as f32,
                y * projection.y_axis.y / self.focus + (random.next() - 0.5) * 2.0 / height as f32,
            );
            let camera = LensPoint { whole: self.camera, transform, shift };
            let image = renderer.render_image(scene, &camera)?;
            for (sum, [r, g, b, _]) in sum.iter_mut().zip(image.pixels()) {
                *sum += Vec3::new(linear[*r as usize], linear[*g as usize], linear[*b as usize]);
            }
        }
        let pixels = sum
            .iter()
            .map(|sum| {
                let c = *sum / self.frames as f32;
                let [r, g, b] = Color::linear(c.x, c.y, c.z).to_srgb8();
                [r, g, b, 255]
            })
            .collect();
        Ok(Image::from_pixels(width, height, pixels).expect("there is one colour for each pixel"))
    }
}
