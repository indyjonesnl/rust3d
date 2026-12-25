//! Terrain made from a height function. Writes a PNG.
//!
//!     cargo run --example procedural_geometry -- terrain.png

use rust3d::prelude::*;

const CELLS: u32 = 96;
const SIZE: f32 = 12.0;

fn height(x: f32, z: f32) -> f32 {
    0.6 * (x * 0.9).sin() * (z * 0.7).cos() + 0.25 * (x * 2.3 + z * 1.7).sin()
}

fn terrain() -> rust3d::Result<Geometry> {
    let mut positions = Vec::new();
    for row in 0..=CELLS {
        for column in 0..=CELLS {
            let x = (column as f32 / CELLS as f32 - 0.5) * SIZE;
            let z = (row as f32 / CELLS as f32 - 0.5) * SIZE;
            positions.push([x, height(x, z), z]);
        }
    }
    let mut indices = Vec::new();
    for row in 0..CELLS {
        for column in 0..CELLS {
            let a = row * (CELLS + 1) + column;
            let below = a + CELLS + 1;
            // Counter-clockwise seen from above.
            indices.extend([a, below, a + 1, a + 1, below, below + 1]);
        }
    }
    // Normals are computed because none are given.
    Ok(BufferGeometry::new(positions).indices(indices).build()?)
}

fn main() -> rust3d::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "terrain.png".to_owned());

    let mut scene = Scene::new();
    scene.background = Color::hex(0x9fc4e8);
    scene.add(Mesh::new(terrain()?, StandardMaterial::new().color(0x5f8f4e)));
    let water = StandardMaterial::new().color(0x2266aa).roughness(0.2).opacity(0.7);
    scene.add(
        Mesh::new(PlaneGeometry::new(SIZE, SIZE), water)
            .rotated(-90.0, 0.0, 0.0)
            .at(0.0, -0.3, 0.0),
    );
    scene.add(AmbientLight::new(0xffffff, 0.8));
    scene.add(DirectionalLight::new(0xfff0dd, 3.0).at(5.0, 5.0, 2.0).looking_at(0.0, 0.0, 0.0));

    let camera = PerspectiveCamera::new(45.0, 16.0 / 9.0, 0.1, 100.0)
        .at(6.0, 5.0, 9.0)
        .looking_at(0.0, -0.5, 0.0);
    Renderer::new(1280, 720)?.render_image(&scene, &camera)?.save_png(&path)?;
    println!("wrote {path}");
    Ok(())
}
