//! A rotating cube in a window.
//!
//!     cargo run --example rotating_cube

use rust3d::prelude::*;

fn main() -> rust3d::Result<()> {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x101418);

    let cube = scene.add(Mesh::new(
        BoxGeometry::new(1.0, 1.0, 1.0),
        StandardMaterial::new().color(0x44aa88).roughness(0.5),
    ));
    scene.add(AmbientLight::new(0xffffff, 0.5));
    scene.add(DirectionalLight::new(0xffffff, 3.0).at(2.0, 3.0, 4.0).looking_at(0.0, 0.0, 0.0));

    let camera = PerspectiveCamera::new(75.0, 16.0 / 9.0, 0.1, 1000.0).at(0.0, 0.0, 2.0);

    rust3d::window::run("Rotating cube", scene, camera, move |scene, _camera, frame| {
        scene[cube].transform.rotate_x(frame.delta * 0.5);
        scene[cube].transform.rotate_y(frame.delta);
    })
}
