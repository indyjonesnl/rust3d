//! What a lens has out of focus, checked against geometry.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::f32::consts::PI;

use rust3d_core::*;
use rust3d_render::{Image, Quality, Renderer, View, Viewport};

const SIZE: u32 = 128;
/// In focus is what is 2 away.
const LENS: Lens = Lens::new(2.0, 0.5);
/// How far something at a distance of 4 or 4/3 spreads, in pixels: half the opening, times
/// the 0.25 between its 1 / distance and that of the focus, times half the picture's height.
const RADIUS: f32 = 0.25 * 0.25 * 64.0;

/// At a distance of 1, sees from -1 to 1.
fn camera() -> PerspectiveCamera {
    PerspectiveCamera::new(90.0, 1.0, 0.1, 100.0)
}

/// Black, with something white that covers the left half, at a distance.
fn half(distance: f32) -> Scene {
    let mut scene = Scene::new();
    let sheet = Mesh::new(PlaneGeometry::new(20.0, 40.0), BasicMaterial::new());
    scene.add(Object3D::from(sheet).at(-10.0, 0.0, -distance));
    scene.lens = Some(LENS);
    scene
}

fn renderer(quality: Quality) -> Renderer {
    Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap()
}

fn linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    Color::srgb(value, value, value).r
}

/// How much light a pixel in the middle row has.
fn light(image: &Image, x: u32) -> f32 {
    let [value, ..] = image.pixel(x, SIZE / 2).unwrap();
    linear(value)
}

/// How much of a circle is to the left of a line that is `x` from its centre.
fn left_part(x: f32) -> f32 {
    let x = (x / RADIUS).clamp(-1.0, 1.0);
    0.5 + (x * (1.0 - x * x).sqrt() + x.asin()) / PI
}

fn check_edge(image: &Image, tolerance: f32) {
    for x in 54..74 {
        let expected = left_part(64.0 - (x as f32 + 0.5));
        let actual = light(image, x);
        assert!((actual - expected).abs() < tolerance, "at {x}: {actual}, not {expected}");
    }
}

#[test]
fn edges_blur_as_wide_as_the_lens_makes_them() {
    for distance in [4.0, 4.0 / 3.0] {
        let scene = half(distance);
        let mut renderer = renderer(Quality::HIGH);
        check_edge(&renderer.render_image(&scene, &camera()).unwrap(), 0.07);
        renderer.render_photo(&scene, &camera(), 400).unwrap();
        check_edge(&renderer.read_image().unwrap(), 0.02);
    }
}

#[test]
fn what_is_in_focus_stays_sharp() {
    let scene = half(2.0);
    let mut renderer = renderer(Quality::HIGH);
    let quick = renderer.render_image(&scene, &camera()).unwrap();
    renderer.render_photo(&scene, &camera(), 100).unwrap();
    let photo = renderer.read_image().unwrap();
    for image in [quick, photo] {
        assert!(light(&image, 62) > 0.99, "{}", light(&image, 62));
        assert!(light(&image, 65) < 0.01, "{}", light(&image, 65));
    }
}

#[test]
fn sharp_things_do_not_spread_over_what_is_behind() {
    // White in focus, in front of grey far away.
    let mut scene = half(2.0);
    scene.background = Color::linear(0.2, 0.2, 0.2);
    let image = renderer(Quality::HIGH).render_image(&scene, &camera()).unwrap();
    for x in 65..SIZE {
        assert!((light(&image, x) - 0.2).abs() < 0.01, "at {x}: {}", light(&image, x));
    }
}

#[test]
fn blurred_lamps_keep_their_light() {
    // A lamp 4 pixels wide and 8 times as bright as white spreads over circles with a radius of
    // 4 pixels. The four pixels in the middle see all of it, as 16 / (16 * PI) of their circle.
    // That counts 8 times as much as the black around it.
    let mut scene = Scene::new();
    let light_of_lamp = Color::linear(8.0, 8.0, 8.0);
    let lamp = StandardMaterial::new().color(Color::BLACK).emissive(light_of_lamp);
    let side = 4.0 * 4.0 / 64.0;
    scene.add(Object3D::from(Mesh::new(PlaneGeometry::new(side, side), lamp)).at(0.0, 0.0, -4.0));
    scene.lens = Some(LENS);
    let part = 1.0 / PI;
    let expected = 8.0 * part / (8.0 * part + 1.0 - part);
    let quick = renderer(Quality::HIGH).render_image(&scene, &camera()).unwrap();
    // Without pixels that show a part of the lamp, which count less.
    let mut renderer = renderer(Quality { samples: 1, ..Quality::HIGH });
    renderer.render_photo(&scene, &camera(), 400).unwrap();
    for image in [quick, renderer.read_image().unwrap()] {
        let actual = light(&image, 63);
        assert!((actual - expected).abs() < 0.03, "{actual}, not {expected}");
    }
}

#[test]
fn a_lens_can_be_left_out() {
    let mut scene = half(4.0);
    let blurred = renderer(Quality::STANDARD).render_image(&scene, &camera()).unwrap();
    let fast = renderer(Quality::FAST).render_image(&scene, &camera()).unwrap();
    let flat = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0);
    let without_perspective = renderer(Quality::STANDARD).render_image(&scene, &flat).unwrap();
    scene.lens = None;
    let sharp = renderer(Quality::STANDARD).render_image(&scene, &camera()).unwrap();
    assert_ne!(blurred, sharp);
    assert_eq!(fast, sharp);
    let expected = renderer(Quality::STANDARD).render_image(&scene, &flat).unwrap();
    assert_eq!(without_perspective, expected);
    scene.lens = Some(Lens::new(2.0, 0.0));
    assert_eq!(renderer(Quality::STANDARD).render_image(&scene, &camera()).unwrap(), sharp);
}

#[test]
fn a_frame_tells_when_it_leaves_out_the_lens() {
    let mut scene = half(4.0);
    let mut renderer = renderer(Quality::STANDARD);
    let camera = camera();
    let halves = [0, 64].map(|x| View::new(&camera).viewport(Viewport::new(x, 0, 64, 128)));
    renderer.render_views(&scene, &halves).unwrap();
    let without = Quality { lens_samples: 0, ..Quality::STANDARD };
    assert_eq!(renderer.frame_quality(), without);
    let split = renderer.read_image().unwrap();
    renderer.render(&scene, &camera).unwrap();
    assert_eq!(renderer.frame_quality(), Quality::STANDARD);
    scene.lens = None;
    renderer.render_views(&scene, &halves).unwrap();
    assert_eq!(renderer.frame_quality(), Quality::STANDARD);
    assert_eq!(renderer.read_image().unwrap(), split);
}

#[test]
fn a_photo_of_one_picture_is_a_frame() {
    let mut scene = half(4.0);
    scene.lens = None;
    scene.look = Look::new().bloom(0.1).vignette(0.3);
    let mut renderer = renderer(Quality::STANDARD);
    let frame = renderer.render_image(&scene, &camera()).unwrap();
    renderer.render_photo(&scene, &camera(), 1).unwrap();
    let photo = renderer.read_image().unwrap();
    assert_eq!(photo.diff(&frame, 1).unwrap().differing, 0);
    // Also after another size, and with frames in between.
    renderer.resize(40, 30).unwrap();
    renderer.render_photo(&scene, &camera(), 3).unwrap();
    renderer.resize(SIZE, SIZE).unwrap();
    renderer.render(&scene, &camera()).unwrap();
    assert_eq!(renderer.read_image().unwrap(), frame);
}
