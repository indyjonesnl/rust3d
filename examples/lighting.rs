//! Roughness and metalness under three kinds of light. Writes a PNG.
//!
//!     cargo run --example lighting -- lighting.png

use rust3d::prelude::*;

fn main() -> rust3d::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "lighting.png".to_owned());

    let mut scene = Scene::new();
    scene.background = Color::hex(0x1b1f27);

    // One geometry, shared by every sphere.
    let sphere = Geometry::from(SphereGeometry::new(0.45).segments(64, 32));
    for column in 0..5u8 {
        for row in 0..2u8 {
            let material = StandardMaterial::new()
                .color(0xd98e4a)
                .roughness(0.1 + 0.2 * f32::from(column))
                .metalness(f32::from(row));
            scene.add(Mesh::new(sphere.clone(), material).at(
                f32::from(column) - 2.0,
                0.5 + f32::from(row),
                0.0,
            ));
        }
    }
    let floor = StandardMaterial::new().color(0x8899aa);
    scene.add(Mesh::new(PlaneGeometry::new(12.0, 12.0), floor).rotated(-90.0, 0.0, 0.0));

    scene.add(AmbientLight::new(0xffffff, 0.3));
    scene.add(DirectionalLight::new(0xffffff, 2.5).at(2.0, 4.0, 5.0).looking_at(0.0, 0.0, 0.0));
    scene.add(PointLight::new(0x4488ff, 20.0).at(-3.0, 1.5, 2.0));

    let camera = PerspectiveCamera::new(40.0, 16.0 / 9.0, 0.1, 100.0)
        .at(0.0, 2.2, 6.0)
        .looking_at(0.0, 0.8, 0.0);
    Renderer::new(1280, 720)?.render_image(&scene, &camera)?.save_png(&path)?;
    println!("wrote {path}");
    Ok(())
}
