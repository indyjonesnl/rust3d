//! A camera with a real lens, and the developing of what it sees.

use rust3d::{
    core::math::{Mat4, Vec3},
    prelude::*,
};

use crate::{light::parallel, noise::Random};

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
    /// How bright the scene was drawn, and how bright it should be.
    pub drawn: f32,
    pub exposure: f32,
}

impl Shot {
    pub fn take(&self, renderer: &mut Renderer, scene: &Scene) -> rust3d::Result<Image> {
        let (width, height) = renderer.size();
        let (across, down) = (width as usize, height as usize);
        let linear: Vec<f32> = (0..=255u32).map(|c| Color::hex(c << 16).r).collect();
        let mut sum = vec![Vec3::ZERO; across * down];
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
        let scale = self.exposure / self.drawn / self.frames as f32;
        sum.iter_mut().for_each(|c| *c *= scale);

        let glow = blurred(&sum, across, down, down / 60);
        let pixels = parallel(across * down, |i| {
            let x = ((i % across) as f32 + 0.5) / across as f32 - 0.5;
            let y = ((i / across) as f32 + 0.5) / down as f32 - 0.5;
            // Lenses scatter a little light, and are darker in the corners.
            let light = sum[i].lerp(glow[i], 0.045) * (1.0 - 0.55 * (x * x + y * y));
            let c = film(light);
            let mut random = Random::new(i as u64);
            let grain = (random.next() + random.next() - 1.0) * 0.010;
            let code = |c: f32| {
                let c =
                    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
                ((c + grain).clamp(0.0, 1.0) * 255.0).round() as u8
            };
            [code(c.x), code(c.y), code(c.z), 255]
        });
        Ok(Image::from_pixels(width, height, pixels).expect("there is one colour for each pixel"))
    }
}

/// Stephen Hill's fit of the ACES film curve, which rolls off highlights gently.
fn film(c: Vec3) -> Vec3 {
    let c = Vec3::new(
        c.dot(Vec3::new(0.597_19, 0.354_58, 0.048_23)),
        c.dot(Vec3::new(0.076, 0.908_34, 0.015_66)),
        c.dot(Vec3::new(0.028_4, 0.133_83, 0.837_77)),
    );
    let c = (c * (c + 0.024_578_6) - 0.000_090_537) / (c * (0.983_729 * c + 0.432_951) + 0.238_081);
    let c = Vec3::new(
        c.dot(Vec3::new(1.604_75, -0.531_08, -0.073_67)),
        c.dot(Vec3::new(-0.102_08, 1.108_13, -0.006_05)),
        c.dot(Vec3::new(-0.003_27, -0.072_76, 1.076_02)),
    );
    c.clamp(Vec3::ZERO, Vec3::ONE)
}

/// Three box blurs in a row are nearly a round one.
fn blurred(image: &[Vec3], width: usize, height: usize, radius: usize) -> Vec<Vec3> {
    let mut image = image.to_vec();
    let (mut width, mut height) = (width, height);
    for _ in 0..2 {
        for _ in 0..3 {
            let rows = parallel(height, |y| {
                let row = &image[y * width..(y + 1) * width];
                let get = |x: isize| row[x.clamp(0, width as isize - 1) as usize];
                let reach = radius as isize;
                let mut sum: Vec3 = (-reach..=reach).map(get).sum();
                let mut blurred = Vec::with_capacity(width);
                for x in 0..width as isize {
                    blurred.push(sum / (2 * reach + 1) as f32);
                    sum += get(x + reach + 1) - get(x - reach);
                }
                blurred
            });
            image = rows.concat();
        }
        // Turn it on its side, so that the second round blurs up and down.
        image = parallel(width * height, |i| image[i % height * width + i / height]);
        (width, height) = (height, width);
    }
    image
}
