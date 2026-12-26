//! Turns an environment into what the shader looks up: reflections, blurred more
//! for rougher surfaces, and soft light. Done on the CPU, so that every driver gets
//! the same.

use std::f32::consts::PI;

use rust3d_core::{Color, Environment, math::Vec3};

/// Width of the faces of the cube map, which shows perfect mirrors.
const FACE: usize = 128;
/// Blurred versions, down to faces of 4 x 4 pixels for roughness 1.
pub(crate) const LEVELS: usize = 6;
/// Directions averaged for each pixel.
const SAMPLES: usize = 64;

/// Constants for `soft_light` in the shader: the light on a white matte surface,
/// as a polynomial in its normal.
pub(crate) type SoftLight = [Vec3; 9];

/// An environment, and smaller versions that each average 2 x 2 pixels.
struct Source(Vec<Vec<Vec3>>);

impl Source {
    fn new(environment: &Environment) -> Self {
        let vector = |c: &Color| Vec3::new(c.r, c.g, c.b);
        let mut levels = vec![environment.radiance().iter().map(vector).collect::<Vec<_>>()];
        let (mut width, mut height) = (Environment::WIDTH, Environment::HEIGHT);
        while height > 1 {
            let above = &levels[levels.len() - 1];
            let average = |i: usize| {
                let corner = i / (width / 2) * 2 * width + i % (width / 2) * 2;
                let below = corner + width;
                (above[corner] + above[corner + 1] + above[below] + above[below + 1]) * 0.25
            };
            let level = (0..width * height / 4).map(average).collect();
            levels.push(level);
            (width, height) = (width / 2, height / 2);
        }
        Self(levels)
    }

    /// The light from a direction, interpolated within the nearest level.
    fn light(&self, direction: Vec3, level: f32) -> Vec3 {
        let level = (level.round().max(0.0) as usize).min(self.0.len() - 1);
        let (width, height) = (Environment::WIDTH >> level, Environment::HEIGHT >> level);
        let across = direction.z.atan2(direction.x) / (2.0 * PI) + 0.5;
        let down = direction.y.clamp(-1.0, 1.0).acos() / PI;
        let x = across * width as f32 - 0.5;
        let y = (down * height as f32 - 0.5).clamp(0.0, height as f32 - 1.0);
        let (left, top) = (x.floor(), y as usize);
        let pixel = |dx: i32, y: usize| {
            let x = (left as i32 + dx).rem_euclid(width as i32) as usize;
            self.0[level][y.min(height - 1) * width + x]
        };
        let row = |y| pixel(0, y).lerp(pixel(1, y), x - left);
        row(top).lerp(row(top + 1), y.fract())
    }
}

/// All faces of all levels as half floats, in the order in which wgpu wants them:
/// each face with its levels.
pub(crate) fn reflections(environment: &Environment) -> Vec<[u16; 4]> {
    let source = Source::new(environment);
    let mut pixels = Vec::new();
    for face in 0..6 {
        for level in 0..LEVELS {
            let size = FACE >> level;
            let samples = lobe(level as f32 / (LEVELS - 1) as f32);
            for i in 0..size * size {
                let centre = |i: usize| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let direction = cube_direction(face, centre(i % size), centre(i / size));
                let light = blurred(&source, direction, &samples);
                pixels.push([half(light.x), half(light.y), half(light.z), half(1.0)]);
            }
        }
    }
    pixels
}

/// The size of the cube map's faces.
pub(crate) const fn face_size() -> u32 {
    FACE as u32
}

/// The direction of a point on a face of a cube map, as graphics APIs define it.
fn cube_direction(face: usize, x: f32, y: f32) -> Vec3 {
    let direction = match face {
        0 => Vec3::new(1.0, -y, -x),
        1 => Vec3::new(-1.0, -y, x),
        2 => Vec3::new(x, 1.0, y),
        3 => Vec3::new(x, -1.0, -y),
        4 => Vec3::new(x, -y, 1.0),
        _ => Vec3::new(-x, -y, -1.0),
    };
    direction.normalize()
}

/// Where a rough mirror that faces +Z, seen from there, reflects light from. With
/// each direction come its weight and the level of the source to look at.
fn lobe(roughness: f32) -> Vec<(Vec3, f32, f32)> {
    if roughness == 0.0 {
        return vec![(Vec3::Z, 1.0, 0.0)];
    }
    let a2 = roughness.powi(4);
    let pixel = 4.0 * PI / (Environment::WIDTH * Environment::HEIGHT) as f32;
    let samples = (0..SAMPLES as u32).filter_map(|i| {
        // Hammersley points spread evenly. Halfway vectors follow the GGX distribution.
        let u = (i as f32 + 0.5) / SAMPLES as f32;
        let around = i.reverse_bits() as f32 / 2.0_f32.powi(32) * 2.0 * PI;
        let cos2 = (1.0 - u) / (1.0 + (a2 - 1.0) * u);
        let (cos, sin) = (cos2.sqrt(), (1.0 - cos2).max(0.0).sqrt());
        let half = Vec3::new(sin * around.cos(), sin * around.sin(), cos);
        let light = half * (2.0 * cos) - Vec3::Z;
        // Look at an area as large as this sample stands for.
        let d = cos2 * (a2 - 1.0) + 1.0;
        let density = a2 / (PI * d * d) / 4.0;
        let level = 0.5 * (1.0 / (SAMPLES as f32 * density * pixel)).log2() + 1.0;
        (light.z > 0.0).then_some((light, light.z, level))
    });
    samples.collect()
}

