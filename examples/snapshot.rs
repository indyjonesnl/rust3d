//! A spiral staircase made by code, checked with pictures and reports.
//!
//!     cargo run --example snapshot -- out/stairs
//!
//! Writes a picture and a JSON description from two sides, and prints likely
//! mistakes. Change the numbers, run it again, and look at what became of it.

use std::path::PathBuf;

use rust3d::prelude::*;

const STEPS: u16 = 22;
const RISE: f32 = 0.2;
const TURN: f32 = 20.0;

fn main() -> rust3d::Result<()> {
    let directory = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "out".to_owned()));
    let scene = staircase();
    let mut renderer = Renderer::new(1280, 720)?;

    let middle = f32::from(STEPS) * RISE / 2.0;
    for (name, x, y, z) in [("front", 1.0, 4.5, 9.5), ("above", 3.0, 10.5, 4.5)] {
        let camera = PerspectiveCamera::new(48.0, 1280.0 / 720.0, 0.1, 100.0)
            .at(x, y, z)
            .looking_at(0.0, middle, 0.0);
        let path = directory.join(name);
        let report = rust3d::snapshot(&mut renderer, &scene, &camera, &path)?;
        println!("{}.png: {} triangles", path.display(), report.totals.triangles);
        for warning in &report.warnings {
            let object = warning.object.as_deref().unwrap_or("scene");
            println!("  {object}: {} ({})", warning.message, warning.code);
        }
    }
    Ok(())
}

fn staircase() -> Scene {
    let mut scene = Scene::new();
    scene.background = Color::hex(0xc9d6df);
    let wood = StandardMaterial::new().color(0xb5793f).roughness(0.7);
    let steel = StandardMaterial::new().color(0x4a5560).roughness(0.5);

    let height = f32::from(STEPS) * RISE;
    let pole = CylinderGeometry::new(0.12, 0.12, height + 1.0);
    scene.add(Mesh::new(pole, steel.clone()).named("pole").at(0.0, (height + 1.0) / 2.0, 0.0));

    // Geometry is shared, so every step uses the same vertices.
    let tread: Geometry = BoxGeometry::new(1.5, 0.07, 0.5).into();
    let post: Geometry = CylinderGeometry::new(0.025, 0.025, 0.9).into();
    for i in 0..STEPS {
        // Turning a group around the pole takes its children along.
        let step = Object3D::group()
            .named(format!("step {}", i + 1))
            .at(0.0, f32::from(i + 1) * RISE, 0.0)
            .rotated(0.0, f32::from(i) * TURN, 0.0);
        let step = scene.add(step);
        let parts = [
            Mesh::new(tread.clone(), wood.clone()).named("tread").at(0.8, 0.0, 0.0),
            Mesh::new(post.clone(), steel.clone()).named("post").at(1.48, 0.45, 0.0),
        ];
        for part in parts {
            scene.add_child(step, part).expect("the step was just added");
        }
    }

    let floor = StandardMaterial::new().color(0x8c9a86).roughness(0.95);
    scene.add(
        Mesh::new(CylinderGeometry::new(3.0, 3.0, 0.1), floor).named("floor").at(0.0, -0.05, 0.0),
    );
    scene.add(AmbientLight::new(0xdfe9ff, 1.0));
    let sun = DirectionalLight::new(0xfff2dd, 3.0).cast_shadow(true);
    scene.add(sun.named("sun").at(4.0, 9.0, 6.0).looking_at(0.0, 0.0, 0.0));
    scene
}
