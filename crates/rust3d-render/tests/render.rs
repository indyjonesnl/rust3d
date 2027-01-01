//! Draws small scenes and checks the pixels against values worked out by hand.
//!
//! These need a graphics driver, but not a GPU: install `mesa-vulkan-drivers`.
//! Set `RUST3D_ADAPTER` or `VK_DRIVER_FILES` to test a particular one.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::f32::consts::PI;

use rust3d_core::{math::Vec3, *};
use rust3d_render::{Image, MAX_LAMP_SHADOWS, MAX_LIGHTS, Quality, RenderError, Renderer};

const SIZE: u32 = 64;

/// Sees 2 x 2 world units around the origin, so a pixel is 1/32 wide.
fn camera() -> OrthographicCamera {
    OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0)
}

fn render(scene: &Scene) -> Image {
    Renderer::new(SIZE, SIZE).unwrap().render_image(scene, &camera()).unwrap()
}

fn centre(image: &Image) -> [u8; 4] {
    image.pixel(SIZE / 2, SIZE / 2).unwrap()
}

fn assert_close(actual: [u8; 4], expected: Color) {
    let [r, g, b] = expected.to_srgb8();
    let close = actual.iter().zip([r, g, b, 255]).all(|(a, e)| a.abs_diff(e) <= 1);
    assert!(close, "got {actual:?}, expected {expected}");
}

fn square(material: impl Into<Material>) -> Mesh {
    Mesh::new(PlaneGeometry::new(1.0, 1.0), material)
}

#[test]
fn an_empty_scene_is_all_background() {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x336699);
    let image = render(&scene);
    assert!(image.pixels().iter().all(|p| *p == [0x33, 0x66, 0x99, 255]));
}

#[test]
fn a_square_covers_exactly_its_pixels() {
    let mut scene = Scene::new();
    // Off centre, so that a flipped or transposed image would be noticed.
    scene.add(square(BasicMaterial::new().color(0x44aa88)).at(0.5, 0.5, 0.0));
    let image = render(&scene);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let inside = x >= SIZE / 2 && y < SIZE / 2;
            let expected = if inside { [0x44, 0xaa, 0x88, 255] } else { [0, 0, 0, 255] };
            assert_eq!(image.pixel(x, y), Some(expected), "at {x}, {y}");
        }
    }
}

#[test]
fn nearer_objects_hide_farther_ones_in_any_order() {
    for swap in [false, true] {
        let mut scene = Scene::new();
        let mut squares = [
            square(BasicMaterial::new().color(0xff0000)).at(0.0, 0.0, 1.0),
            square(BasicMaterial::new().color(0x0000ff)).at(0.0, 0.0, 0.0),
        ];
        if swap {
            squares.reverse();
        }
        for square in squares {
            scene.add(square);
        }
        assert_eq!(centre(&render(&scene)), [255, 0, 0, 255]);
    }
}

#[test]
fn ambient_light_is_reflected_uniformly() {
    let color = Color::hex(0x44aa88);
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new().color(color)));
    // Irradiance pi on a Lambertian surface gives back its colour.
    scene.add(AmbientLight::new(Color::WHITE, PI));
    assert_close(centre(&render(&scene)), color);
}

/// Outgoing light at normal incidence with roughness 1, where D = 1/pi,
/// V = 1/4 and F = 0.04.
fn head_on(albedo: f32, irradiance: f32) -> f32 {
    irradiance * (albedo / PI + 0.04 * 0.25 / PI)
}

#[test]
fn directional_light_matches_the_brdf() {
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new().color(Color::linear(0.5, 0.2, 0.0))));
    scene.add(DirectionalLight::new(0xffffff, 2.0).at(0.0, 0.0, 9.0).looking_at(0.0, 0.0, 0.0));
    let expected = Color::linear(head_on(0.5, 2.0), head_on(0.2, 2.0), head_on(0.0, 2.0));
    assert_close(centre(&render(&scene)), expected);
}

#[test]
fn point_light_falls_off_with_distance_squared() {
    for distance in [1.0, 2.0, 3.0] {
        let mut scene = Scene::new();
        // Tiny, so that the light is overhead everywhere in the centre pixel.
        scene.add(square(StandardMaterial::new().color(Color::linear(0.5, 0.5, 0.5))));
        scene.add(PointLight::new(0xffffff, 3.0).at(0.0, 0.0, distance));
        let value = head_on(0.5, 3.0 / (distance * distance));
        assert_close(centre(&render(&scene)), Color::linear(value, value, value));
    }
}

/// A white 2 x 2 wall that fills the view, dim ambient light, and a light that
/// comes from the right at 45 degrees.
fn wall_with_light(cast_shadow: bool) -> Scene {
    let mut scene = Scene::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
    scene.add(AmbientLight::new(0xffffff, 0.5));
    let light = DirectionalLight::new(0xffffff, 2.0).cast_shadow(cast_shadow);
    scene.add(light.at(1.0, 0.0, 1.0).looking_at(0.0, 0.0, 0.0));
    scene
}

#[test]
fn shadows_fall_where_geometry_says() {
    let unshadowed = render(&wall_with_light(false));
    let mut scene = wall_with_light(true);
    // One unit in front of the wall, so its shadow is one unit to the left:
    // x from -0.75 to -0.25 and y from 0.0 to 0.5.
    let caster = Mesh::new(PlaneGeometry::new(0.5, 0.5), BasicMaterial::new());
    scene.add(caster.at(0.5, 0.25, 1.0));
    let image = render(&scene);
    let ambient_only = Color::linear(0.5 / PI, 0.5 / PI, 0.5 / PI);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
            let (wx, wy) = (world(x), -world(y));
            // Signed distance outside the shadow; its edge is soft.
            let outside = ((wx + 0.5).abs() - 0.25).max((wy - 0.25).abs() - 0.25);
            let on_caster = (0.2..0.8).contains(&wx) && (-0.05..0.55).contains(&wy);
            let pixel = image.pixel(x, y).unwrap();
            if outside < -0.04 {
                assert_close(pixel, ambient_only);
            } else if outside > 0.04 && !on_caster {
                assert_eq!(Some(pixel), unshadowed.pixel(x, y), "at {x}, {y}");
            }
        }
    }
}

#[test]
fn surfaces_do_not_shadow_themselves() {
    for angle in [0.0, 30.0, 60.0, 80.0, 85.0] {
        let lit = |cast_shadow| {
            let mut scene = Scene::new();
            scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
            let light = DirectionalLight::new(0xffffff, 3.0).cast_shadow(cast_shadow);
            scene.add(light.rotated(angle, angle / 2.0, 0.0));
            render(&scene)
        };
        assert_eq!(lit(true), lit(false), "at {angle} degrees");
    }
}

#[test]
fn transparent_and_wireframe_meshes_cast_no_shadow() {
    let expected = render(&wall_with_light(false)).pixel(16, 32);
    for material in [BasicMaterial::new().opacity(0.5), BasicMaterial::new().wireframe(true)] {
        let mut scene = wall_with_light(true);
        scene.add(Mesh::new(PlaneGeometry::new(0.5, 0.5), material).at(0.5, 0.0, 1.0));
        assert_eq!(render(&scene).pixel(16, 32), expected);
    }
}

#[test]
fn only_one_light_can_cast_shadows() {
    let mut scene = wall_with_light(true);
    scene.add(DirectionalLight::new(0xffffff, 1.0).cast_shadow(true));
    let error = Renderer::new(SIZE, SIZE).unwrap().render(&scene, &camera());
    assert!(matches!(error, Err(RenderError::TooManyShadows { count: 2 })));
}

#[test]
fn light_from_behind_does_nothing() {
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new()));
    scene.add(DirectionalLight::new(0xffffff, 5.0).at(0.0, 0.0, -9.0).looking_at(0.0, 0.0, 0.0));
    assert_eq!(centre(&render(&scene)), [0, 0, 0, 255]);
}

#[test]
fn lights_follow_their_parents_and_hidden_lights_are_off() {
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new()));
    // Shines along -Z, but the parent turns it around.
    let parent = scene.add(Object3D::group());
    scene.add_child(parent, DirectionalLight::new(0xffffff, 2.0)).unwrap();
    assert!(centre(&render(&scene))[0] > 100);
    scene[parent].transform.set_euler(0.0, PI, 0.0);
    assert_eq!(centre(&render(&scene))[0], 0);
    scene[parent].transform = Transform::IDENTITY;
    scene[parent].visible = false;
    assert_eq!(centre(&render(&scene))[0], 0);
}

#[test]
fn back_faces_are_culled_unless_double_sided() {
    let back = |material: BasicMaterial| {
        let mut scene = Scene::new();
        scene.add(square(material).rotated(0.0, 180.0, 0.0));
        centre(&render(&scene))
    };
    assert_eq!(back(BasicMaterial::new()), [0, 0, 0, 255]);
    assert_eq!(back(BasicMaterial::new().double_sided(true)), [255; 4]);
}

#[test]
fn mirrored_and_double_sided_surfaces_are_lit_like_ordinary_ones() {
    let lit = |object: Object3D| {
        let mut scene = Scene::new();
        scene.add(object);
        let light = DirectionalLight::new(0xffffff, 2.0);
        scene.add(light.at(1.0, 0.0, 9.0).looking_at(0.0, 0.0, 0.0));
        centre(&render(&scene))
    };
    let material = StandardMaterial::new().color(Color::linear(0.5, 0.5, 0.5));
    let expected = lit(square(material.clone()).into());
    assert!(expected[0] > 100);
    assert_eq!(lit(square(material.clone()).scaled(-1.0, 1.0, 1.0)), expected);
    assert_eq!(lit(square(material.double_sided(true)).rotated(0.0, 180.0, 0.0)), expected);
}

