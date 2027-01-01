//! Draws overlays and checks the pixels against values worked out by hand.
//!
//! Like `render.rs`, these need a graphics driver.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use rust3d_core::{
    BasicMaterial, Color, Filter, Mesh, OrthographicCamera, PlaneGeometry, Scene, Texture,
};
use rust3d_overlay::{Font, Overlay, Picture, Rect, Shadow, Shape, Text};
use rust3d_render::{Image, Quality, RenderError, Renderer, View, Viewport};

const SIZE: u32 = 64;
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];

fn draw_on(background: u32, overlay: &Overlay) -> Image {
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    renderer.render_overlay(background, overlay).unwrap();
    renderer.read_image().unwrap()
}

/// On black.
fn draw(fill: impl FnOnce(&mut Overlay)) -> Image {
    let mut overlay = Overlay::new();
    fill(&mut overlay);
    draw_on(0x000000, &overlay)
}

fn boxes() -> Font {
    Font::new(include_bytes!("../../rust3d-overlay/tests/boxes.ttf").to_vec()).unwrap()
}

/// The pixel of a surface that reflects this part of all light.
fn grey(light: f32) -> [u8; 4] {
    let [r, g, b] = Color::linear(light, light, light).to_srgb8();
    [r, g, b, 255]
}

#[track_caller]
fn assert_close(image: &Image, (x, y): (u32, u32), expected: [u8; 4], tolerance: u8) {
    let actual = image.pixel(x, y).unwrap();
    let close = actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= tolerance);
    assert!(close, "got {actual:?} at {x}, {y}, expected {expected:?}");
}

/// Checks that some pixels have a colour and all others are black.
#[track_caller]
fn assert_only(image: &Image, color: [u8; 4], inside: impl Fn(u32, u32) -> bool) {
    for y in 0..image.height() {
        for x in 0..image.width() {
            let expected = if inside(x, y) { color } else { BLACK };
            assert_eq!(image.pixel(x, y), Some(expected), "at {x}, {y}");
        }
    }
}

#[test]
fn an_empty_overlay_is_all_background() {
    let image = draw_on(0x336699, &Overlay::new());
    assert!(image.pixels().iter().all(|pixel| *pixel == [0x33, 0x66, 0x99, 255]));
}

#[test]
fn a_rectangle_covers_exactly_its_pixels() {
    let image = draw(|o| o.shape(Rect::new(3.0, 10.0, 20.0, 5.0), Shape::new(0x44aa88)));
    assert_only(&image, [0x44, 0xaa, 0x88, 255], |x, y| {
        (3..23).contains(&x) && (10..15).contains(&y)
    });
}

#[test]
fn parts_of_pixels_count_for_their_area() {
    let image = draw(|o| {
        o.shape(Rect::new(10.25, 10.5, 10.0, 10.0), Shape::new(0xffffff));
        // Narrower than a pixel, and within one.
        o.shape(Rect::new(40.25, 10.0, 0.5, 10.0), Shape::new(0xffffff));
    });
    assert_close(&image, (10, 15), grey(0.75), 1);
    assert_close(&image, (20, 15), grey(0.25), 1);
    assert_close(&image, (15, 10), grey(0.5), 1);
    assert_close(&image, (10, 10), grey(0.75 * 0.5), 1);
    assert_close(&image, (15, 15), WHITE, 0);
    assert_close(&image, (40, 15), grey(0.5), 1);
    assert_close(&image, (41, 15), BLACK, 0);
}

#[test]
fn later_items_are_in_front_and_opacity_mixes_light() {
    let image = draw(|o| {
        o.shape(Rect::new(0.0, 0.0, 40.0, 40.0), Shape::new(0xff0000));
        o.shape(Rect::new(20.0, 0.0, 40.0, 40.0), Shape::new((0x0000ff, 0.25)));
    });
    let mixed = Color::linear(0.75, 0.0, 0.25).to_srgb8();
    assert_close(&image, (30, 10), [mixed[0], 0, mixed[2], 255], 1);
    assert_close(&image, (10, 10), [255, 0, 0, 255], 0);
    assert_close(&image, (50, 10), [0, 0, Color::linear(0.0, 0.0, 0.25).to_srgb8()[2], 255], 1);
}

