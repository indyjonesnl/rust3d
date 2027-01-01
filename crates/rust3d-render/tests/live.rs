//! Scenes drawn into pictures of an overlay, against pixels worked out by hand.
//!
//! Like `render.rs`, these need a graphics driver.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use rust3d_core::{
    AmbientLight, BasicMaterial, BoxGeometry, Color, DirectionalLight, Environment, IntoObject,
    Mesh, OrthographicCamera, PerspectiveCamera, PlaneGeometry, Scene, SphereGeometry,
    StandardMaterial,
};
use rust3d_overlay::{LivePicture, Overlay, Picture, Rect, Shape};
use rust3d_render::{Image, Quality, RenderError, Renderer, View, Viewport};

const SIZE: u32 = 64;
const BACKGROUND: u32 = 0x336699;
const AROUND: [u8; 4] = [0x33, 0x66, 0x99, 255];
const GREEN: [u8; 4] = [0x44, 0xaa, 0x88, 255];
const WHITE: [u8; 4] = [255; 4];
/// Half the light of white.
const HALF: [u8; 4] = [188, 188, 188, 255];

/// Two units high and wide, so that a picture of 32 pixels has 16 for each.
fn camera() -> OrthographicCamera {
    OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0)
}

fn plane(width: f32, height: f32, material: BasicMaterial) -> Scene {
    let mut scene = Scene::new();
    // Must not be seen.
    scene.background = Color::hex(0xff00ff);
    scene.add(Mesh::new(PlaneGeometry::new(width, height), material));
    scene
}

/// The middle half of the picture, both ways.
fn square(color: u32) -> Scene {
    plane(1.0, 1.0, BasicMaterial::new().color(color))
}

fn renderer() -> Renderer {
    Renderer::new(SIZE, SIZE).unwrap()
}

fn show(renderer: &mut Renderer, background: u32, fill: impl FnOnce(&mut Overlay)) -> Image {
    let mut overlay = Overlay::new();
    fill(&mut overlay);
    renderer.render_overlay(background, &overlay).unwrap();
    renderer.read_image().unwrap()
}

#[track_caller]
fn assert_pixels(image: &Image, tolerance: u8, expected: impl Fn(u32, u32) -> [u8; 4]) {
    for y in 0..image.height() {
        for x in 0..image.width() {
            let (actual, expected) = (image.pixel(x, y).unwrap(), expected(x, y));
            let close = actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= tolerance);
            assert!(close, "got {actual:?} at {x}, {y}, expected {expected:?}");
        }
    }
}

fn within(x: u32, y: u32, [left, top, right, bottom]: [u32; 4]) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

#[test]
fn only_objects_are_seen_and_in_their_own_colour() {
    for samples in [1, 4] {
        let quality = Quality { samples, ..Quality::default() };
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let live = LivePicture::new(32, 32);
        renderer.render_live(&live, &square(0x44aa88), &camera()).unwrap();
        let image = show(&mut renderer, BACKGROUND, |o| {
            o.picture(Rect::new(10.0, 20.0, 32.0, 32.0), &live);
        });
        // The square is from 8 to 24 in the picture.
        assert_pixels(&image, 1, |x, y| match within(x, y, [18, 28, 34, 44]) {
            true => GREEN,
            false => AROUND,
        });
    }
}

#[test]
fn it_is_not_upside_down_or_mirrored() {
    let mut scene = Scene::new();
    let material = BasicMaterial::new().color(0x44aa88);
    // The top right quarter.
    scene.add(Mesh::new(PlaneGeometry::new(1.0, 1.0), material).at(0.5, 0.5, 0.0));
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    renderer.render_live(&live, &scene, &camera()).unwrap();
    let image = show(&mut renderer, BACKGROUND, |o| {
        o.picture(Rect::new(0.0, 0.0, 32.0, 32.0), &live);
    });
    assert_pixels(&image, 1, |x, y| match within(x, y, [16, 0, 32, 16]) {
        true => GREEN,
        false => AROUND,
    });
}

#[test]
fn edges_have_no_rim() {
    // 15 pixels wide, so its left and right edges cover half of a pixel, and two of its four
    // samples.
    let scene = plane(15.0 / 16.0, 1.0, BasicMaterial::new().color(0xffffff));
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    renderer.render_live(&live, &scene, &camera()).unwrap();
    let place = Rect::new(0.0, 0.0, 32.0, 32.0);

    // White on white is white everywhere, also at the edges.
    let image = show(&mut renderer, 0xffffff, |o| o.picture(place, &live));
    assert_pixels(&image, 1, |_, _| WHITE);

    let image = show(&mut renderer, 0x000000, |o| o.picture(place, &live));
    assert_pixels(&image, 1, |x, y| match (x, y) {
        (8 | 23, 8..24) => HALF,
        (9..23, 8..24) => WHITE,
        _ => [0, 0, 0, 255],
    });
}

