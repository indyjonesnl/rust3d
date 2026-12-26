use std::{error::Error, f32::consts::TAU};

use rust3d::prelude::*;

/// A planet with a ring of rocks that turns.
pub fn asteroids(count: usize) -> Result<Scene, Box<dyn Error>> {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x05070d);
    scene.add(DirectionalLight::new(Color::WHITE, 3.0).at(6.0, 4.0, 5.0).looking_at(0.0, 0.0, 0.0));
    scene.add(AmbientLight::new(Color::WHITE, 0.15));
    let planet = StandardMaterial::new().color(0xc98d5a).roughness(0.9);
    scene.add(Mesh::new(SphereGeometry::new(4.0).segments(64, 32), planet).named("planet"));

    let ring = scene.add(Object3D::group().named("ring"));
    let turn = Curve::linear([(0.0, Vec3::ZERO), (180.0, Vec3::Y * 360.0)])?;
    scene.animations.push(Animation::new("turn").with(ring, Channel::Angles(turn)));

    let shapes = [rock(1)?, rock(2)?, rock(3)?];
    let mut random = Random(7);
    for i in 0..count {
        let shade = 0.25 + 0.35 * random.next();
        let color = Color::linear(shade, shade * 0.9, shade * 0.8);
        let material = StandardMaterial::new().color(color).roughness(0.95);
        // More of them near the middle of the ring.
        let distance = 6.5 + 2.5 * (random.next() + random.next());
        let angle = random.next() * TAU;
        let height = (random.next() - random.next()) * 0.35;
        let size = 0.02 + 0.09 * random.next().powi(3);
        let turn = [0; 3].map(|_| random.next() * 360.0);
        let rock = Mesh::new(shapes[i % shapes.len()].clone(), material)
            .at(distance * angle.cos(), height, distance * angle.sin())
            .rotated(turn[0], turn[1], turn[2])
            .scaled(size, size, size);
        scene.add_child(ring, rock).expect("the ring is in the scene");
    }
    Ok(scene)
}

/// A sphere with dents.
fn rock(seed: u32) -> Result<Geometry, Box<dyn Error>> {
    let sphere = Geometry::from(SphereGeometry::new(1.0).segments(12, 8));
    let phase = seed as f32 * 2.1;
    let dented = sphere.positions().iter().map(|&[x, y, z]| {
        let size = 1.0
            + 0.22 * (3.0 * x + phase).sin() * (2.5 * y - phase).cos()
            + 0.15 * (4.0 * z + phase).sin();
        [x * size, y * size * 0.8, z * size]
    });
    let indices = sphere.indices().to_vec();
    Ok(BufferGeometry::new(dented.collect()).indices(indices).build()?)
}

/// A simple generator of numbers from 0 to 1, so that every run is the same.
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}