/// How much of a pixel is inside, by looking at 32 x 32 points in it.
fn sampled(x: u32, y: u32, inside: impl Fn(f32, f32) -> bool) -> f32 {
    let at = |start: u32, i: u32| start as f32 + (i as f32 + 0.5) / 32.0;
    let points = (0..32 * 32).filter(|i| inside(at(x, i % 32), at(y, i / 32)));
    points.count() as f32 / 1024.0
}

#[test]
fn circles_and_corners_have_smooth_edges() {
    let circle = draw(|o| o.circle(30.3, 31.6, 20.5, Shape::new(0xffffff)));
    let in_circle = |x: f32, y: f32| (x - 30.3).hypot(y - 31.6) < 20.5;
    // A different radius at each corner, clockwise from the top left.
    let rect = Rect::new(4.0, 6.0, 50.0, 40.0);
    let shape = Shape::new(0xffffff).radii([0.0, 6.0, 12.0, 20.0]);
    let corners = draw(|o| o.shape(rect, shape));
    let in_corners = |x: f32, y: f32| {
        let (right, bottom) = (x > 29.0, y > 26.0);
        let radius = match (right, bottom) {
            (false, false) => 0.0,
            (true, false) => 6.0,
            (true, true) => 12.0,
            (false, true) => 20.0,
        };
        let across = if right { x - (54.0 - radius) } else { 4.0 + radius - x };
        let down = if bottom { y - (46.0 - radius) } else { 6.0 + radius - y };
        rect.contains(x, y) && (across <= 0.0 || down <= 0.0 || across.hypot(down) < radius)
    };
    let mut worst = 0.0f32;
    for (image, inside) in
        [(&circle, &in_circle as &dyn Fn(f32, f32) -> bool), (&corners, &in_corners)]
    {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let code = image.pixel(x, y).unwrap()[0];
                let covered = Color::hex(code.into()).b;
                worst = worst.max((covered - sampled(x, y, inside)).abs());
            }
        }
    }
    // The distance to the edge is not quite the area, at most when it is at 45 degrees.
    assert!(worst < 0.09, "{worst}");
}

#[test]
fn borders_are_inside_the_edge() {
    let rect = Rect::new(10.0, 10.0, 30.0, 20.0);
    let shape = || Shape::new(0x00ff00).border(3.0, 0xff0000);
    let image = draw(|o| o.shape(rect, shape()));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let within = |by: f32| rect.grown(-by).contains(x as f32 + 0.5, y as f32 + 0.5);
            let expected = match (within(0.0), within(3.0)) {
                (_, true) => [0, 255, 0, 255],
                (true, _) => [255, 0, 0, 255],
                _ => BLACK,
            };
            assert_eq!(image.pixel(x, y), Some(expected), "at {x}, {y}");
        }
    }
    // Follows round corners: on the diagonal, the corner is 10 x (1 - 1 / sqrt(2)) = 2.93
    // from the sides, and the border ends 3 / sqrt(2) = 2.12 further.
    let image = draw(|o| o.shape(rect, shape().radius(10.0)));
    assert_close(&image, (11, 11), BLACK, 0);
    assert_close(&image, (14, 14), [255, 0, 0, 255], 40);
    assert_close(&image, (16, 16), [0, 255, 0, 255], 0);
}

#[test]
fn shadows_are_blurred_as_in_css() {
    // 40 wide, with a standard deviation of 4.
    let rect = Rect::new(12.0, 12.0, 40.0, 40.0);
    let shadow = |shape: Shape| shape.shadow(Shadow::new(0xffffff, 8.0));
    // Opaque and as black as the background, so that only the shadow is seen.
    let image = draw(|o| o.shape(rect, shadow(Shape::new(0))));
    assert_close(&image, (30, 30), BLACK, 0);
    // Pixel centres are 0.5, 3.5 and 7.5 from the edge; of a normal distribution this much
    // is beyond that: 0.4503, 0.1908 and 0.0304.
    for (x, light) in [(52, 0.4503), (55, 0.1908), (59, 0.0304)] {
        assert_close(&image, (x, 32), grey(light), 2);
        assert_close(&image, (63 - x, 32), grey(light), 2);
        assert_close(&image, (32, x), grey(light), 2);
    }
    // At a square corner, both directions count.
    assert_close(&image, (52, 52), grey(0.4503 * 0.4503), 2);

    // Without anything over it, the shadow is not under the shape either.
    let image = draw(|o| o.shape(rect, shadow(Shape::new((0, 0.0)))));
    assert_close(&image, (13, 32), BLACK, 0);
    assert_close(&image, (52, 32), grey(0.4503), 2);

    // Moved and larger, and sharp.
    let shadow = Shadow::new(0xffffff, 0.0).offset(4.0, 5.0).spread(2.0);
    let small = Rect::new(20.0, 20.0, 10.0, 10.0);
    let image = draw(|o| o.shape(small, Shape::new(0).shadow(shadow)));
    assert_only(&image, WHITE, |x, y| {
        (22..36).contains(&x)
            && (23..37).contains(&y)
            && !((20..30).contains(&x) && (20..30).contains(&y))
    });
}