#[test]
fn glass_lets_through_what_is_behind_the_picture() {
    let scene = plane(1.0, 1.0, BasicMaterial::new().color(0xffffff).opacity(0.5));
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    renderer.render_live(&live, &scene, &camera()).unwrap();
    for (background, inside) in [(0x000000, HALF), (0xffffff, WHITE)] {
        let image = show(&mut renderer, background, |o| {
            o.picture(Rect::new(0.0, 0.0, 32.0, 32.0), &live);
        });
        let [r, g, b] = Color::hex(background).to_srgb8();
        assert_pixels(&image, 1, |x, y| match within(x, y, [8, 8, 24, 24]) {
            true => inside,
            false => [r, g, b, 255],
        });
    }
}

#[test]
fn different_scenes_in_one_frame_keep_their_order() {
    let (mut renderer, a, b) = (renderer(), LivePicture::new(32, 32), LivePicture::new(16, 16));
    renderer.render_live(&a, &square(0x44aa88), &camera()).unwrap();
    // Another shape, of another size: 8 wide and 16 high.
    let tall = plane(1.0, 2.0, BasicMaterial::new().color(0xffffff));
    renderer.render_live(&b, &tall, &camera()).unwrap();
    let image = show(&mut renderer, BACKGROUND, |o| {
        o.picture(Rect::new(0.0, 0.0, 32.0, 32.0), &a);
        o.shape(Rect::new(20.0, 0.0, 30.0, 40.0), Shape::new(0x000000));
        o.picture(Rect::new(16.0, 8.0, 16.0, 16.0), &b);
    });
    assert_pixels(&image, 1, |x, y| {
        if within(x, y, [20, 8, 28, 24]) {
            WHITE
        } else if within(x, y, [20, 0, 50, 40]) {
            [0, 0, 0, 255]
        } else if within(x, y, [8, 8, 24, 24]) {
            GREEN
        } else {
            AROUND
        }
    });
}

#[test]
fn clips_opacity_and_tint_work_as_for_images() {
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    renderer.render_live(&live, &square(0xffffff), &camera()).unwrap();
    let image = show(&mut renderer, 0x000000, |o| {
        o.push_clip(Rect::new(0.0, 0.0, 64.0, 14.0));
        o.push_opacity(0.5);
        o.picture(Rect::new(0.0, 0.0, 32.0, 32.0), &live);
        o.pop_opacity();
        o.picture(Rect::new(32.0, 0.0, 32.0, 32.0), Picture::live(&live).tint(0x44aa88));
        o.pop_clip();
    });
    assert_pixels(&image, 1, |x, y| {
        if within(x, y, [8, 8, 24, 14]) {
            HALF
        } else if within(x, y, [40, 8, 56, 14]) {
            GREEN
        } else {
            [0, 0, 0, 255]
        }
    });
}

#[test]
fn it_shows_what_was_drawn_last() {
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    let place = Rect::new(0.0, 0.0, 32.0, 32.0);
    let expected = |inside| move |x, y| if within(x, y, [8, 8, 24, 24]) { inside } else { AROUND };
    // Nothing yet.
    let image = show(&mut renderer, BACKGROUND, |o| o.picture(place, &live));
    assert_pixels(&image, 0, |_, _| AROUND);
    renderer.render_live(&live, &square(0x44aa88), &camera()).unwrap();
    // It stays until it is drawn again.
    for _ in 0..2 {
        let image = show(&mut renderer, BACKGROUND, |o| o.picture(place, &live));
        assert_pixels(&image, 1, expected(GREEN));
    }
    renderer.render_live(&live, &square(0xffffff), &camera()).unwrap();
    let image = show(&mut renderer, BACKGROUND, |o| o.picture(place, &live));
    assert_pixels(&image, 1, expected(WHITE));
}