#[test]
fn transparency_blends_linearly_and_from_back_to_front() {
    for swap in [false, true] {
        let mut scene = Scene::new();
        let mut layers = [
            square(BasicMaterial::new().color(0xff0000).opacity(0.5)).at(0.0, 0.0, 1.0),
            square(BasicMaterial::new().color(0x00ff00).opacity(0.5)).at(0.0, 0.0, 0.5),
            square(BasicMaterial::new().color(0x0000ff)).at(0.0, 0.0, 0.0),
        ];
        if swap {
            layers.reverse();
        }
        for layer in layers {
            scene.add(layer);
        }
        assert_close(centre(&render(&scene)), Color::linear(0.5, 0.25, 0.25));
    }
}

#[test]
fn wireframe_leaves_faces_open() {
    let mut scene = Scene::new();
    scene.add(square(BasicMaterial::new().wireframe(true)));
    let image = render(&scene);
    let lit = image.pixels().iter().filter(|p| p[0] > 0).count();
    // Four sides of 32 pixels and a diagonal, each a pixel or two wide.
    assert!((100..500).contains(&lit), "{lit} pixels");
    assert_eq!(image.pixel(SIZE / 2 + 8, SIZE / 2 + 2), Some([0, 0, 0, 255]));
}

#[test]
fn edges_are_smooth_only_with_multisampling() {
    let mut scene = Scene::new();
    scene.add(square(BasicMaterial::new()).rotated(0.0, 0.0, 30.0));
    let shades = |samples| {
        let mut renderer = Renderer::builder(SIZE, SIZE)
            .quality(Quality { samples, ..Quality::STANDARD })
            .build()
            .unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        image.pixels().iter().filter(|p| !matches!(p[0], 0 | 255)).count()
    };
    assert_eq!(shades(1), 0);
    assert!(shades(4) > 20);
}

#[test]
fn the_same_scene_gives_the_same_bytes() {
    let mut scene = Scene::new();
    let ball = Mesh::new(SphereGeometry::new(0.8), StandardMaterial::new().roughness(0.3));
    scene.add(ball);
    scene.add(PointLight::new(0xffeedd, 9.0).at(1.0, 2.0, 3.0));
    let first = render(&scene);
    assert_eq!(render(&scene), first);
}

#[test]
fn a_renderer_can_be_resized_and_reused() {
    let mut scene = Scene::new();
    let id = scene.add(square(BasicMaterial::new()));
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    renderer.render(&scene, &camera()).unwrap();
    // Not a multiple of the 64-pixel row alignment that readback needs.
    renderer.resize(100, 50).unwrap();
    scene.remove(id);
    scene.background = Color::WHITE;
    let image = renderer.render_image(&scene, &camera()).unwrap();
    assert_eq!((image.width(), image.height()), (100, 50));
    assert!(image.pixels().iter().all(|p| *p == [255; 4]));
}

#[test]
fn many_objects_fit() {
    let mut scene = Scene::new();
    let geometry = Geometry::from(PlaneGeometry::new(1.0 / 32.0, 1.0 / 32.0));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let at = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
            scene.add(Mesh::new(geometry.clone(), BasicMaterial::new()).at(at(x), at(y), 0.0));
        }
    }
    assert!(render(&scene).pixels().iter().all(|p| *p == [255; 4]));
}

#[test]
fn unusable_input_is_an_error() {
    assert!(matches!(Renderer::new(0, 10), Err(RenderError::Size { .. })));
    assert!(matches!(Renderer::new(10, u32::MAX), Err(RenderError::Size { .. })));
    assert!(matches!(
        Renderer::builder(1, 1).quality(Quality { samples: 3, ..Quality::STANDARD }).build(),
        Err(RenderError::Samples(3))
    ));

    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    let mut scene = Scene::new();
    let flat = PerspectiveCamera::new(50.0, 0.0, 0.1, 10.0);
    assert!(matches!(renderer.render(&scene, &flat), Err(RenderError::Camera)));

    for _ in 0..=MAX_LIGHTS {
        scene.add(PointLight::new(0xffffff, 1.0));
    }
    let error = renderer.render(&scene, &camera());
    assert!(
        matches!(error, Err(RenderError::TooManyLights { count, .. }) if count == MAX_LIGHTS + 1)
    );

    let mut scene = Scene::new();
    let lost = scene.add(square(BasicMaterial::new()).named("lost"));
    scene[lost].transform.position = Vec3::NAN;
    let error = renderer.render(&scene, &camera());
    assert!(matches!(error, Err(RenderError::Transform { name }) if name == "lost"));
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// Fills the view with a texture.
fn render_texture(texture: Texture) -> Image {
    let mut scene = Scene::new();
    let material = BasicMaterial::new().color_map(texture);
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material));
    render(&scene)
}

#[test]
fn textures_are_upright_and_exact() {
    let texture = Texture::new(2, 2, vec![RED, GREEN, BLUE, WHITE]).unwrap();
    let image = render_texture(texture.filter(Filter::Nearest));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let expected = match (x < SIZE / 2, y < SIZE / 2) {
                (true, true) => RED,
                (false, true) => GREEN,
                (true, false) => BLUE,
                (false, false) => WHITE,
            };
            assert_eq!(image.pixel(x, y), Some(expected), "at {x}, {y}");
        }
    }
}

#[test]
fn textures_repeat_from_the_bottom_left() {
    // One and a half times: each half of the image is 64 / 3 pixels high.
    let texture = Texture::new(1, 2, vec![RED, BLUE]).unwrap();
    let texture = texture.filter(Filter::Nearest).repeat(1.0, 1.5);
    let column = |wrap| {
        let image = render_texture(texture.clone().wrap(wrap));
        [10, 32, 53].map(|y| image.pixel(20, y).unwrap())
    };
    assert_eq!(column(Wrap::Repeat), [BLUE, RED, BLUE]);
    assert_eq!(column(Wrap::Clamp), [RED, RED, BLUE]);
    // Mirrored about the top edge of the first copy.
    assert_eq!(column(Wrap::Mirror), [RED, RED, BLUE]);
}

#[test]
fn texture_filtering_blends_light() {
    let texture = Texture::new(2, 1, vec![BLACK, WHITE]).unwrap().wrap(Wrap::Clamp);
    let image = render_texture(texture);
    // Pixel centres of the texture are at x = 16 and x = 48.
    for x in [20, 32, 40] {
        let light = (x as f32 + 0.5 - 16.0) / 32.0;
        assert_close(image.pixel(x, 9).unwrap(), Color::linear(light, light, light));
    }
}

#[test]
fn distant_textures_are_averaged() {
    // Four texture pixels per screen pixel. Without smaller versions of the
    // texture this would be black, white or noise.
    let pixels = (0..256 * 256).map(|i| if (i + i / 256) % 2 == 0 { BLACK } else { WHITE });
    let texture = Texture::new(256, 256, pixels.collect()).unwrap();
    for filter in [Filter::Linear, Filter::Nearest] {
        let image = render_texture(texture.clone().filter(filter));
        for (x, y) in [(0, 0), (13, 40), (63, 63)] {
            assert_close(image.pixel(x, y).unwrap(), Color::linear(0.5, 0.5, 0.5));
        }
    }
}

#[test]
fn textures_are_multiplied_with_the_colour_and_lit() {
    let texture = Texture::new(1, 1, vec![[0x44, 0xaa, 0x88, 255]]).unwrap();
    let map = Color::hex(0x44aa88);
    let mut scene = Scene::new();
    let material = StandardMaterial::new().color(Color::linear(0.5, 1.0, 0.25)).color_map(texture);
    scene.add(square(material));
    // Irradiance pi on a Lambertian surface gives back its colour.
    scene.add(AmbientLight::new(Color::WHITE, PI));
    let expected = Color::linear(map.r * 0.5, map.g, map.b * 0.25);
    assert_close(centre(&render(&scene)), expected);
}

#[test]
fn transparent_texture_pixels_show_what_is_behind() {
    let map = Texture::new(2, 1, vec![[255, 0, 0, 51], [255, 0, 0, 255]]).unwrap();
    let material = BasicMaterial::new().color_map(map.filter(Filter::Nearest)).opacity(0.5);
    let mut scene = Scene::new();
    // Added first, so it is only right if it is recognised as transparent.
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material).at(0.0, 0.0, 1.0));
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), BasicMaterial::new().color(0x0000ff)));
    let image = render(&scene);
    for (x, alpha) in [(10, 0.2 * 0.5), (50, 0.5)] {
        let expected = Color::linear(alpha, 0.0, 1.0 - alpha);
        assert_close(image.pixel(x, 10).unwrap(), expected);
    }
}

/// A one-pixel texture.
fn pixel(rgba: [u8; 4]) -> Texture {
    Texture::new(1, 1, vec![rgba]).unwrap()
}

#[test]
fn metallic_roughness_maps_are_numbers_in_green_and_blue() {
    let lit = |material: StandardMaterial| {
        let mut scene = Scene::new();
        scene.add(square(material.color(0xcc8844)));
        scene.add(DirectionalLight::new(0xffffff, 3.0).at(1.0, 0.0, 3.0).looking_at(0.0, 0.0, 0.0));
        centre(&render(&scene))
    };
    // 102 / 255 = 0.4 and 51 / 255 = 0.2. As sRGB they would be 0.13 and 0.03.
    let map = pixel([255, 102, 51, 255]);
    let plain = StandardMaterial::new();
    let mapped = lit(plain.clone().metallic_roughness_map(map.clone()));
    assert_eq!(mapped, lit(plain.clone().roughness(0.4).metalness(0.2)));
    let halved = plain.clone().metallic_roughness_map(map).roughness(0.5).metalness(0.5);
    assert_eq!(lit(halved), lit(plain.roughness(0.2).metalness(0.1)));
}

#[test]
fn emissive_maps_are_colours() {
    let mut scene = Scene::new();
    let map = pixel([0x44, 0xaa, 0x88, 255]);
    scene.add(square(StandardMaterial::new().emissive_map(map)));
    assert_close(centre(&render(&scene)), Color::hex(0x44aa88));
}

