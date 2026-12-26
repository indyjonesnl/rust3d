//! Ten thousand rocks around a planet, and how long a frame takes.
//!
//! Rocks that share a geometry are drawn together, and those out of view not at all.
//! Nothing special is needed for that: clone the geometry and add the meshes, as
//! `scene.rs` does.
//!
//! ```console
//! cargo run --release -p rust3d-examples --example asteroids -- out/asteroids.png
//! ```

mod scene;

use std::{error::Error, time::Instant};

use rust3d::prelude::*;

const FRAMES: u32 = 100;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "out/asteroids.png".to_owned());
    let mut renderer = Renderer::new(1280, 720)?;
    println!("{}", renderer.adapter().name);

    let scene = scene::asteroids(10_000)?;
    let aspect = 1280.0 / 720.0;
    let whole = PerspectiveCamera::new(40.0, aspect, 0.1, 200.0).at(0.0, 9.0, 24.0);
    let whole = whole.looking_at(0.0, -1.0, 0.0);
    let inside = PerspectiveCamera::new(40.0, aspect, 0.1, 200.0).at(9.0, 0.4, 3.0);
    let inside = inside.looking_at(8.0, 0.0, -8.0);

    for (name, camera) in [("from inside the ring", &inside), ("everything in view", &whole)] {
        // The first frame also uploads everything.
        renderer.render_image(&scene, camera)?;
        let start = Instant::now();
        for _ in 0..FRAMES {
            renderer.render(&scene, camera)?;
        }
        // Reading the picture waits until all are finished.
        renderer.read_image()?;
        println!("{name}: {:.2} ms per frame", start.elapsed().as_secs_f32() * 1e3 / FRAMES as f32);
    }
    renderer.read_image()?.save_png(&path)?;
    println!("wrote {path}");
    Ok(())
}