#[test]
fn it_can_change_its_size() {
    let (mut renderer, live) = (renderer(), LivePicture::new(8, 8));
    renderer.render_live(&live, &square(0x44aa88), &camera()).unwrap();
    // A clone, because both are the same picture.
    live.clone().resize(64, 32);
    assert_eq!(live.size(), (64, 32));
    // What there was is stretched until it is drawn again. Its middle is far from any edge.
    let place = Rect::new(0.0, 0.0, 64.0, 32.0);
    let image = show(&mut renderer, BACKGROUND, |o| o.picture(place, &live));
    assert_eq!(image.pixel(32, 16).unwrap(), GREEN);

    let camera = OrthographicCamera::new(2.0, 2.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
    renderer.render_live(&live, &square(0x44aa88), &camera).unwrap();
    let image = show(&mut renderer, BACKGROUND, |o| o.picture(place, &live));
    assert_pixels(&image, 1, |x, y| match within(x, y, [24, 8, 40, 24]) {
        true => GREEN,
        false => AROUND,
    });
}

#[test]
fn unusable_sizes_are_errors() {
    let mut renderer = renderer();
    for (width, height) in [(0, 8), (8, 0), (1_000_000, 8)] {
        let live = LivePicture::new(width, height);
        let result = renderer.render_live(&live, &Scene::new(), &camera());
        assert!(matches!(result, Err(RenderError::Size { .. })), "{result:?}");
        // Showing it is harmless.
        show(&mut renderer, BACKGROUND, |o| o.picture(Rect::new(0.0, 0.0, 8.0, 8.0), &live));
    }
}

/// With shadows, an environment and a look, so that much could go wrong between scenes.
fn lit(color: u32, turn: f32, sky: u32) -> (Scene, PerspectiveCamera) {
    let mut scene = Scene::new();
    scene.environment = Some(Environment::sky(sky, 0xffffff, 0x334422));
    scene.look.vignette = 0.5;
    scene.add(AmbientLight::new(0xffffff, 0.3));
    let sun = DirectionalLight::new(0xffffff, 3.0).cast_shadow(true);
    scene.add(sun.at(turn, 3.0, 2.0).looking_at(0.0, 0.0, 0.0));
    scene.add(Mesh::new(BoxGeometry::new(3.0, 0.2, 3.0), StandardMaterial::new()));
    let material = StandardMaterial::new().color(color);
    scene.add(Mesh::new(SphereGeometry::new(0.6), material).at(0.0, 0.8, 0.0));
    let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0);
    (scene, camera.at(0.0, 2.0, 4.0).looking_at(0.0, 0.4, 0.0))
}

#[test]
fn the_main_scene_does_not_notice() {
    let (main, camera) = lit(0x44aa88, -2.0, 0x4488cc);
    let (other, other_camera) = lit(0xaa2211, 2.0, 0xcc6622);
    let mut renderer = renderer();
    let empty = Overlay::new();
    renderer.render_with_overlay(&main, &camera, &empty).unwrap();
    let alone = renderer.read_image().unwrap();
    let live = LivePicture::new(100, 50);
    for _ in 0..2 {
        renderer.render_live(&live, &other, &other_camera).unwrap();
        renderer.render_with_overlay(&main, &camera, &empty).unwrap();
        assert_eq!(renderer.read_image().unwrap().pixels(), alone.pixels());
    }

    // The other way around: the picture does not depend on what else is drawn.
    let mut pictures = [true, false].map(|others| {
        let mut renderer = self::renderer();
        if others {
            renderer.render(&main, &camera).unwrap();
        }
        renderer.render_live(&live, &other, &other_camera).unwrap();
        show(&mut renderer, 0x000000, |o| o.picture(Rect::new(0.0, 0.0, 64.0, 64.0), &live))
    });
    let [a, b] = &mut pictures;
    assert_eq!(a.pixels(), b.pixels());
    // It is red.
    let [r, g, b, _] = a.pixel(32, 24).unwrap();
    assert!(r > 100 && g < r / 2 && b < r / 2, "{r} {g} {b}");
}

#[test]
fn it_goes_over_several_views() {
    let (mut renderer, live) = (renderer(), LivePicture::new(32, 32));
    renderer.render_live(&live, &square(0x44aa88), &camera()).unwrap();
    let (main, camera) = (Scene::new(), camera());
    let [left, right] = [0, 32].map(|x| Viewport::new(x, 0, 32, 64));
    let views = [
        View::new(&camera).viewport(left).background(BACKGROUND),
        View::new(&camera).viewport(right).background(0xffffff),
    ];
    let mut overlay = Overlay::new();
    overlay.picture(Rect::new(16.0, 0.0, 32.0, 32.0), &live);
    renderer.render_views_with_overlay(&main, &views, &overlay).unwrap();
    assert_pixels(&renderer.read_image().unwrap(), 1, |x, y| {
        if within(x, y, [24, 8, 40, 24]) {
            GREEN
        } else if x < 32 {
            AROUND
        } else {
            WHITE
        }
    });
}