#[test]
fn occlusion_maps_dim_ambient_light_only() {
    let map = pixel([51, 255, 255, 255]);
    let material = StandardMaterial::new().color(Color::linear(0.5, 0.5, 0.5)).occlusion_map(map);
    let mut scene = Scene::new();
    scene.add(square(material));
    let ambient = scene.add(AmbientLight::new(Color::WHITE, PI));
    assert_close(centre(&render(&scene)), Color::linear(0.1, 0.1, 0.1));
    scene.remove(ambient);
    scene.add(DirectionalLight::new(0xffffff, 2.0));
    let value = head_on(0.5, 2.0);
    assert_close(centre(&render(&scene)), Color::linear(value, value, value));
}

#[test]
fn normal_maps_tilt_like_geometry_does() {
    // Tilted by asin(0.6) = 36.87 degrees: 0.6 and 0.8 are 204 and 230 as bytes.
    let (right, up) = (pixel([204, 128, 230, 255]), pixel([128, 204, 230, 255]));
    let tilt = 36.87;
    // Under a light that is nowhere near symmetric, so that a wrong direction shows.
    let lit = |object: Object3D| {
        let mut scene = Scene::new();
        scene.add(object);
        scene.add(DirectionalLight::new(0xffffff, 3.0).at(3.0, 1.5, 2.0).looking_at(0.0, 0.0, 0.0));
        centre(&render(&scene))
    };
    let grey = StandardMaterial::new().color(Color::linear(0.5, 0.5, 0.5)).roughness(0.6);
    let bumpy = |map: Texture| square(grey.clone().double_sided(true).normal_map(map));
    let flat = || square(grey.clone());
    let to_the_right = lit(flat().rotated(0.0, tilt, 0.0));
    let to_the_left = lit(flat().rotated(0.0, -tilt, 0.0));
    assert!(to_the_right[0] > to_the_left[0] + 50);
    let cases = [
        ("right", lit(bumpy(right.clone()).into()), to_the_right),
        ("up", lit(bumpy(up).into()), lit(flat().rotated(-tilt, 0.0, 0.0))),
        ("mirrored image", lit(bumpy(right.clone().repeat(-1.0, 1.0)).into()), to_the_left),
        ("mirrored object", lit(bumpy(right.clone()).scaled(-1.0, 1.0, 1.0)), to_the_left),
        ("turned", lit(bumpy(right.clone()).rotated(0.0, 0.0, 180.0)), to_the_left),
        // Seen from behind, bumps are dents: the far side's normal, reversed.
        ("behind", lit(bumpy(right).rotated(0.0, 180.0, 0.0)), to_the_right),
    ];
    for (name, actual, expected) in cases {
        let close = actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 2);
        assert!(close, "{name}: got {actual:?}, expected {expected:?}");
    }
}

#[test]
fn cutoff_leaves_holes_in_surfaces_and_shadows() {
    let map = Texture::new(2, 1, vec![[255, 0, 0, 100], [255, 0, 0, 200]]).unwrap();
    let map = map.filter(Filter::Nearest);
    let material = BasicMaterial::new().color_map(map).alpha_mode(AlphaMode::Cutoff(0.5));
    let mut scene = wall_with_light(true);
    // As in `shadows_fall_where_geometry_says`: one unit in front of the wall,
    // so the shadow is one unit to the left, x from -0.75 to -0.25.
    let caster = Mesh::new(PlaneGeometry::new(0.5, 0.5), material);
    let caster = scene.add(caster.at(0.5, 0.0, 1.0));
    let image = render(&scene);
    let at = |x: f32| image.pixel(((x + 1.0) * 32.0) as u32, 32).unwrap();
    let wall = render(&wall_with_light(false)).pixel(32, 32).unwrap();
    assert_eq!((at(0.375), at(0.625)), (wall, RED));
    assert_eq!(at(-0.625), wall);
    assert_close(at(-0.375), Color::linear(0.5 / PI, 0.5 / PI, 0.5 / PI));

    let Material::Basic(material) = &mut scene[caster].mesh_mut().unwrap().material else {
        panic!("not basic")
    };
    material.alpha_mode = AlphaMode::Opaque;
    let image = render(&scene);
    assert_eq!([44, 52].map(|x| image.pixel(x, 32).unwrap()), [RED; 2]);
}

#[test]
fn oversized_textures_are_an_error_that_names_the_object() {
    let texture = Texture::new(1 << 17, 1, vec![WHITE; 1 << 17]).unwrap();
    let mut scene = Scene::new();
    scene.add(square(BasicMaterial::new().color_map(texture)).named("banner"));
    let error = Renderer::new(SIZE, SIZE).unwrap().render(&scene, &camera());
    assert!(matches!(error, Err(RenderError::TextureSize { name, .. }) if name == "banner"));
}

#[test]
fn an_unknown_adapter_is_reported_with_the_alternatives() {
    let adapter = "no such adapter".parse().unwrap();
    let error = Renderer::builder(1, 1).adapter(adapter).build().unwrap_err();
    let RenderError::NoAdapter { available, .. } = error else { panic!("{error}") };
    assert!(!available.is_empty());
}

fn mirror() -> StandardMaterial {
    StandardMaterial::new().metalness(1.0).roughness(0.0)
}

#[test]
fn white_surfaces_vanish_in_an_evenly_lit_room() {
    // Whatever they are made of, they send back exactly the light that arrives.
    let light = Color::linear(0.5, 0.5, 0.5);
    for metalness in [0.0, 1.0] {
        for roughness in [0.0, 0.3, 0.6, 1.0] {
            let mut scene = Scene::new();
            scene.background = light;
            scene.environment = Some(Environment::from_fn(|_| Color::WHITE).intensity(0.5));
            let material = StandardMaterial::new().metalness(metalness).roughness(roughness);
            scene.add(Mesh::new(SphereGeometry::new(0.9), material));
            let image = render(&scene);
            for (x, y) in [(32, 32), (12, 32), (32, 8), (45, 45), (5, 32)] {
                assert_close(image.pixel(x, y).unwrap(), light);
            }
        }
    }
}

#[test]
fn a_mirror_shows_what_is_behind_the_camera() {
    let axes = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let colors = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff].map(Color::hex);
    let environment = Environment::from_fn(|d| {
        let nearest = (0..6).max_by(|&a, &b| axes[a].dot(d).total_cmp(&axes[b].dot(d)));
        colors[nearest.unwrap()]
    });
    let mut scene = Scene::new();
    scene.environment = Some(environment);
    scene.add(Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), mirror()));
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    for (axis, color) in axes.into_iter().zip(colors) {
        let position = axis * 5.0;
        let mut camera = OrthographicCamera::new(0.5, 1.0, 0.1, 10.0);
        camera = camera.at(position.x, position.y, position.z).looking_at(0.0, 0.0, 0.0);
        assert_close(centre(&renderer.render_image(&scene, &camera).unwrap()), color);
    }
}

#[test]
fn a_rough_wall_gets_half_the_light_of_half_a_sky() {
    let above = |d: Vec3| if d.y > 0.0 { Color::WHITE } else { Color::BLACK };
    let mut scene = Scene::new();
    scene.environment = Some(Environment::from_fn(above));
    scene.add(square(StandardMaterial::new()));
    let [r, ..] = centre(&render(&scene));
    let [expected, ..] = Color::linear(0.5, 0.5, 0.5).to_srgb8();
    assert!(r.abs_diff(expected) <= 3, "got {r}, expected {expected}");
}

#[test]
fn an_environment_can_change_and_be_removed() {
    let mut scene = Scene::new();
    scene.add(square(mirror()));
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    for color in [Some(0xff0000), Some(0x0000ff), None] {
        scene.environment = color.map(|color| Environment::from_fn(|_| Color::hex(color)));
        let expected = color.map_or(Color::BLACK, Color::hex);
        assert_close(centre(&renderer.render_image(&scene, &camera()).unwrap()), expected);
    }
}

#[test]
fn neutral_tone_mapping_compresses_highlights() {
    // Khronos' formula by hand. Below 0.8 only 0.04 is subtracted; beyond it, 2 becomes
    // 1 - 0.24^2 / (1.96 + 0.24 - 0.76) = 0.96.
    for (light, expected) in [(0.5, 0.46), (2.0, 0.96)] {
        let mut scene = Scene::new();
        scene.tone_mapping = ToneMapping::Neutral;
        scene.add(square(StandardMaterial::new()));
        scene.add(AmbientLight::new(Color::WHITE, PI * light));
        assert_close(centre(&render(&scene)), Color::linear(expected, expected, expected));
    }
    let mut scene = Scene::new();
    scene.tone_mapping = ToneMapping::Neutral;
    scene.add(square(BasicMaterial::new().color(0x44aa88)));
    assert_close(centre(&render(&scene)), Color::hex(0x44aa88));
}

#[test]
fn many_equal_meshes_keep_their_own_places_and_colours() {
    // 16 x 16 squares, of which one draw can have 64. One in five is out of view, which
    // must not shift the others.
    let mut scene = Scene::new();
    let geometry = Geometry::from(PlaneGeometry::new(1.0, 1.0));
    let color = |i: u32| 0x0080ff ^ (i * 0x010301);
    for i in 0..256 {
        let material = BasicMaterial::new().color(color(i));
        let (x, y) = ((i % 16) as f32 - 7.5, 7.5 - (i / 16) as f32);
        let away = if i % 5 == 0 { 100.0 } else { 0.0 };
        scene.add(Mesh::new(geometry.clone(), material).at(x + away, y, 0.0));
    }
    let camera = OrthographicCamera::new(16.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
    let mut renderer = Renderer::builder(64, 64)
        .quality(Quality { samples: 1, ..Quality::STANDARD })
        .build()
        .unwrap();
    let image = renderer.render_image(&scene, &camera).unwrap();
    for i in 0..256 {
        let hex = if i % 5 == 0 { 0 } else { color(i) };
        let [_, r, g, b] = hex.to_be_bytes();
        // Each square is 4 pixels wide.
        let actual = image.pixel(i % 16 * 4 + 1, i / 16 * 4 + 2).unwrap();
        assert_eq!(actual, [r, g, b, 255], "square {i}");
    }
}

#[test]
fn objects_out_of_view_cast_shadows_into_it() {
    // Light at 45 degrees from the right, so a square at x = 3 and z = 3 shades x = 0.
    // The camera sees x from -1 to 1.
    let mut scene = Scene::new();
    let light = DirectionalLight::new(Color::WHITE, 2.0).cast_shadow(true);
    scene.add(light.at(5.0, 0.0, 5.0).looking_at(0.0, 0.0, 0.0));
    let wall = Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new());
    scene.add(wall);
    assert!(centre(&render(&scene))[0] > 100);
    let blocker = Mesh::new(PlaneGeometry::new(1.0, 1.0), StandardMaterial::new());
    scene.add(blocker.at(3.0, 0.0, 3.0));
    let image = render(&scene);
    assert_eq!(centre(&image)[0], 0);
    // At x = -0.75 the light passes the blocker, which ends at x = 2.5.
    assert!(image.pixel(SIZE / 8, SIZE / 2).unwrap()[0] > 100);
}