#[test]
fn round_shadows_match_a_numerical_blur() {
    let rect = Rect::new(12.0, 12.0, 40.0, 40.0);
    let shape = Shape::new(0).radius(14.0).shadow(Shadow::new(0xffffff, 6.0));
    let image = draw(|o| o.shape(rect, shape));
    let inside = |x: f32, y: f32| {
        let (across, down) = ((x - 32.0).abs() - 6.0, (y - 32.0).abs() - 6.0);
        across.max(0.0).hypot(down.max(0.0)) < 14.0
    };
    // Outside of the shape: near a corner, near a side, and where one becomes the other.
    for (x, y) in [(50, 50), (52, 49), (54, 32), (53, 44), (12, 13)] {
        let (mut sum, mut total) = (0.0, 0.0);
        for i in -60..=60 {
            for j in -60..=60 {
                let (dx, dy) = (i as f32 * 0.2, j as f32 * 0.2);
                let weight = (-(dx * dx + dy * dy) / (2.0 * 9.0)).exp();
                total += weight;
                if inside(x as f32 + 0.5 + dx, y as f32 + 0.5 + dy) {
                    sum += weight;
                }
            }
        }
        // Where the shape covers part of the pixel, there is less.
        let bare = 1.0 - sampled(x, y, inside);
        assert!(bare > 0.95, "choose another pixel than {x}, {y}");
        assert_close(&image, (x, y), grey(sum / total * bare), 4);
    }
}

#[test]
fn clips_hide_what_is_outside() {
    let image = draw(|o| {
        o.push_clip(Rect::new(10.0, 10.0, 20.0, 40.0));
        o.push_clip(Rect::new(0.0, 20.0, 100.0, 10.0));
        o.shape(Rect::new(-50.0, -50.0, 500.0, 500.0), Shape::new(0xffffff));
        o.pop_clip();
        o.pop_clip();
    });
    assert_only(&image, WHITE, |x, y| (10..30).contains(&x) && (20..30).contains(&y));
}

#[test]
fn groups_fade_together() {
    let image = draw(|o| {
        o.push_opacity(0.5);
        o.shape(Rect::new(0.0, 0.0, 10.0, 10.0), Shape::new((0xffffff, 0.5)));
        let white = Texture::new(1, 1, vec![WHITE]).unwrap();
        o.picture(Rect::new(20.0, 0.0, 10.0, 10.0), white);
        o.pop_opacity();
        o.shape(Rect::new(40.0, 0.0, 10.0, 10.0), Shape::new(0xffffff));
    });
    assert_close(&image, (5, 5), grey(0.25), 1);
    assert_close(&image, (25, 5), grey(0.5), 1);
    assert_close(&image, (45, 5), WHITE, 0);
}

fn pattern(width: u32, height: u32) -> Texture {
    let pixel = |i: u32| [(i % width) as u8, (i / width) as u8, 77, 255];
    Texture::new(width, height, (0..width * height).map(pixel).collect()).unwrap()
}

#[test]
fn images_at_their_own_size_are_exact() {
    // In the atlas, and in a texture of its own.
    for side in [50, 600] {
        let mut overlay = Overlay::new();
        let size = side as f32;
        overlay.picture(Rect::new(3.0, 5.0, size, size), pattern(side, side));
        let image = draw_on(0, &overlay);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let inside = (3..3 + side).contains(&x) && (5..5 + side).contains(&y);
                let expected = if inside { [(x - 3) as u8, (y - 5) as u8, 77, 255] } else { BLACK };
                assert_close(&image, (x, y), expected, 1);
            }
        }
    }
}

