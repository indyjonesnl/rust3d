//! Fruit in the light of a window: how close to a photograph rust3d gets.
//!
//! ```console
//! cargo run --release -p rust3d-examples --example still_life -- out/still_life.png
//! cargo run --release -p rust3d-examples --example still_life -- --view
//! ```
//!
//! There are no files: shapes and textures are made by code. rust3d can use light maps but
//! not make them, and has no depth of field, so this example brings those along:
//!
//! - `light.rs` follows light through the room and `bake.rs` makes light maps of it.
//! - rust3d draws those, with reflections of the room and glints of the sun.
//! - `photo.rs` averages many pictures, each through another point of a lens.
//!
//! `--quick` does all of it roughly. `--view` opens a window to look around in.

mod bake;
mod grid;
mod light;
mod noise;
mod photo;
mod things;

use std::time::Instant;

use rust3d::prelude::*;

fn main() -> rust3d::Result<()> {
    let (options, paths): (Vec<_>, Vec<_>) =
        std::env::args().skip(1).partition(|argument| argument.starts_with("--"));
    let has = |option: &str| options.iter().any(|o| o == option);
    let (quick, view) = (has("--quick"), has("--view"));
    let path = paths.first().map_or("out/still_life.png", String::as_str);

    // Dark enough that the sunlit cloth is not cut off at white; film brightens it.
    let drawn = if view { 0.5 } else { 0.16 };
    let start = Instant::now();
    let mut scene = still_life(if quick { 12 } else { 64 }, drawn)?;
    println!("light: {:.1} s", start.elapsed().as_secs_f32());

    let (width, height) = if quick { (1200, 800) } else { (2400, 1600) };
    let target = Vec3::new(0.025, 0.148, -0.03);
    let camera = PerspectiveCamera::new(21.0, width as f32 / height as f32, 0.1, 10.0)
        .at(0.06, 0.335, 1.32)
        .looking_at(target.x, target.y, target.z);

    if view {
        scene.tone_mapping = ToneMapping::Neutral;
        let mut controls = OrbitControls::new(target);
        return rust3d::window::run_with_quality(
            "Still life",
            Quality::HIGH,
            scene,
            camera,
            |_scene, camera, frame| {
                frame.input.orbit(&mut controls, camera);
            },
        );
    }

    let start = Instant::now();
    let mut renderer = Renderer::builder(width, height).quality(Quality::HIGH).build()?;
    let shot = photo::Shot {
        camera,
        aperture: 0.0075,
        focus: 1.30,
        frames: if quick { 24 } else { 160 },
        drawn,
        exposure: 0.66,
    };
    shot.take(&mut renderer, &scene)?.save_png(path)?;
    println!("photo: {:.1} s on {}", start.elapsed().as_secs_f32(), renderer.adapter().name);
    println!("wrote {path}");
    Ok(())
}

/// The scene, with its light worked out by following `paths` paths for every spot.
fn still_life(paths: u32, brightness: f32) -> rust3d::Result<Scene> {
    let things = things::all();
    let world = light::World::new(things.iter().map(bake::Thing::body).collect());
    let room =
        light::World::new(things.iter().filter(|t| t.is_room).map(bake::Thing::body).collect());

    let mut scene = Scene::new();
    scene.environment = Some(bake::reflections(&room, paths * 2).intensity(brightness));
    bake::add_sun(&mut scene, brightness);
    for thing in &things {
        scene.add(thing.lit(&world, paths, brightness)?);
    }
    Ok(scene)
}