/// An upright tube from y = -1 to 1 that follows two joints, one half way up, with a
/// gradual transition. Returns the upper joint.
fn tube(scene: &mut Scene, material: impl Into<Material>) -> ObjectId {
    let tube = Geometry::from(CylinderGeometry::new(0.25, 0.25, 2.0).segments(12));
    // The cylinder has no vertices between its ends, so stack some.
    let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..10 {
        let first = positions.len() as u32;
        let height = |y: f32| (y + 1.0) * 0.1 - 1.0 + i as f32 * 0.2;
        positions.extend(tube.positions().iter().map(|&[x, y, z]| [x, height(y), z]));
        normals.extend_from_slice(tube.normals());
        indices.extend(tube.indices().iter().map(|index| index + first));
    }
    let upper = |y: f32| (y * 2.0 + 0.5).clamp(0.0, 1.0);
    let weights = positions.iter().map(|p| [0.0, 1.0 - upper(p[1]), upper(p[1]), 0.0]).collect();
    let joints = vec![[9, 0, 1, 9]; positions.len()];
    let geometry = BufferGeometry::new(positions)
        .normals(normals)
        .indices(indices)
        .influences(joints, weights);

    let mut mesh = Mesh::new(geometry.build().unwrap(), material);
    let lower = scene.add(Object3D::group().at(0.0, -1.0, 0.0));
    let upper = scene.add_child(lower, Object3D::group().at(0.0, 1.0, 0.0)).unwrap();
    for (object, y) in [(lower, 1.0), (upper, 0.0)] {
        let joint_from_mesh = math::Mat4::from_translation(Vec3::Y * y);
        mesh.joints.push(Joint { object, joint_from_mesh });
    }
    // Where the mesh itself is does not matter.
    scene.add(mesh.at(7.0, 7.0, 7.0));
    upper
}

#[test]
fn bent_meshes_are_where_rays_find_them() {
    let mut scene = Scene::new();
    // More than fit in one row of the texture with joints.
    for i in 0..150 {
        let upper = tube(&mut scene, BasicMaterial::new().color(0x010203 * (i + 1)));
        scene[upper].transform.set_euler(0.3, 0.0, 1.2);
        let lower = scene.parent(upper).unwrap();
        scene[lower].transform.position.x = -1.5 + i as f32 * 0.02;
        scene[lower].transform.position.z = i as f32 * -0.05;
    }
    let camera = OrthographicCamera::new(4.0, 1.0, 0.1, 20.0).at(0.0, 0.0, 8.0);
    let size = SIZE * 2;
    let mut renderer = Renderer::builder(size, size)
        .quality(Quality { samples: 1, ..Quality::STANDARD })
        .build()
        .unwrap();
    let image = renderer.render_image(&scene, &camera).unwrap();
    let (mut wrong, mut seen) = (0, std::collections::HashSet::new());
    // Not every pixel, because that takes minutes.
    let mut looked = 0;
    for (i, pixel) in image.pixels().iter().enumerate().step_by(37) {
        looked += 1;
        let at = |i: usize| (i as f32 + 0.5) / size as f32;
        let hits = scene.raycast(&camera.ray(at(i % size as usize), at(i / size as usize)));
        let color = hits.first().map_or(Color::BLACK, |hit| {
            seen.insert(hit.object);
            scene[hit.object].mesh().unwrap().material.color()
        });
        let [r, g, b] = color.to_srgb8();
        wrong += usize::from(*pixel != [r, g, b, 255]);
    }
    assert!(seen.len() > 40, "{} seen", seen.len());
    // Rounding may decide pixels on the many edges.
    assert!(wrong * 100 <= looked, "{wrong} of {looked} pixels differ");
}

#[test]
fn bent_meshes_are_lit_and_cast_shadows_as_they_are() {
    let light = |scene: &mut Scene, shadow| {
        let light = DirectionalLight::new(Color::WHITE, 2.0).cast_shadow(shadow);
        scene.add(light.at(0.0, 0.0, 5.0).looking_at(0.0, 0.0, 0.0));
    };
    // The upper half leans back by 60 degrees, so it gets half the light. It is seen
    // where y = cos 60 * 0.75, and scale must not matter.
    let mut scene = Scene::new();
    light(&mut scene, false);
    let upper = tube(&mut scene, StandardMaterial::new());
    scene[upper].transform.set_euler(-PI / 3.0, 0.0, 0.0);
    scene[upper].transform.scale = Vec3::new(1.0, 1.0, 0.5);
    let image = render(&scene);
    // White surfaces: light * (0.96 + reflections) / PI * cos; compare with a plain
    // square that leans the same way.
    let mut plain = Scene::new();
    light(&mut plain, false);
    plain.add(square(StandardMaterial::new()).rotated(-60.0, 0.0, 0.0));
    let expected = centre(&render(&plain));
    let actual = image.pixel(SIZE / 2, SIZE / 2 - 14).unwrap();
    assert!(actual[0].abs_diff(expected[0]) <= 2, "{actual:?} instead of {expected:?}");

    // Bent to the right, it shades a wall to the right, and no longer above.
    let mut scene = Scene::new();
    light(&mut scene, true);
    let upper = tube(&mut scene, StandardMaterial::new());
    let lower = scene.parent(upper).unwrap();
    scene[lower].transform.position.z = 6.0;
    scene[upper].transform.set_euler(0.0, 0.0, -PI / 2.0);
    scene.add(Mesh::new(PlaneGeometry::new(4.0, 4.0), StandardMaterial::new()));
    // The camera is between tube and wall.
    let image = render(&scene);
    let dark = |x: f32, y: f32| {
        let pixel = |v: f32| ((v + 1.0) * SIZE as f32 / 2.0) as u32;
        image.pixel(pixel(x), pixel(-y)).unwrap()[0] < 10
    };
    assert_eq!([dark(0.75, 0.0), dark(0.0, 0.75), dark(0.0, -0.75)], [true, false, true]);
}

#[test]
fn rays_hit_exactly_what_is_drawn() {
    // Every mesh has its own colour, so the picture tells which one is where.
    let hole = Texture::new(2, 2, vec![[255; 4], [255, 255, 255, 0], [255; 4], [255; 4]]).unwrap();
    let hole = hole.filter(Filter::Nearest).repeat(2.0, 1.5);
    let material = |i: u32| BasicMaterial::new().color(0x202020 * i + 0x11);
    let mut scene = Scene::new();
    let parent = scene.add(Object3D::group().rotated(10.0, 30.0, 5.0).scaled(1.2, 0.9, 1.0));
    let fence = material(1).color_map(hole).alpha_mode(AlphaMode::Cutoff(0.5));
    let mirrored = Mesh::new(TorusGeometry::new(0.6, 0.2), material(3));
    let from_behind = Mesh::new(PlaneGeometry::new(3.0, 3.0), material(4));
    for object in [
        Mesh::new(PlaneGeometry::new(1.5, 1.5), fence).at(0.3, 0.2, 1.0),
        Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), material(2)).at(-0.6, 0.0, 0.0),
        mirrored.at(0.6, -0.4, 0.2).scaled(-1.0, 1.0, 1.5),
        from_behind.at(0.0, 0.0, 1.5).rotated(0.0, 180.0, 0.0),
        Mesh::new(ConeGeometry::new(0.7, 1.4), material(5)).at(0.2, 0.7, -0.5),
        // Cut off by the near plane, then by the far plane.
        Mesh::new(SphereGeometry::new(0.5), material(6)).at(-1.4, -0.4, 2.0),
        Mesh::new(BoxGeometry::new(9.0, 9.0, 2.0), material(7)).at(4.0, 0.0, -4.0),
    ] {
        scene.add_child(parent, object).unwrap();
    }
    let perspective = PerspectiveCamera::new(50.0, 1.0, 2.0, 7.0);
    let orthographic = OrthographicCamera::new(4.0, 1.0, 2.0, 7.0);
    let cameras: [Box<dyn Camera>; 2] = [
        Box::new(perspective.at(0.5, 1.0, 4.5).looking_at(0.0, 0.0, 0.0)),
        Box::new(orthographic.at(0.5, 1.0, 4.5).looking_at(0.0, 0.0, 0.0)),
    ];
    let mut renderer = Renderer::builder(SIZE * 2, SIZE * 2)
        .quality(Quality { samples: 1, ..Quality::STANDARD })
        .build()
        .unwrap();
    for camera in cameras {
        let image = renderer.render_image(&scene, &*camera).unwrap();
        let mut seen = std::collections::HashSet::new();
        let mut wrong = 0;
        for y in 0..SIZE * 2 {
            for x in 0..SIZE * 2 {
                let at = |pixel| (pixel as f32 + 0.5) / (SIZE * 2) as f32;
                let hits = scene.raycast(&camera.ray(at(x), at(y)));
                let color = hits.first().map_or(Color::BLACK, |hit| {
                    seen.insert(hit.object);
                    scene[hit.object].mesh().unwrap().material.color()
                });
                let [r, g, b] = color.to_srgb8();
                wrong += u32::from(image.pixel(x, y) != Some([r, g, b, 255]));
            }
        }
        // All but the one that faces away. Rounding may decide pixels on edges.
        assert_eq!(seen.len(), 6);
        assert!(wrong <= 8, "{wrong} of {} pixels differ", SIZE * SIZE * 4);
    }
}