#[test]
fn small_images_average_all_of_their_pixels() {
    // Stripes of one pixel, half of the light of white.
    let stripes = |side: u32| {
        let pixels = (0..side * side).map(|i| if i % 2 == 0 { WHITE } else { BLACK });
        Texture::new(side, side, pixels.collect()).unwrap()
    };
    for side in [256, 1024] {
        let image = draw(|o| o.picture(Rect::new(8.0, 8.0, 32.0, 32.0), stripes(side)));
        for at in [(8, 8), (20, 30), (39, 39)] {
            assert_close(&image, at, grey(0.5), 1);
        }
        assert_close(&image, (7, 20), BLACK, 0);
    }
}

#[test]
fn neighbours_in_the_atlas_do_not_mix() {
    let one = |color| Texture::new(100, 100, vec![color; 100 * 100]).unwrap();
    let (red, green) = (one([255, 0, 0, 255]), one([0, 255, 0, 255]));
    // Eight times as small, so from the smallest version in the atlas.
    let image = draw(|o| {
        o.picture(Rect::new(0.0, 0.0, 12.5, 12.5), red.clone());
        o.picture(Rect::new(20.0, 0.0, 12.5, 12.5), green.clone());
        o.picture(Rect::new(40.0, 0.0, 12.5, 12.5), red.clone());
    });
    for y in 0..12 {
        for x in 0..12 {
            assert_eq!(image.pixel(x, y), Some([255, 0, 0, 255]));
            assert_eq!(image.pixel(20 + x, y), Some([0, 255, 0, 255]));
        }
    }
}

#[test]
fn a_growing_atlas_keeps_what_it_has() {
    // With their margins, 49 of these fit on a page of 2048.
    let colors: Vec<[u8; 4]> = (0..60).map(|i| [i * 4, 255 - i * 4, i * 2, 255]).collect();
    let icons: Vec<Texture> =
        colors.iter().map(|c| Texture::new(256, 256, vec![*c; 256 * 256]).unwrap()).collect();
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    for count in [40, 60] {
        let mut overlay = Overlay::new();
        let place = |i: usize| (i as u32 % 8 * 8, i as u32 / 8 * 8);
        for (i, icon) in icons[..count].iter().enumerate() {
            let (x, y) = place(i);
            overlay.picture(Rect::new(x as f32, y as f32, 8.0, 8.0), icon.clone());
        }
        renderer.render_overlay(0x000000, &overlay).unwrap();
        let image = renderer.read_image().unwrap();
        for (i, color) in colors[..count].iter().enumerate() {
            let (x, y) = place(i);
            assert_close(&image, (x + 4, y + 4), *color, 1);
        }
    }
}

#[test]
fn icons_take_the_colour_of_their_tint() {
    // White that is half opaque, next to invisible black.
    let icon = Texture::new(2, 1, vec![[255, 255, 255, 128], [0; 4]]).unwrap();
    let tint = Color::linear(1.0, 0.5, 0.0);
    let image = draw(|o| {
        o.picture(Rect::new(0.0, 0.0, 40.0, 10.0), Picture::new(icon).tint(tint));
    });
    let half = 128.0 / 255.0;
    let [r, g, _] = Color::linear(half, half / 2.0, 0.0).to_srgb8();
    assert_close(&image, (4, 5), [r, g, 0, 255], 1);
    // In the middle there is half of that. Without multiplying by opacity first, there
    // would be a quarter.
    let [r, g, _] = Color::linear(half * 0.525, half * 0.2625, 0.0).to_srgb8();
    assert_close(&image, (19, 5), [r, g, 0, 255], 2);
    assert_close(&image, (36, 5), BLACK, 0);
}

#[test]
fn sharp_pixels_stay_sharp() {
    let checkers = Texture::new(2, 2, vec![WHITE, BLACK, BLACK, WHITE]).unwrap();
    let rect = Rect::new(0.0, 0.0, 64.0, 64.0);
    let image = draw(|o| o.picture(rect, checkers.filter(Filter::Nearest)));
    assert_only(&image, WHITE, |x, y| (x < 32) == (y < 32));
}