fn blurred(source: &Source, direction: Vec3, samples: &[(Vec3, f32, f32)]) -> Vec3 {
    let (right, up) = direction.any_orthonormal_pair();
    let mut sum = Vec3::ZERO;
    let mut weights = 0.0;
    for &(sample, weight, level) in samples {
        let towards = right * sample.x + up * sample.y + direction * sample.z;
        sum += source.light(towards, level) * weight;
        weights += weight;
    }
    sum / weights
}

/// Second-order spherical harmonics (Ramamoorthi and Hanrahan, 2001), with their
/// constants multiplied in.
pub(crate) fn soft_light(environment: &Environment) -> SoftLight {
    let mut sums = [Vec3::ZERO; 9];
    let mut total = 0.0;
    // Every fourth pixel is plenty for something this smooth.
    let source = Source::new(environment);
    let level = 2;
    let (width, height) = (Environment::WIDTH >> level, Environment::HEIGHT >> level);
    for y in 0..height {
        let down = (y as f32 + 0.5) / height as f32 * PI;
        for x in 0..width {
            let around = ((x as f32 + 0.5) / width as f32 - 0.5) * 2.0 * PI;
            let d = Vec3::new(around.cos() * down.sin(), down.cos(), around.sin() * down.sin());
            let light = source.0[level][y * width + x] * down.sin();
            total += down.sin();
            for (sum, value) in sums.iter_mut().zip(terms(d)) {
                *sum += light * value;
            }
        }
    }
    // The squares of the constants in the harmonics, times 4 pi for the sphere, times
    // how much a matte surface blurs each order: 1, 2/3 and 1/4.
    let scale = [1.0, 2.0, 2.0, 2.0, 15.0 / 4.0, 15.0 / 4.0, 15.0 / 4.0, 5.0 / 16.0, 15.0 / 16.0];
    let mut i = 0;
    sums.map(|sum| {
        i += 1;
        sum * scale[i - 1] / total
    })
}

/// The polynomials of the harmonics. The shader has the same.
fn terms(d: Vec3) -> [f32; 9] {
    [
        1.0,
        d.x,
        d.y,
        d.z,
        d.x * d.y,
        d.y * d.z,
        d.x * d.z,
        3.0 * d.z * d.z - 1.0,
        d.x * d.x - d.y * d.y,
    ]
}

/// The nearest half float to something that is not negative. Too large values become
/// the largest one, and those too small to matter 0.
fn half(value: f32) -> u16 {
    if value.is_nan() || value < 6.2e-5 {
        return 0;
    }
    let bits = value.min(65504.0).to_bits() + 0x1000;
    ((bits >> 13) - (112 << 10)).min(0x7bff) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightness(light: &SoftLight, normal: Vec3) -> f32 {
        light.iter().zip(terms(normal)).map(|(c, value)| c.x * value).sum()
    }

    #[test]
    fn half_floats() {
        assert_eq!(
            [0.0, 1.0, 0.5, 2.0, 65504.0, 1e9].map(half),
            [0, 0x3c00, 0x3800, 0x4000, 0x7bff, 0x7bff]
        );
        assert_eq!(half(1.0 + 1.0 / 1024.0), 0x3c01);
    }

    #[test]
    fn the_same_light_everywhere_stays_the_same() {
        let grey = Environment::from_fn(|_| Color::linear(0.5, 0.5, 0.5));
        assert!(reflections(&grey).iter().all(|p| p[0].abs_diff(half(0.5)) <= 1));
        let light = soft_light(&grey);
        for normal in [Vec3::X, Vec3::Y, Vec3::NEG_Z, Vec3::ONE.normalize()] {
            assert!((brightness(&light, normal) - 0.5).abs() < 1e-3);
        }
    }

    #[test]
    fn half_a_sky_lights_by_the_angle() {
        // A surface sees (1 + cos) / 2 of a bright upper half.
        let above = |d: Vec3| if d.y > 0.0 { Color::WHITE } else { Color::BLACK };
        let light = soft_light(&Environment::from_fn(above));
        for (normal, expected) in
            [(Vec3::Y, 1.0), (Vec3::X, 0.5), (Vec3::Z, 0.5), (Vec3::NEG_Y, 0.0)]
        {
            assert!((brightness(&light, normal) - expected).abs() < 5e-3, "{normal}");
        }
    }

    #[test]
    fn a_sixth_of_the_directions_hits_each_face() {
        for (face, axis) in
            [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z].iter().enumerate()
        {
            assert_eq!(cube_direction(face, 0.0, 0.0), *axis);
        }
    }
}