/// The middle of a square with one colour in its light map.
fn light_mapped(material: StandardMaterial, light: [u8; 4]) -> Mesh {
    square(material.color(Color::linear(0.5, 0.2, 0.0)).light_map(pixel(light)))
}

#[test]
fn light_maps_replace_ambient_light() {
    for (ambient, environment) in [(0.0, false), (2.0, false), (0.0, true)] {
        let mut scene = Scene::new();
        // White stands for a light of 2.
        let material = StandardMaterial::new().light_map_intensity(2.0);
        scene.add(light_mapped(material, [255, 188, 0, 255]));
        scene.add(AmbientLight::new(0xffffff, ambient));
        if environment {
            // Only its reflections may be added: what a black surface shows.
            scene.environment = Some(Environment::sky(0xffffff, 0xffffff, 0xffffff));
        }
        let mut shine = 0.0;
        if environment {
            let mut black = Scene::new();
            black.environment = scene.environment.clone();
            black.add(square(StandardMaterial::new().color(Color::BLACK)));
            shine = f32::from(centre(&render(&black))[2]) / 255.0;
            shine = Color::srgb(shine, 0.0, 0.0).r;
            assert!(shine > 0.01 && shine < 0.1, "{shine}");
        }
        // sRGB 188 is half the light of white.
        let light = |color: f32, light: f32| color * light * 2.0 / PI + shine;
        let half = Color::hex(188).b;
        let expected = Color::linear(light(0.5, 1.0), light(0.2, half), shine);
        assert_close(centre(&render(&scene)), expected);
    }
}

#[test]
fn baked_lights_add_only_shine_to_light_maps() {
    for baked in [false, true] {
        let mut scene = Scene::new();
        scene.add(light_mapped(StandardMaterial::new(), [255; 4]).at(-0.5, 0.0, 0.0));
        // Without a light map, being baked changes nothing.
        let plain = StandardMaterial::new().color(Color::linear(0.5, 0.2, 0.0));
        scene.add(square(plain).at(0.5, 0.0, 0.0));
        let light = DirectionalLight::new(0xffffff, 1.0).baked(baked);
        scene.add(light.at(0.0, 0.0, 9.0).looking_at(0.0, 0.0, 0.0));
        let image = render(&scene);
        // White shows the surface in its own colour by default.
        let live = |albedo| if baked { head_on(0.0, 1.0) } else { head_on(albedo, 1.0) };
        let expected = Color::linear(0.5 + live(0.5), 0.2 + live(0.2), live(0.0));
        assert_close(image.pixel(SIZE / 4, SIZE / 2).unwrap(), expected);
        let expected = Color::linear(head_on(0.5, 1.0), head_on(0.2, 1.0), head_on(0.0, 1.0));
        assert_close(image.pixel(SIZE * 3 / 4, SIZE / 2).unwrap(), expected);
    }
}

#[test]
fn light_maps_have_their_own_coordinates() {
    let corners = vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
    let halves = |left, right| {
        let texture = Texture::new(2, 1, vec![left, right]).unwrap();
        texture.filter(Filter::Nearest).wrap(Wrap::Clamp)
    };
    let (red, white) = ([255, 0, 0, 255], [255; 4]);
    let black = [0, 0, 0, 255];
    let material =
        StandardMaterial::new().color_map(halves(white, red)).light_map(halves(white, black));
    // The colour map covers the square; the light map is turned around.
    let across = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let back = vec![[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let geometry = BufferGeometry::new(corners).uvs(across).indices(vec![0, 1, 2, 0, 2, 3]);
    let draw = |geometry: BufferGeometry| {
        let mut scene = Scene::new();
        scene.add(Mesh::new(geometry.build().unwrap(), material.clone()));
        let image = render(&scene);
        [SIZE / 4, SIZE * 3 / 4].map(|x| image.pixel(x, SIZE / 2).unwrap())
    };
    assert_eq!(draw(geometry.clone()), [white, black], "without its own, those of other maps");
    assert_eq!(draw(geometry.light_uvs(back)), [black, red]);
}

#[test]
fn anisotropy_keeps_lines_apart_at_shallow_angles() {
    // Stripes that run away from the camera, two pixels black and two white.
    let stripes: Vec<_> =
        (0..64 * 64).map(|i| if i % 64 / 2 % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] }).collect();
    let map = Texture::new(64, 64, stripes).unwrap();
    let contrast = |quality| {
        let mut scene = Scene::new();
        // As wide as the view, so that a pixel of one is a pixel of the other. Upwards
        // about 6 pixels of the texture share one of the picture, and all of
        // a stripe disappears if as many are blended sideways.
        let floor =
            Mesh::new(PlaneGeometry::new(2.0, 2.0), BasicMaterial::new().color_map(map.clone()));
        scene.add(floor.rotated(-80.0, 0.0, 0.0));
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        let row = (8..SIZE - 8).map(|x| image.pixel(x, SIZE / 2).unwrap()[0]);
        let range = row.clone().max().unwrap() - row.min().unwrap();
        (renderer.quality().anisotropy, range)
    };
    let (_, blurred) = contrast(Quality::STANDARD);
    let (anisotropy, sharp) = contrast(Quality::HIGH);
    assert!(blurred < 60, "{blurred}");
    assert!(anisotropy == 1 || sharp > 200, "{sharp}");
}

#[test]
fn shadows_stay_in_place_at_any_quality() {
    let mut scene = wall_with_light(true);
    let caster = Mesh::new(PlaneGeometry::new(0.5, 0.5), BasicMaterial::new());
    scene.add(caster.at(0.5, 0.25, 1.0));
    for quality in [Quality::FAST, Quality::HIGH] {
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        // In the middle of the shadow, and to the left of it; see
        // `shadows_fall_where_geometry_says`.
        let dark = 0.5 / PI;
        assert_close(image.pixel(SIZE / 4, SIZE * 3 / 8).unwrap(), Color::linear(dark, dark, dark));
        let lit = render(&wall_with_light(false)).pixel(2, SIZE * 3 / 8);
        assert_eq!(image.pixel(2, SIZE * 3 / 8), lit);
    }
}

/// Decodes a grey pixel.
fn grey(pixel: [u8; 4]) -> f32 {
    let value = f32::from(pixel[0]) / 255.0;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

#[test]
fn soft_shadows_spread_with_distance() {
    let lit = render(&wall_with_light(false));
    // The light comes at 45 degrees, so the shadow of an edge at x = distance - 0.5 and
    // `distance` in front of the wall is around x = -0.5.
    for distance in [1.0, 0.1] {
        let mut scene = wall_with_light(true);
        let caster = Mesh::new(PlaneGeometry::new(2.0, 6.0), BasicMaterial::new());
        scene.add(caster.at(distance + 0.5, 0.0, distance));
        for object in scene.traverse().map(|visit| visit.id).collect::<Vec<_>>() {
            if let ObjectKind::Light(Light::Directional(light)) = &mut scene[object].kind {
                light.angular_size = 2.0 * 0.1_f32.atan().to_degrees();
            }
        }
        // Ambient light would be dimmed near the caster.
        let quality = Quality { occlusion_samples: 0, ..Quality::HIGH };
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        // Light travels sqrt(2) * distance from the edge to the wall and spreads by a tenth
        // of that. The wall is at 45 degrees to it, which makes that sqrt(2) times wider.
        let spread = 0.2 * distance;
        for x in 0..SIZE / 2 - 4 {
            let from_edge = ((x as f32 + 0.5) / 32.0 - 1.0) + 0.5;
            // From here on, the caster hides the wall.
            if from_edge > distance - 0.03 {
                break;
            }
            // The part of a disc on one side of a line.
            let t = (-from_edge / spread).clamp(-1.0, 1.0);
            let visible = 0.5 + (t * (1.0 - t * t).sqrt() + t.asin()) / PI;
            // Pixels differ a little on purpose, but not on average.
            let rows = SIZE as f32;
            let actual = (0..SIZE).map(|y| grey(image.pixel(x, y).unwrap())).sum::<f32>() / rows;
            let (dark, light) = (0.5 / PI, grey(lit.pixel(x, SIZE / 2).unwrap()));
            let expected = dark + (light - dark) * visible;
            // A pixel is wider than half of the narrow shadow's edge.
            let tolerance = if from_edge.abs() < 0.04 && distance < 1.0 { 0.15 } else { 0.01 };
            assert!(
                (actual - expected).abs() < tolerance,
                "{actual} instead of {expected} at column {x}, distance {distance}"
            );
        }
    }
}

#[test]
fn wide_lights_do_not_make_surfaces_shadow_themselves() {
    for angle in [0.0, 30.0, 60.0, 80.0, 85.0] {
        let lit = |cast_shadow| {
            let mut scene = Scene::new();
            scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
            let light = DirectionalLight::new(0xffffff, 3.0).cast_shadow(cast_shadow);
            scene.add(light.angular_size(20.0).rotated(angle, angle / 2.0, 0.0));
            let renderer = Renderer::builder(SIZE, SIZE).quality(Quality::HIGH).build();
            renderer.unwrap().render_image(&scene, &camera()).unwrap()
        };
        assert_eq!(lit(true), lit(false), "at {angle} degrees");
    }
}

fn uniform_grey(light: f32) -> Scene {
    let mut scene = Scene::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
    scene.add(AmbientLight::new(Color::WHITE, PI * light));
    scene
}

#[test]
fn exposure_and_film_change_lit_surfaces_only() {
    let mut scene = uniform_grey(0.25);
    scene.look.exposure = 2.0;
    assert_close(centre(&render(&scene)), Color::linear(0.5, 0.5, 0.5));

    // The curve at 1 is (1.0245786 - 0.000090537) / (0.983729 + 0.432951 + 0.238081), and
    // its matrices keep greys as they are.
    scene.look.exposure = 4.0;
    scene.tone_mapping = ToneMapping::Film;
    assert_close(centre(&render(&scene)), Color::linear(0.6191, 0.6191, 0.6191));

    let mut scene = Scene::new();
    scene.tone_mapping = ToneMapping::Film;
    scene.look.exposure = 4.0;
    scene.background = Color::hex(0x44aa88);
    assert_close(centre(&render(&scene)), Color::hex(0x44aa88));
    scene.add(square(BasicMaterial::new().color(0xaa4488)));
    assert_close(centre(&render(&scene)), Color::hex(0xaa4488));
}

#[test]
fn bloom_adds_the_light_around() {
    // Where everything is 0.5, so is its average, at the edges too. What is left to white
    // shrinks by exp(-0.4 * 0.5) = 0.81873.
    let mut scene = Scene::new();
    scene.background = Color::linear(0.5, 0.5, 0.5);
    scene.look = Look::new().bloom(0.4);
    let value = 1.0 - 0.5 * 0.81873;
    for samples in [1, 4] {
        let quality = Quality { samples, ..Quality::STANDARD };
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        for (x, y) in [(0, 0), (SIZE / 2, SIZE / 2), (SIZE - 1, 3)] {
            assert_close(image.pixel(x, y).unwrap(), Color::linear(value, value, value));
        }
    }
}

#[test]
fn lamps_glow_in_their_own_colour_as_bright_as_they_are() {
    let glow = |strength: f32, light_map: bool, opacity: f32| {
        let mut scene = Scene::new();
        scene.tone_mapping = ToneMapping::Film;
        scene.look = Look::new().bloom(0.05);
        let mut lamp = StandardMaterial::new()
            .color(Color::BLACK)
            .emissive(Color::linear(strength, 0.0, 0.0))
            .opacity(opacity);
        if light_map {
            lamp = lamp.light_map(Texture::new(1, 1, vec![WHITE]).unwrap());
        }
        scene.add(Mesh::new(PlaneGeometry::new(0.5, 0.5), lamp));
        // Just outside the lamp, whose edge is at 0.25.
        render(&scene).pixel(SIZE / 2 + 10, SIZE / 2).unwrap()
    };
    let [dim, bright] = [1.0, 20.0].map(|strength| glow(strength, false, 1.0));
    // On black, light nearly adds up: 20 times as much, but for what turns to white.
    let ratio = grey(bright) / grey(dim);
    assert!((12.0..=20.0).contains(&ratio), "{ratio}: {dim:?}, {bright:?}");
    assert_eq!(bright[1..], [0, 0, 255]);
    assert_eq!(glow(20.0, true, 1.0), bright);
    // Half of a lamp's light is as much as that of a lamp half as strong.
    let (half, weaker) = (glow(20.0, false, 0.5), glow(10.0, false, 1.0));
    assert!(half[0].abs_diff(weaker[0]) <= 1, "{half:?}, {weaker:?}");
}

#[test]
fn vignettes_darken_corners() {
    let mut scene = Scene::new();
    scene.background = Color::WHITE;
    scene.look = Look::new().vignette(0.5);
    let image = render(&scene);
    assert_eq!(centre(&image), WHITE);
    // The middle of the first pixel is 0.4921875 from the centre both ways:
    // 1 - 0.5 * 2 * (2 * 0.4921875^2) = 0.5155.
    let corner = Color::linear(0.5155, 0.5155, 0.5155);
    for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
        assert_close(image.pixel(x, y).unwrap(), corner);
    }
}