#[test]
fn images_can_have_round_corners() {
    let white = Texture::new(4, 4, vec![WHITE; 16]).unwrap();
    let rect = Rect::new(10.0, 10.0, 40.0, 40.0);
    let shape = draw(|o| o.shape(rect, Shape::new(0xffffff).radius(12.0)));
    let picture = draw(|o| o.picture(rect, Picture::new(white).radius(12.0)));
    assert_eq!(shape.diff(&picture, 1).unwrap().differing, 0);
}

#[test]
fn text_stands_on_whole_pixels() {
    // At 10 pixels, "A" is 10 x 8, and the baseline is 8 below the top.
    let block = Text::new(&boxes(), 10.0, "Ag").layout();
    let image = draw(|o| o.text(&block, 5.0, 20.3, 0xffffff));
    assert_only(&image, WHITE, |x, y| {
        let a = (5..15).contains(&x) && (20..28).contains(&y);
        // 5 wide, from 5 above the baseline to 2 below it.
        let g = (15..20).contains(&x) && (23..30).contains(&y);
        a || g
    });
}

#[test]
fn what_is_drawn_fills_the_measured_ink_box() {
    let font = boxes();
    for (size, x) in [(12.0, 3.0), (23.7, 2.6), (47.0, 1.3)] {
        let mut overlay = Overlay::new();
        overlay.text(&Text::new(&font, size, "gi").layout(), x, 4.0, 0xffffff);
        let ink = overlay.text_runs().next().unwrap().ink().unwrap();
        let image = draw_on(0, &overlay);
        let lit = |x, y| image.pixel(x, y).unwrap()[0] > 0;
        let (mut left, mut top, mut right, mut bottom) = (SIZE, SIZE, 0, 0);
        for (x, y) in (0..SIZE * SIZE).map(|i| (i % SIZE, i / SIZE)).filter(|(x, y)| lit(*x, *y)) {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
        // Pixels are whole, and letters are placed at quarters or whole ones.
        for (drawn, measured) in
            [(left, ink.x), (top, ink.y), (right, ink.right()), (bottom, ink.bottom())]
        {
            assert!((drawn as f32 - measured).abs() < 1.5, "{size}: {drawn} and {measured}");
        }
    }
}

#[test]
fn small_text_is_placed_between_pixels() {
    // "i" is 1 wide at 10 pixels, from 0.5 to the right of its origin.
    let block = Text::new(&boxes(), 10.0, "i").layout();
    let at = |x: f32| draw(|o| o.text(&block, x, 0.0, 0xffffff));
    assert_only(&at(9.5), WHITE, |x, y| x == 10 && (1..8).contains(&y));
    // Between pixels, both get some.
    let image = at(10.0);
    let [left, right] = [10, 11].map(|x| image.pixel(x, 4).unwrap()[0]);
    assert!(left == right && left > 100 && left < 200, "{left} {right}");
}

#[test]
fn text_has_the_weight_it_has_in_browsers() {
    // Half covered pixels, as above. Black on white, browsers draw them as 50% grey.
    let block = Text::new(&boxes(), 10.0, "i").layout();
    let mut overlay = Overlay::new();
    overlay.text(&block, 10.0, 0.0, 0x000000);
    assert_close(&draw_on(0xffffff, &overlay), (10, 4), [128, 128, 128, 255], 2);
    // White on black, halfway between that and half of the light: 0.2140 and 0.5.
    let mut overlay = Overlay::new();
    overlay.text(&block, 10.0, 0.0, 0xffffff);
    assert_close(&draw_on(0x000000, &overlay), (10, 4), grey(0.357), 2);
}

#[test]
fn overlays_are_drawn_over_the_scene() {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x336699);
    let square = Mesh::new(PlaneGeometry::new(1.0, 1.0), BasicMaterial::new().color(0x44aa88));
    scene.add(square);
    let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
    let mut overlay = Overlay::new();
    overlay.shape(Rect::new(0.0, 0.0, 32.0, 32.0), Shape::new(0xff0000));
    // The second time with a look, which is another way to draw a scene.
    for (samples, vignette) in [(1, 0.0), (4, 0.0), (4, 0.5)] {
        scene.look.vignette = vignette;
        let quality = Quality { samples, ..Quality::default() };
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        renderer.render(&scene, &camera).unwrap();
        let without = renderer.read_image().unwrap();
        renderer.render_with_overlay(&scene, &camera, &overlay).unwrap();
        let with = renderer.read_image().unwrap();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let covered = x < 32 && y < 32;
                let expected = if covered { Some([255, 0, 0, 255]) } else { without.pixel(x, y) };
                assert_eq!(with.pixel(x, y), expected, "at {x}, {y}");
            }
        }
    }
}

