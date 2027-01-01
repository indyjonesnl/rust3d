//! Shows a scene from `examples/scenes`, built into the program, to look around in.
//!
//!     cargo run --example scenes -- fair
//!
//! `fair&time=3` shows the scene as it is after 3 seconds, without moving, and
//! `fair&quality=high` has everything that makes it look better.
//!
//! Also runs in a browser: `scripts/web.sh scenes` makes a page with all of them.
//! There, programs cannot read files, so this also shows how to give scene files
//! their images and models in another way.

#[path = "asteroids/scene.rs"]
mod asteroids;

use rust3d::{
    core::{
        Material,
        scene_file::{Loader, SceneFile},
    },
    prelude::*,
};

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("scenes/", $name)))),*]
    };
}

/// Every file that the scenes consist of.
const FILES: &[(&str, &[u8])] = files![
    "castle.json",
    "city.json",
    "fair.json",
    "fog.json",
    "lens.json",
    "materials.json",
    "models.json",
    "neon.json",
    "models/car-blue.glb",
    "models/car-red.glb",
    "models/grass.glb",
    "models/rocket.glb",
    "models/spruce.glb",
    "models/walker.glb",
    "park.json",
    "room.json",
    "shapes.json",
    "streetlamp.json",
    "village.json",
    "table.json",
    "textures.json",
    "textures/asphalt-color.png",
    "textures/asphalt-normal.png",
    "textures/bricks.png",
    "textures/cobbles-color.png",
    "textures/cobbles-height.png",
    "textures/cobbles-normal.png",
    "textures/crate.png",
    "textures/fence.png",
    "textures/room-back.png",
    "textures/room-ball.png",
    "textures/room-box.png",
    "textures/room-ceiling.png",
    "textures/room-floor.png",
    "textures/room-left.png",
    "textures/room-right.png",
    "textures/wall-color.png",
    "textures/wall-height.png",
    "textures/wall-normal.png",
];

fn find(name: &str) -> Result<&'static [u8], String> {
    let file = FILES.iter().find(|(known, _)| *known == name);
    file.map(|(_, data)| *data).ok_or_else(|| format!("there is no {name}"))
}

/// Gets images and models out of the program itself.
struct BuiltIn;

impl Loader for BuiltIn {
    fn image(&mut self, path: &str) -> Result<Texture, String> {
        Image::decode(find(path)?).map(Texture::from).map_err(|e| e.to_string())
    }

    fn model(&mut self, path: &str) -> Result<Scene, String> {
        let no_files = |name: &str| Err(std::io::Error::other(format!("cannot read {name}")));
        Gltf::parse(find(path)?, no_files).map(|model| model.scene).map_err(|e| e.to_string())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wanted = wanted().unwrap_or_else(|| "castle".to_owned());
    let mut options = wanted.split('&');
    let name = options.next().unwrap_or_default();
    let (mut time, mut quality) = (None, Quality::default());
    for option in options {
        match option.split_once('=') {
            Some(("time", value)) => time = Some(value.parse::<f32>()?),
            Some(("quality", value)) => quality = value.parse()?,
            _ => return Err(format!("unknown option {option}").into()),
        }
    }
    let (scene, camera, target) = open(name)?;
    let mut controls = OrbitControls::new(target);
    let mut fitted = false;
    let mut selected: Option<(ObjectId, Material)> = None;
    rust3d::window::run_with_quality(name, quality, scene, camera, move |scene, camera, frame| {
        // The scenes are made for wide pictures. Step back on upright phones.
        if !std::mem::replace(&mut fitted, true) {
            let projection = camera.projection_matrix();
            let aspect = projection.y_axis.y / projection.x_axis.x;
            controls.zoom(camera, (1.0 / aspect).max(1.0));
        }
        frame.input.orbit(&mut controls, camera);
        scene.animate(time.unwrap_or(frame.time));

        // A click makes an object glow and shows its name.
        if let Some(at) = frame.input.click {
            if let Some((id, material)) = selected.take() {
                scene[id].mesh_mut().expect("it was a mesh").material = material;
            }
            let hit = scene.raycast(&camera.ray(at.x, at.y)).first().copied();
            if let Some(Hit { object, .. }) = hit {
                let material = &mut scene[object].mesh_mut().expect("rays hit meshes").material;
                selected = Some((object, material.clone()));
                if let Material::Standard(material) = material {
                    material.emissive = Color::hex(0x804000);
                    material.emissive_map = None;
                }
            }
            show(&hit.and_then(|hit| scene.path(hit.object)).unwrap_or_default());
        }
    })?;
    Ok(())
}

/// A scene, a camera, and what that looks at.
type Opened = (Scene, Box<dyn Camera>, Vec3);

fn open(name: &str) -> Result<Opened, Box<dyn std::error::Error>> {
    // The only one that is made by code: thousands of objects make a large file.
    if name == "asteroids" {
        let camera = PerspectiveCamera::new(40.0, 16.0 / 9.0, 0.1, 200.0).at(0.0, 5.0, 25.0);
        let target = Vec3::ZERO;
        return Ok((
            asteroids::asteroids(3000)?,
            Box::new(camera.looking_at(0.0, 0.0, 0.0)),
            target,
        ));
    }
    let file = SceneFile::parse(str::from_utf8(find(&format!("{name}.json"))?)?)?;
    let (scene, camera) = file.build_with(&mut BuiltIn)?;
    Ok((scene, camera, file.camera.look_at()))
}

#[cfg(not(target_family = "wasm"))]
fn show(name: &str) {
    println!("{name}");
}

/// The page shows this attribute.
#[cfg(target_family = "wasm")]
fn show(name: &str) {
    let canvas = web_sys::window().and_then(|w| w.document()?.get_element_by_id("rust3d"));
    if let Some(canvas) = canvas {
        let _ = canvas.set_attribute("data-selected", name);
    }
}

#[cfg(not(target_family = "wasm"))]
fn wanted() -> Option<String> {
    std::env::args().nth(1)
}

/// The page's address ends in `#castle`.
#[cfg(target_family = "wasm")]
fn wanted() -> Option<String> {
    let hash = web_sys::window()?.location().hash().ok()?;
    hash.strip_prefix('#').filter(|name| !name.is_empty()).map(ToOwned::to_owned)
}