#[test]
fn grain_is_even_and_repeatable() {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x808080);
    scene.look = Look::new().grain(0.1);
    let image = render(&scene);
    assert_eq!(image.pixels(), render(&scene).pixels());
    let values: Vec<f32> = image.pixels().iter().map(|p| f32::from(p[0]) - 128.0).collect();
    let count = values.len() as f32;
    let mean = values.iter().sum::<f32>() / count;
    let deviation = (values.iter().map(|v| v * v).sum::<f32>() / count).sqrt();
    // The sum of two even numbers from -0.5 to 0.5 deviates by 1 / sqrt(6) = 0.408.
    assert!(mean.abs() < 0.5, "{mean}");
    assert!((deviation - 0.408 * 25.5).abs() < 0.4, "{deviation}");
    assert!(values.iter().all(|v| v.abs() <= 26.0));
}

#[test]
fn a_look_can_come_and_go_and_be_left_out() {
    let plain = wall_with_light(true);
    let mut scene = plain.clone();
    scene.look = Look::new().bloom(0.2).vignette(0.3).grain(0.05);
    let quality = Quality { film: false, ..Quality::STANDARD };
    let mut fast = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
    let expected = render(&plain);
    assert_eq!(fast.render_image(&scene, &camera()).unwrap(), expected);

    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    let with_look = renderer.render_image(&scene, &camera()).unwrap();
    assert_ne!(with_look, expected);
    assert_eq!(renderer.render_image(&plain, &camera()).unwrap(), expected);
    let mut vignette = plain.clone();
    vignette.look = Look::new().vignette(0.3);
    renderer.render(&vignette, &camera()).unwrap();
    // Other sizes, also tiny ones.
    for size in [1, 7, 100, SIZE] {
        renderer.resize(size, size).unwrap();
        renderer.render(&scene, &camera()).unwrap();
    }
    assert_eq!(renderer.read_image().unwrap(), with_look);
}

/// A texture that is 64 pixels wide and 1 high, with a height for each.
fn heights(height: impl Fn(u32) -> u8) -> Texture {
    let pixels = (0..64).map(|x| [height(x), 0, 0, 255]).collect();
    Texture::new(64, 1, pixels).unwrap().filter(Filter::Nearest).wrap(Wrap::Clamp)
}

#[test]
fn relief_shades_itself_from_every_light() {
    // The right half of a wall lies 0.2 deeper. Light over the edge at 45 degrees leaves
    // the first 0.2 of that dark.
    let wall = StandardMaterial::new().height_map(heights(|x| if x < 32 { 255 } else { 0 }));
    let sun = DirectionalLight::new(0xffffff, 2.0);
    let sun = sun.at(-1.0, 0.0, 1.0).looking_at(0.0, 0.0, 0.0);
    let lamp = PointLight::new(0xffffff, 2.0).at(-0.5, 0.0, 0.5);
    for light in [sun, lamp] {
        let mut scene = Scene::new();
        scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), wall.clone().relief(0.2)));
        scene.add(light);
        let image = render(&scene);
        let at = |x: f32| image.pixel(((x + 1.0) * 32.0) as u32, SIZE / 2).unwrap()[0];
        let values = [-0.9, -0.5, -0.1, 0.08, 0.12, 0.16, 0.25, 0.4, 0.8].map(at);
        assert_eq!(
            values.map(|v| v > 60),
            [true, true, true, false, false, false, true, true, true],
            "{values:?}"
        );
        // The third is near the edge, which is a little soft.
        assert_eq!(values[3..5], [0; 2]);
    }
}

#[test]
fn the_top_of_relief_is_fully_lit() {
    // Nothing is higher than the geometry, so where the relief reaches it, it is as bright as
    // without relief.
    let sun = DirectionalLight::new(0xffffff, 2.0);
    let sun = sun.at(-1.0, 0.5, 1.0).looking_at(0.0, 0.0, 0.0);
    let lamp = PointLight::new(0xffffff, 2.0).at(-0.5, 0.3, 0.5);
    for light in [sun, lamp] {
        let top = StandardMaterial::new().height_map(heights(|_| 255)).relief(0.2);
        let [actual, expected] = [top, StandardMaterial::new()].map(|material| {
            let mut scene = Scene::new();
            scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material));
            scene.add(light.clone());
            render(&scene)
        });
        for (x, y) in [(8, 8), (20, 40), (32, 32), (50, 21)] {
            let [a, b] = [&actual, &expected].map(|image| image.pixel(x, y).unwrap());
            assert!(a[0].abs_diff(b[0]) <= 2, "{a:?} instead of {b:?} at {x}, {y}");
        }
    }
}

#[test]
fn relief_lies_as_deep_as_it_says() {
    // Everything is 0.2 below the geometry. Seen from the right at 45 degrees, that moves
    // the border between two colours by 0.2 * sin 45 = 0.1414 to the right.
    let colors = Texture::new(2, 1, vec![[255, 0, 0, 255], [0, 255, 0, 255]]).unwrap();
    let material = StandardMaterial::new()
        .color_map(colors.filter(Filter::Nearest).wrap(Wrap::Clamp))
        .height_map(heights(|_| 0))
        .relief(0.2);
    let mut scene = Scene::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material));
    scene.add(AmbientLight::new(0xffffff, PI));
    let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(3.0, 0.0, 3.0);
    let camera = camera.looking_at(0.0, 0.0, 0.0);
    let image = Renderer::new(SIZE, SIZE).unwrap().render_image(&scene, &camera).unwrap();
    let at = |x: f32| image.pixel(((x + 1.0) * 32.0) as u32, SIZE / 2).unwrap();
    assert_eq!([at(0.10), at(0.18)], [RED, GREEN]);

    let flat = Quality { relief_samples: 0, ..Quality::STANDARD };
    let mut renderer = Renderer::builder(SIZE, SIZE).quality(flat).build().unwrap();
    let image = renderer.render_image(&scene, &camera).unwrap();
    let at = |x: f32| image.pixel(((x + 1.0) * 32.0) as u32, SIZE / 2).unwrap();
    assert_eq!([at(-0.04), at(0.04)], [RED, GREEN]);
}