#[test]
fn a_renderer_can_be_resized_and_reused() {
    let mut renderer = Renderer::new(32, 32).unwrap();
    let mut overlay = Overlay::new();
    overlay.shape(Rect::new(30.0, 0.0, 10.0, 48.0), Shape::new(0xffffff));
    renderer.render_overlay(0, &overlay).unwrap();
    assert_only(&renderer.read_image().unwrap(), WHITE, |x, _| x >= 30);
    renderer.resize(100, 48).unwrap();
    renderer.render_overlay(0, &overlay).unwrap();
    assert_only(&renderer.read_image().unwrap(), WHITE, |x, _| (30..40).contains(&x));
}

#[test]
fn captures_equal_what_is_read_back() {
    let mut overlay = Overlay::new();
    overlay.circle(30.0, 30.0, 20.0, Shape::new(0xff8800));
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    renderer.render_overlay(0x112233, &overlay).unwrap();
    let expected = renderer.read_image().unwrap();
    renderer.render_overlay(0, &Overlay::new()).unwrap();
    let captured = renderer.capture(|r| r.render_overlay(0x112233, &overlay)).unwrap();
    assert_eq!(captured, expected);
    // What was there before is still there.
    assert_eq!(renderer.read_image().unwrap().pixel(30, 30), Some(BLACK));
    // The copy is made when asked for, not when awaited, and needs nothing that was drawn.
    let later = renderer.capture_async(|r| r.render_overlay(0x112233, &overlay));
    drop(overlay);
    renderer.render_overlay(0xffffff, &Overlay::new()).unwrap();
    assert_eq!(pollster::block_on(later).unwrap(), expected);
}

#[test]
fn odd_input_is_harmless_or_an_error() {
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    let mut overlay = Overlay::new();
    for bad in [f32::NAN, f32::INFINITY, -5.0, 0.0] {
        overlay.shape(Rect::new(5.0, 5.0, bad, 5.0), Shape::new(0xffffff));
        overlay.shape(Rect::new(5.0, 5.0, 5.0, bad), Shape::new(0xffffff).radius(bad));
        if !bad.is_finite() {
            overlay.shape(Rect::new(bad, 5.0, 5.0, 5.0), Shape::new(0xffffff));
        }
    }
    renderer.render_overlay(0, &overlay).unwrap();
    assert_only(&renderer.read_image().unwrap(), WHITE, |_, _| false);

    overlay.clear();
    overlay.text(&Text::new(&boxes(), 3000.0, "A").layout(), 0.0, 0.0, 0);
    let error = renderer.render_overlay(0, &overlay);
    assert!(matches!(error, Err(RenderError::TextSize { .. })), "{error:?}");
    // An error does not spoil what comes after it.
    overlay.clear();
    overlay.text(&Text::new(&boxes(), 10.0, "A").layout(), 0.0, 0.0, 0xffffff);
    renderer.render_overlay(0, &overlay).unwrap();
    assert_eq!(renderer.read_image().unwrap().pixel(5, 5), Some(WHITE));
}

#[test]
fn an_overlay_goes_in_front_of_every_view() {
    let half = SIZE / 2;
    let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0);
    let views = [(0, 0xff0000), (half, 0x0000ff)].map(|(x, color)| {
        View::new(&camera).viewport(Viewport::new(x, 0, half, SIZE)).background(color)
    });
    let mut overlay = Overlay::new();
    overlay.shape(Rect::new(16.0, 0.0, 32.0, 8.0), Shape::new(0xffffff));
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    renderer.render_views_with_overlay(&Scene::new(), &views, &overlay).unwrap();
    let image = renderer.read_image().unwrap();
    for (at, color) in [
        ((20, 4), WHITE),
        ((44, 4), WHITE),
        ((4, 4), [255, 0, 0, 255]),
        ((60, 4), [0, 0, 255, 255]),
        ((20, 40), [255, 0, 0, 255]),
    ] {
        assert_close(&image, at, color, 0);
    }
}
