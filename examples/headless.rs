//! The rotating cube without a window: writes frames as PNGs.
//!
//!     cargo run --example headless -- out
//!
//! Set RUST3D_ADAPTER=software to render on the CPU.

use std::{f32::consts::TAU, fs, path::PathBuf};

use rust3d::prelude::*;

const FRAMES: u32 = 8;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "out".to_owned()));
    fs::create_dir_all(&directory)?;

    let mut scene = Scene::new();
    scene.background = Color::hex(0x101418);
    let cube = scene.add(
        Mesh::new(
            BoxGeometry::new(1.0, 1.0, 1.0),
            StandardMaterial::new().color(0x44aa88).roughness(0.5),
        )
        .rotated(30.0, 0.0, 0.0),
    );
    scene.add(AmbientLight::new(0xffffff, 0.5));
    scene.add(DirectionalLight::new(0xffffff, 3.0).at(2.0, 3.0, 4.0).looking_at(0.0, 0.0, 0.0));
    let camera = PerspectiveCamera::new(75.0, 16.0 / 9.0, 0.1, 1000.0).at(0.0, 0.0, 2.0);

    let mut renderer = Renderer::new(640, 360)?;
    println!("rendering with {}", renderer.adapter());
    for frame in 0..FRAMES {
        let path = directory.join(format!("cube-{frame}.png"));
        renderer.render_image(&scene, &camera)?.save_png(&path)?;
        println!("wrote {}", path.display());
        scene[cube].transform.rotate_y(TAU / 4.0 / FRAMES as f32);
    }
    Ok(())
}