#[test]
fn slopes_follow_from_heights() {
    // Each of the 64 pixels is 1/32 wide and 4/255 of the relief higher than the last. For a
    // slope of 30 degrees that takes a relief of tan 30 * (1/32) / (4/255) = 1.1502.
    let light = |scene: &mut Scene| {
        scene.add(DirectionalLight::new(0xffffff, 2.0).at(0.0, 0.0, 5.0).looking_at(0.0, 0.0, 0.0));
    };
    let ramp = StandardMaterial::new().height_map(heights(|x| x as u8 * 4)).relief(1.1502);
    let mut scene = Scene::new();
    light(&mut scene);
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), ramp));
    let mut plain = Scene::new();
    light(&mut plain);
    plain.add(square(StandardMaterial::new()).rotated(0.0, -30.0, 0.0));
    let (actual, expected) = (centre(&render(&scene)), centre(&render(&plain)));
    assert!(actual[0].abs_diff(expected[0]) <= 2, "{actual:?} instead of {expected:?}");
}

fn occluding() -> Renderer {
    let quality = Quality { occlusion_samples: 32, ..Quality::STANDARD };
    Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap()
}

/// A floor and a wall that meet in the middle of the picture, seen from 45 degrees above.
fn corner(material: &StandardMaterial) -> (Scene, OrthographicCamera) {
    let mut scene = Scene::new();
    let plane = |material| Mesh::new(PlaneGeometry::new(8.0, 4.0), material);
    scene.add(plane(material.clone()).at(0.0, 2.0, 0.0));
    scene.add(plane(material.clone()).at(0.0, 0.0, 2.0).rotated(-90.0, 0.0, 0.0));
    let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 20.0).at(0.0, 5.0, 5.0);
    (scene, camera.looking_at(0.0, 0.0, 0.0))
}

#[test]
fn corners_get_half_of_the_light_from_all_around() {
    let (mut scene, camera) = corner(&StandardMaterial::new());
    scene.add(AmbientLight::new(0xffffff, PI));
    // Right in the corner, the wall hides half of what the floor sees, and the other way
    // around. Half of the light is sRGB 188. At a distance x from a wall of height h it is
    // (1 + x / sqrt(x² + h²)) / 2. Pixels look up to a quarter of the picture, h = 0.7, and
    // are averages up to x = 0.11: at most 0.58 of the light, which is sRGB 200.
    scene.occlusion_radius = 100.0;
    let image = occluding().render_image(&scene, &camera).unwrap();
    for y in [31, 32] {
        let value = image.pixel(SIZE / 2, y).unwrap()[0];
        assert!((186..=202).contains(&value), "{value} at {y}");
    }

    scene.occlusion_radius = 0.5;
    let image = occluding().render_image(&scene, &camera).unwrap();
    let at = |y: u32| image.pixel(SIZE / 2, y).unwrap()[0];
    assert!(at(31) < 225 && at(32) < 225);
    // Pixels are 1/32 * sqrt 2 = 0.044 apart on both. Beyond 0.5, the radius, nothing counts.
    for y in [4, 16, 47, 60] {
        assert!(at(y) >= 253, "{} at {y}", at(y));
    }

    // Standard quality leaves it out, as does a radius of 0.
    let plain = Renderer::new(SIZE, SIZE).unwrap().render_image(&scene, &camera).unwrap();
    assert_eq!(plain.pixel(SIZE / 2, 32), Some([255; 4]));
    scene.occlusion_radius = 0.0;
    let image = occluding().render_image(&scene, &camera).unwrap();
    assert_eq!(image.pixel(SIZE / 2, 32), Some([255; 4]));
}

#[test]
fn occlusion_leaves_other_light_alone() {
    // From a light, and from a light map.
    let white = Texture::new(1, 1, vec![[255; 4]]).unwrap();
    for material in [StandardMaterial::new(), StandardMaterial::new().light_map(white)] {
        let (mut scene, camera) = corner(&material);
        if material.light_map.is_none() {
            scene.add(
                DirectionalLight::new(0xffffff, 2.0).at(0.0, 5.0, 5.0).looking_at(0.0, 0.0, 0.0),
            );
            // So little that it cannot be seen, but enough to need occlusion.
            scene.add(AmbientLight::new(0xffffff, 1e-5));
        } else {
            scene.add(AmbientLight::new(0xffffff, 1.0));
        }
        let expected = Renderer::new(SIZE, SIZE).unwrap().render_image(&scene, &camera).unwrap();
        let actual = occluding().render_image(&scene, &camera).unwrap();
        for y in 0..SIZE {
            assert_eq!(actual.pixel(32, y), expected.pixel(32, y), "{y}");
        }
    }
}

#[test]
fn what_is_in_front_is_not_dimmed_by_the_corner_behind_it() {
    let (mut scene, camera) = corner(&StandardMaterial::new());
    scene.add(AmbientLight::new(0xffffff, PI));
    // One that is transparent, and one far in front of the corner.
    let green = StandardMaterial::new().color(0x00ff00);
    for (x, material) in [(-0.5, green.clone().opacity(0.999)), (0.5, green)] {
        let sheet = Mesh::new(PlaneGeometry::new(0.4, 0.4), material);
        scene.add(sheet.at(x, 2.0, 2.0).rotated(-45.0, 0.0, 0.0));
    }
    let image = occluding().render_image(&scene, &camera).unwrap();
    for x in [16, 48] {
        let [red, green, blue, _] = image.pixel(x, 32).unwrap();
        assert!(red < 16 && green >= 253 && blue < 16, "{red} {green} {blue} at {x}");
    }
}

#[test]
fn mirrors_lose_less_light_in_corners_than_matte_surfaces() {
    // White from everywhere, on white that reflects all of it.
    let corner_with = |roughness: f32| {
        let metal = StandardMaterial::new().metalness(1.0).roughness(roughness);
        let (mut scene, camera) = corner(&metal);
        scene.environment = Some(Environment::from_fn(|_| Color::WHITE));
        scene.occlusion_radius = 100.0;
        let image = occluding().render_image(&scene, &camera).unwrap();
        grey(image.pixel(SIZE / 2, 32).unwrap())
    };
    // Between 0.5 and 0.58 of the light gets here; see the test for corners. Seen from 45
    // degrees, a mirror gets sqrt(0.707 + open) - 1 + open of it: 0.60 to 0.71.
    let (matte, mirror) = (corner_with(1.0), corner_with(0.0));
    assert!((0.48..0.61).contains(&matte), "{matte}");
    assert!((0.58..0.74).contains(&mirror), "{mirror}");
}

/// A wall with a lamp in front of it, and something that blocks its light.
fn wall_with_lamp(lamp: PointLight, at: Vec3) -> Scene {
    let mut scene = Scene::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
    scene.add(AmbientLight::new(0xffffff, 0.5));
    scene.add(lamp.at(at.x, at.y, at.z));
    scene
}

fn render_with(quality: Quality, scene: &Scene) -> Image {
    // Ambient light would be dimmed near things.
    let quality = Quality { occlusion_samples: 0, ..quality };
    let renderer = Renderer::builder(SIZE, SIZE).quality(quality).build();
    renderer.unwrap().render_image(scene, &camera()).unwrap()
}

/// Whether a box is on the way between two points.
fn blocks(centre: Vec3, half: f32, from: Vec3, to: Vec3) -> bool {
    let (way, a) = (to - from, centre - from);
    let (one, other) = ((a - half) / way, (a + half) / way);
    let (enter, leave) = (one.min(other).max_element(), one.max(other).min_element());
    enter < leave && leave > 0.0 && enter < 1.0
}

#[test]
fn lamps_cast_shadows_in_all_directions() {
    // Low above the wall, so that most of the wall is to its sides. No two boxes are placed
    // alike, so that a turned or mirrored part would be noticed.
    let lamp_at = Vec3::new(0.02, 0.01, 0.25);
    let boxes = [
        Vec3::new(0.3, 0.08, 0.14),
        Vec3::new(-0.35, 0.12, 0.13),
        Vec3::new(-0.1, 0.3, 0.13),
        Vec3::new(0.07, -0.4, 0.14),
        Vec3::new(0.09, -0.05, 0.1),
    ];
    let half = 0.03;
    let lamp = PointLight::new(0xffffff, 0.3).radius(0.0);
    let lit = render(&wall_with_lamp(lamp, lamp_at));
    let mut scene = wall_with_lamp(lamp.cast_shadow(true), lamp_at);
    for at in boxes {
        let block = Mesh::new(BoxGeometry::new(0.06, 0.06, 0.06), BasicMaterial::new());
        scene.add(block.at(at.x, at.y, at.z));
    }
    let quality = Quality { lamp_shadow_size: 1024, ..Quality::STANDARD };
    let image = render_with(quality, &scene);
    let ambient_only = Color::linear(0.5 / PI, 0.5 / PI, 0.5 / PI);
    let (mut dark, mut bright) = ([0; 5], 0);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
            let wall = Vec3::new(world(x), -world(y), 0.0);
            let hides = |at: &Vec3| {
                ((wall - *at) * Vec3::new(1.0, 1.0, 0.0)).abs().max_element() < half + 0.04
            };
            if boxes.iter().any(hides) {
                continue;
            }
            let blocked =
                |margin: f32| boxes.iter().any(|at| blocks(*at, half + margin, lamp_at, wall));
            let pixel = image.pixel(x, y).unwrap();
            if blocked(-0.008) {
                assert_close(pixel, ambient_only);
                for (dark, at) in dark.iter_mut().zip(&boxes) {
                    *dark += u32::from(blocks(*at, half, lamp_at, wall));
                }
            } else if !blocked(0.008) {
                assert_eq!(Some(pixel), lit.pixel(x, y), "at {wall}");
                bright += 1;
            }
        }
    }
    assert!(
        dark.iter().all(|&count| count >= 5) && bright > 2000,
        "{dark:?} dark, {bright} bright"
    );
}

#[test]
fn spotlights_are_point_lights_within_a_cone() {
    // Aimed at the wall at an angle, so that the light on it is not round.
    let (from, target) = (Vec3::new(-0.4, 0.1, 0.8), Vec3::new(0.2, 0.0, 0.0));
    let point = PointLight::new(0xffffff, 1.0);
    let all = render(&wall_with_lamp(point, from));
    for penumbra in [0.0, 0.5] {
        let mut scene = wall_with_lamp(PointLight::new(0xffffff, 0.0), from);
        let spot = SpotLight::new(0xffffff, 1.0).angle(20.0).penumbra(penumbra);
        scene.add(spot.at(from.x, from.y, from.z).looking_at(target.x, target.y, target.z));
        let image = render(&scene);
        // With half of it as penumbra, it fades between 10 and 20 degrees.
        let (edge, full) = (20f32.to_radians().cos(), (20.0 * (1.0 - penumbra)).to_radians().cos());
        let ambient = 0.5 / PI;
        let (mut inside, mut between, mut outside) = (0, 0, 0);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
                let wall = Vec3::new(world(x), -world(y), 0.0);
                let cosine = (wall - from).normalize().dot((target - from).normalize());
                let pixel = image.pixel(x, y).unwrap();
                let whole = all.pixel(x, y).unwrap();
                if cosine > full + 2e-4 {
                    assert_eq!(pixel, whole, "at {wall}");
                    inside += 1;
                } else if cosine < edge - 2e-4 {
                    assert_close(pixel, Color::linear(ambient, ambient, ambient));
                    outside += 1;
                } else if penumbra > 0.0 {
                    let t = ((cosine - edge) / (full - edge)).clamp(0.0, 1.0);
                    let part = t * t * (3.0 - 2.0 * t);
                    let expected = ambient + (grey(whole) - ambient) * part;
                    assert!((grey(pixel) - expected).abs() < 0.01, "at {wall}");
                    between += 1;
                }
            }
        }
        assert!(inside > 100 && outside > 1000, "{inside} inside, {outside} outside");
        assert!(penumbra == 0.0 || between > 200, "{between} between");
    }
}

#[test]
fn spotlights_cast_the_shadows_of_point_lights() {
    // In each of several ways, so that the cone is in one or more parts of the shadow map.
    let boxes = [Vec3::new(0.25, 0.1, 0.15), Vec3::new(-0.3, -0.2, 0.15), Vec3::new(0.0, 0.0, 0.3)];
    let from = Vec3::new(0.05, 0.02, 0.6);
    for quality in [Quality::STANDARD, Quality::HIGH] {
        for target in [Vec3::ZERO, Vec3::new(0.7, 0.1, 0.0), Vec3::new(-0.9, -0.8, 0.0)] {
            let draw = |spot: bool, cast_shadow: bool| {
                let mut scene = Scene::new();
                scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
                for at in boxes {
                    let block = Mesh::new(BoxGeometry::new(0.1, 0.1, 0.1), BasicMaterial::new());
                    scene.add(block.at(at.x, at.y, at.z));
                }
                if spot {
                    let light = SpotLight::new(0xffffff, 1.0).angle(30.0).cast_shadow(cast_shadow);
                    let light = light.at(from.x, from.y, from.z);
                    scene.add(light.looking_at(target.x, target.y, target.z));
                } else {
                    let light = PointLight::new(0xffffff, 1.0).cast_shadow(cast_shadow);
                    scene.add(light.at(from.x, from.y, from.z));
                }
                render_with(quality, &scene)
            };
            let (spot, point, open) = (draw(true, true), draw(false, true), draw(false, false));
            let (mut lit, mut dark) = (0, 0);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
                    let wall = Vec3::new(world(x), -world(y), 0.0);
                    let cosine = (wall - from).normalize().dot((target - from).normalize());
                    // Boxes are nearer to the light, so they may be in the cone where the wall
                    // is not, but they have no shading.
                    if cosine > 30f32.to_radians().cos() + 1e-3 {
                        let pixel = spot.pixel(x, y);
                        assert_eq!(pixel, point.pixel(x, y), "at {wall}, towards {target}");
                        if pixel == open.pixel(x, y) { lit += 1 } else { dark += 1 }
                    }
                }
            }
            assert!(lit > 50 && dark > 20, "{lit} lit, {dark} dark, towards {target}");
        }
    }
}

#[test]
fn lamps_do_not_make_surfaces_shadow_themselves() {
    for quality in [Quality::FAST, Quality::STANDARD, Quality::HIGH] {
        for height in [0.02, 0.1, 0.4, 2.0] {
            for angle in [0.0, 25.0, 70.0] {
                let lit = |cast_shadow| {
                    let lamp = PointLight::new(0xffffff, height).cast_shadow(cast_shadow);
                    let mut scene = Scene::new();
                    let group = scene.add(Object3D::group().rotated(angle, angle / 3.0, 0.0));
                    let wall = Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new());
                    scene.add_child(group, wall).unwrap();
                    scene.add_child(group, lamp.at(0.1, 0.2, height)).unwrap();
                    render_with(quality, &scene)
                };
                assert_eq!(lit(true), lit(false), "{height} above a wall at {angle} degrees");
            }
        }
    }
}

#[test]
fn shadows_of_lamps_spread_with_distance() {
    // The lamp is 2 in front of the wall and 0.2 in radius. Half way, and nearer to the wall,
    // is a caster whose edge has its shadow at x = -0.5. Light passes it on both sides of the
    // lamp, so that the shadow's edge is as wide as the lamp, times what is behind the
    // caster, divided by what is in front.
    let lamp = PointLight::new(0xffffff, 6.0).radius(0.2);
    let lamp_at = Vec3::new(0.0, 0.0, 2.0);
    let lit = render_with(Quality::HIGH, &wall_with_lamp(lamp, lamp_at));
    for part in [0.5, 0.8] {
        let mut scene = wall_with_lamp(lamp.cast_shadow(true), lamp_at);
        let caster = Mesh::new(PlaneGeometry::new(2.0, 6.0), BasicMaterial::new());
        let edge = -0.5 * part;
        scene.add(caster.at(edge + 1.0, 0.0, 2.0 * (1.0 - part)));
        let image = render_with(Quality::HIGH, &scene);
        let spread = 0.2 * (1.0 - part) / part;
        for x in 0..SIZE / 2 {
            let at = (x as f32 + 0.5) / 32.0 - 1.0;
            // From here on, the caster hides the wall.
            if at > edge - 0.03 {
                break;
            }
            // The part of a disc on one side of a line.
            let t = (-(at + 0.5) / spread).clamp(-1.0, 1.0);
            let visible = 0.5 + (t * (1.0 - t * t).sqrt() + t.asin()) / PI;
            // Pixels differ a little on purpose, but not on average.
            let average = |image: &Image| {
                (0..SIZE).map(|y| grey(image.pixel(x, y).unwrap())).sum::<f32>() / SIZE as f32
            };
            let dark = 0.5 / PI;
            let actual = (average(&image) - dark) / (average(&lit) - dark);
            assert!(
                (actual - visible).abs() < 0.03,
                "{actual} instead of {visible} at {at}, {part} of the way"
            );
        }
    }
}

#[test]
fn light_gets_out_of_glass_that_casts_no_shadow() {
    let lamp = PointLight::new(0xffffff, 1.0);
    let at = Vec3::new(0.0, 0.0, 0.5);
    let with_glass = |lamp: PointLight, blocks: bool| {
        let mut scene = wall_with_lamp(lamp, at);
        let glass = Mesh::new(SphereGeometry::new(0.2), StandardMaterial::new());
        scene.add(glass.cast_shadow(blocks).at(at.x, at.y, at.z));
        render(&scene).pixel(4, 4).unwrap()
    };
    let lit = with_glass(lamp, true);
    assert_eq!(with_glass(lamp.cast_shadow(true), false), lit);
    let dark = with_glass(lamp.cast_shadow(true), true);
    assert_close(dark, Color::linear(0.5 / PI, 0.5 / PI, 0.5 / PI));
    assert_ne!(dark, lit);
}

#[test]
fn a_few_lamps_can_cast_shadows() {
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new()));
    // Each lights a white wall 1 away, seen from the front: intensity / PI, and reflections.
    // The first three are blocked.
    for i in 0..MAX_LAMP_SHADOWS {
        let x = i as f32 * 10.0;
        scene.add(PointLight::new(0xffffff, 1.0).cast_shadow(true).at(x, 0.0, 1.0));
        if x > 0.0 {
            scene.add(square(StandardMaterial::new()).rotated(0.0, 90.0, 0.0).at(
                x - 1.0,
                0.0,
                0.5,
            ));
        }
    }
    let mut alone = Scene::new();
    alone.add(square(StandardMaterial::new()));
    alone.add(PointLight::new(0xffffff, 1.0).at(0.0, 0.0, 1.0));
    assert_eq!(centre(&render(&scene)), centre(&render(&alone)));

    scene.add(PointLight::new(0xffffff, 1.0).cast_shadow(true));
    let error = Renderer::new(SIZE, SIZE).unwrap().render(&scene, &camera());
    assert!(matches!(error, Err(RenderError::TooManyLampShadows { count: 5, max: 4 })));
}

#[test]
fn shadows_follow_relief() {
    // As in `shadows_fall_where_geometry_says`, but the surface is 0.25 below the geometry. The
    // light comes at 45 degrees, so the shadow is that much further to the left: x from -1
    // to -0.5 instead of -0.75 to -0.25.
    let low = Texture::new(1, 1, vec![[0, 0, 0, 255]]).unwrap();
    let mut scene = wall_with_light(true);
    let wall = scene.roots()[0];
    scene[wall].mesh_mut().unwrap().material =
        StandardMaterial::new().height_map(low).relief(0.25).into();
    let lit = render(&scene);
    let caster = Mesh::new(PlaneGeometry::new(0.5, 0.5), BasicMaterial::new());
    scene.add(caster.at(0.5, 0.0, 1.0));
    let image = render(&scene);
    let at = |x: f32| ((x + 1.0) * 32.0) as u32;
    let ambient_only = Color::linear(0.5 / PI, 0.5 / PI, 0.5 / PI);
    for x in [-0.9, -0.6] {
        assert_close(image.pixel(at(x), 32).unwrap(), ambient_only);
    }
    for x in [-0.4, 0.0] {
        assert_eq!(image.pixel(at(x), 32), lit.pixel(at(x), 32));
    }
}
