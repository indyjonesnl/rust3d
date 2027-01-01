//! As `render.rs`: small scenes, checked against values worked out by hand. For colours of
//! vertices, fog, clipping, several views and the like.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::f32::consts::PI;

use rust3d_core::{math::Vec3, *};
use rust3d_render::{Image, MAX_VIEWS, Quality, RenderError, Renderer, View, Viewport};

const SIZE: u32 = 64;

/// Sees 2 x 2 world units around the origin, so a pixel is 1/32 wide.
fn camera() -> OrthographicCamera {
    OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0)
}

fn render(scene: &Scene) -> Image {
    Renderer::new(SIZE, SIZE).unwrap().render_image(scene, &camera()).unwrap()
}

fn assert_close(actual: [u8; 4], expected: Color) {
    let [r, g, b] = expected.to_srgb8();
    let close = actual.iter().zip([r, g, b, 255]).all(|(a, e)| a.abs_diff(e) <= 1);
    assert!(close, "got {actual:?}, expected {expected}");
}

/// A 2 x 2 square that fills the view, with a colour for each corner: bottom left, bottom
/// right, top right, top left.
fn painted_square(colors: [Color; 4]) -> BufferGeometry {
    BufferGeometry::new(vec![
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
    ])
    .indices(vec![0, 1, 2, 0, 2, 3])
    .colors(colors.to_vec())
}

#[test]
fn vertex_colors_blend_as_light_and_multiply_the_material() {
    let (left, right) = (Color::linear(1.0, 0.0, 0.5), Color::linear(0.0, 1.0, 0.5));
    let geometry = painted_square([left, right, right, left]).build().unwrap();
    let material = Color::linear(0.8, 0.4, 0.2);
    for lit in [false, true] {
        let mut scene = Scene::new();
        if lit {
            scene.add(Mesh::new(geometry.clone(), StandardMaterial::new().color(material)));
            scene.add(AmbientLight::new(0xffffff, PI));
        } else {
            scene.add(Mesh::new(geometry.clone(), BasicMaterial::new().color(material)));
        }
        let image = render(&scene);
        for x in [0, 13, 32, 63] {
            let t = (x as f32 + 0.5) / 64.0;
            let expected = Color::linear(0.8 * (1.0 - t), 0.4 * t, 0.2 * 0.5);
            assert_close(image.pixel(x, 20).unwrap(), expected);
        }
    }
}

#[test]
fn vertex_colors_work_with_everything_else() {
    // White vertices must change nothing, whatever else a mesh has.
    let white = Texture::new(1, 1, vec![[200, 90, 40, 255]]).unwrap();
    let plain = StandardMaterial::new().color(0x44aa88).roughness(0.4);
    let materials = [
        plain.clone().color_map(white.clone()),
        plain.clone().normal_map(Texture::new(1, 1, vec![[160, 128, 230, 255]]).unwrap()),
        plain.clone().light_map(white.clone()),
        plain.clone().height_map(white),
        plain.opacity(0.5),
    ];
    let shape = |colors: bool, posed: bool| {
        let square = BufferGeometry::new(vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ]);
        let mut square = square.indices(vec![0, 1, 2, 0, 2, 3]).uvs(vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ]);
        if colors {
            square = square.colors(vec![Color::WHITE; 4]);
        }
        if posed {
            square = square.influences(vec![[0; 4]; 4], vec![[1.0, 0.0, 0.0, 0.0]; 4]);
        }
        square.build().unwrap()
    };
    for bloom in [0.0, 0.1] {
        for posed in [false, true] {
            for material in &materials {
                let picture = |colors| {
                    let mut scene = Scene::new();
                    scene.look.bloom = bloom;
                    let joint = scene.add(Object3D::group().at(0.25, 0.0, 0.0));
                    let mut mesh = Mesh::new(shape(colors, posed), material.clone());
                    if posed {
                        let joint_from_mesh = math::Mat4::IDENTITY;
                        mesh.joints = vec![Joint { object: joint, joint_from_mesh }];
                    }
                    scene.add(mesh);
                    scene.add(AmbientLight::new(0xffffff, 1.0));
                    let sun = DirectionalLight::new(0xffffff, 2.0).cast_shadow(true);
                    scene.add(sun.at(1.0, 1.0, 2.0).looking_at(0.0, 0.0, 0.0));
                    render(&scene)
                };
                assert_eq!(
                    picture(true),
                    picture(false),
                    "bloom {bloom}, posed {posed}: {material:?}"
                );
            }
        }
    }
}

#[test]
fn a_tint_colors_only_marked_parts_and_differs_per_object() {
    let paint = Color::linear(0.8, 0.5, 0.4);
    // Unmarked at the left, marked at the right.
    let geometry = painted_square([paint; 4]).tint_mask(vec![0.0, 1.0, 1.0, 0.0]).build().unwrap();
    let material = BasicMaterial::new().color(Color::linear(1.0, 1.0, 0.5));
    let tints = [Color::linear(0.25, 1.0, 0.0), Color::linear(1.0, 0.2, 0.6)];
    let mut scene = Scene::new();
    // One in the upper half and one in the lower.
    for (tint, y) in tints.into_iter().zip([0.5, -0.5]) {
        let mesh = Mesh::new(geometry.clone(), material.clone()).tint(tint);
        scene.add(mesh.at(0.0, y, 0.0).scaled(1.0, 0.5, 1.0));
    }
    let image = render(&scene);
    for (tint, y) in tints.into_iter().zip([16, 48]) {
        for x in [0, 20, 63] {
            let amount = (x as f32 + 0.5) / 64.0;
            let part = |paint: f32, tint: f32| paint * (1.0 - amount + amount * tint);
            let expected = Color::linear(part(0.8, tint.r), part(0.5, tint.g), part(0.2, tint.b));
            assert_close(image.pixel(x, y).unwrap(), expected);
        }
    }
}

#[test]
fn hemisphere_light_follows_the_normal() {
    let (sky, ground) = (Color::linear(0.2, 0.6, 1.0), Color::linear(0.8, 0.3, 0.1));
    let albedo = 0.7;
    // A surface that is turned about X by this many degrees faces up by the sine of that.
    let picture = |tilt: f32, light: Object3D| {
        let mut scene = Scene::new();
        let material = StandardMaterial::new().color(Color::linear(albedo, albedo, albedo));
        scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material).rotated(-tilt, 0.0, 0.0));
        scene.add(light);
        render(&scene).pixel(32, 32).unwrap()
    };
    let expected = |up: f32, intensity: f32| {
        let share = 0.5 * up + 0.5;
        let part = |sky: f32, ground: f32| {
            albedo * intensity / PI * (sky * share + ground * (1.0 - share))
        };
        Color::linear(part(sky.r, ground.r), part(sky.g, ground.g), part(sky.b, ground.b))
    };
    for tilt in [-80.0_f32, -30.0, 0.0, 45.0, 80.0] {
        let light = HemisphereLight::new(sky, ground, 2.5);
        assert_close(picture(tilt, light.into()), expected(tilt.to_radians().sin(), 2.5));
        // Where it is does not matter, which way it is turned does.
        assert_close(
            picture(tilt, light.at(9.0, -5.0, 3.0).rotated(180.0, 0.0, 0.0)),
            expected(-tilt.to_radians().sin(), 2.5),
        );
    }
}

#[test]
fn hemisphere_lights_add_up_and_leave_light_maps_alone() {
    let light = HemisphereLight::new(0xffffff, 0x000000, 1.0);
    let map = Texture::new(1, 1, vec![[0, 0, 0, 255]]).unwrap();
    for (material, expected) in [
        // Half of each, on a wall, and all of the ambient light.
        (StandardMaterial::new(), (0.5 + 0.5 + 0.25) / PI),
        (StandardMaterial::new().light_map(map), 0.0),
    ] {
        let mut scene = Scene::new();
        scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material));
        scene.add(light);
        scene.add(light.rotated(0.0, 0.0, 90.0));
        scene.add(AmbientLight::new(0xffffff, 0.25));
        let color = Color::linear(expected, expected, expected);
        assert_close(render(&scene).pixel(32, 32).unwrap(), color);
    }
}

#[test]
fn fog_hides_by_distance_along_the_view() {
    let (fog, paint) = (Color::linear(0.6, 0.7, 0.9), Color::linear(0.5, 0.1, 0.0));
    // Four stripes at different distances, seen at an angle through a wide lens, so that the
    // distance to the camera itself is another than along the view.
    let camera = PerspectiveCamera::new(90.0, 1.0, 0.1, 100.0);
    let camera = camera.at(3.0, 0.0, 0.0).looking_at(-7.0, 0.0, 0.0);
    let distances = [4.0_f32, 6.0, 9.0, 13.0];
    for (material, base) in [
        (Material::from(BasicMaterial::new().color(paint)), paint),
        // Tone mapping changes the surface but not the fog.
        (StandardMaterial::new().emissive(paint).color(0x000000).into(), film(paint)),
    ] {
        let mut scene = Scene::new();
        scene.tone_mapping = ToneMapping::Film;
        scene.fog = Some(Fog::new(fog, 5.0, 11.0));
        for (i, distance) in (0..).zip(distances) {
            // Each fills a quarter of the width.
            let x = (i as f32 - 1.5) * 0.5 * distance;
            let mesh = Mesh::new(PlaneGeometry::new(0.5 * distance, 9.0), material.clone());
            scene.add(mesh.at(3.0 - distance, 0.0, -x).rotated(0.0, 90.0, 0.0));
        }
        let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
        let image = renderer.render_image(&scene, &camera).unwrap();
        for (i, distance) in (0..).zip(distances) {
            // As three.js: smoothstep.
            let t = ((distance - 5.0) / 6.0).clamp(0.0, 1.0);
            let amount = t * t * (3.0 - 2.0 * t);
            let mix = |a: f32, b: f32| a + (b - a) * amount;
            let expected =
                Color::linear(mix(base.r, fog.r), mix(base.g, fog.g), mix(base.b, fog.b));
            assert_close(image.pixel(8 + i * 16, 30).unwrap(), expected);
        }
    }
}

/// The curve of `ToneMapping::Film`: Stephen Hill's fit of ACES.
fn film(light: Color) -> Color {
    let Color { r, g, b } = light;
    let curve =
        |c: f32| (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.432_951) + 0.238081);
    let x = curve(0.59719 * r + 0.35458 * g + 0.04823 * b);
    let y = curve(0.07600 * r + 0.90834 * g + 0.01566 * b);
    let z = curve(0.02840 * r + 0.13383 * g + 0.83777 * b);
    Color::linear(
        (1.60475 * x - 0.53108 * y - 0.07367 * z).clamp(0.0, 1.0),
        (-0.10208 * x + 1.10813 * y - 0.00605 * z).clamp(0.0, 1.0),
        (-0.00327 * x - 0.07276 * y + 1.07602 * z).clamp(0.0, 1.0),
    )
}

#[test]
fn materials_can_stay_out_of_the_fog() {
    let mut scene = Scene::new();
    scene.background = Color::linear(0.0, 0.0, 1.0);
    // The camera is 5 away, so all of it is in the thickest fog.
    scene.fog = Some(Fog::new(Color::linear(0.0, 0.5, 0.0), 1.0, 4.0));
    let half = |clear: bool| {
        let material = BasicMaterial::new().color(0xff0000).fog(!clear);
        Mesh::new(PlaneGeometry::new(0.5, 1.0), material)
    };
    scene.add(half(true).at(-0.25, 0.0, 0.0));
    scene.add(half(false).at(0.25, 0.0, 0.0));
    let image = render(&scene);
    assert_close(image.pixel(24, 32).unwrap(), Color::linear(1.0, 0.0, 0.0));
    assert_close(image.pixel(40, 32).unwrap(), Color::linear(0.0, 0.5, 0.0));
    // The background has no distance.
    assert_close(image.pixel(2, 2).unwrap(), Color::linear(0.0, 0.0, 1.0));
}

/// A square of 1 x 1.
fn square(material: impl Into<Material>) -> Mesh {
    Mesh::new(PlaneGeometry::new(1.0, 1.0), material)
}

fn centre(scene: &Scene) -> [u8; 4] {
    render(scene).pixel(32, 32).unwrap()
}

#[test]
fn additive_surfaces_add_light_in_any_order() {
    let glow = |color: Color, opacity: f32| {
        square(BasicMaterial::new().color(color).opacity(opacity).alpha_mode(AlphaMode::Add))
    };
    for bloom in [0.0, 1e-6] {
        for swap in [1.0, -1.0] {
            let mut scene = Scene::new();
            scene.look.bloom = bloom;
            scene.background = Color::linear(0.1, 0.1, 0.1);
            scene.add(square(BasicMaterial::new().color(Color::linear(0.0, 0.2, 0.4))));
            scene.add(glow(Color::linear(0.3, 0.1, 0.0), 1.0).at(0.0, 0.0, 1.0));
            scene.add(glow(Color::linear(0.4, 0.4, 0.8), 0.5).at(0.0, 0.0, 1.0 + 0.5 * swap));
            assert_close(centre(&scene), Color::linear(0.5, 0.5, 0.8));
            // Behind something opaque, it does not show.
            scene.add(square(BasicMaterial::new().color(0x336699)).at(0.0, 0.0, 2.0));
            assert_close(centre(&scene), Color::hex(0x336699));
        }
    }
}

#[test]
fn additive_surfaces_fade_away_in_fog() {
    let mut scene = Scene::new();
    // Halfway through the fog at 5 from the camera, and the background is not in it.
    scene.background = Color::linear(0.2, 0.2, 0.2);
    scene.fog = Some(Fog::new(Color::WHITE, 4.0, 6.0));
    let color = Color::linear(0.4, 0.0, 0.0);
    scene.add(square(BasicMaterial::new().color(color).alpha_mode(AlphaMode::Add)));
    assert_close(centre(&scene), Color::linear(0.4, 0.2, 0.2));
}

#[test]
fn glass_fades_in_fog_like_what_is_behind_it() {
    let fog = Color::linear(0.5, 0.6, 0.8);
    let (paint, tint) = (Color::linear(0.8, 0.1, 0.0), Color::linear(0.0, 0.1, 0.1));
    // At 5 from the camera the solid is halfway through the fog. The glass at 4.5 is a quarter
    // of the way, where smoothstep gives 0.25 * 0.25 * (3 - 2 * 0.25) = 0.15625.
    let mix = |a: f32, b: f32, t: f32| a * (1.0 - t) + b * t;
    let seen = |paint, tint, fog| mix(mix(paint, fog, 0.5), mix(tint, fog, 0.15625), 0.5);
    let near = Color::linear(
        seen(paint.r, tint.r, fog.r),
        seen(paint.g, tint.g, fog.g),
        seen(paint.b, tint.b, fog.b),
    );
    for bloom in [0.0, 1e-6] {
        for lit in [false, true] {
            let material = |color: Color, opacity: f32| -> Material {
                if lit {
                    StandardMaterial::new().color(color).opacity(opacity).into()
                } else {
                    BasicMaterial::new().color(color).opacity(opacity).into()
                }
            };
            // Farther away than the fog ends, neither may be seen.
            for (z, expected) in [(0.0, near), (-2.0, fog)] {
                let mut scene = Scene::new();
                scene.look.bloom = bloom;
                scene.background = fog;
                scene.fog = Some(Fog::new(fog, 4.0, 6.0));
                scene.add(AmbientLight::new(0xffffff, PI));
                scene.add(square(material(paint, 1.0)).at(0.0, 0.0, z));
                scene.add(square(material(tint, 0.5)).at(0.0, 0.0, z + 0.5));
                assert_close(centre(&scene), expected);
            }
        }
    }
}

/// The light that fog with `Fog::scatter` sends along +Z, from -5 to `end`, when a lamp of
/// brightness 1 is at the origin and `arrives` tells how much of it gets to each place.
fn light_in_fog(aside: [f32; 2], end: f32, scatter: f32, arrives: impl Fn(Vec3) -> f32) -> f32 {
    let steps = 20_000;
    let length = end + 5.0;
    let sum = (0..steps).map(|i| {
        let z = (i as f32 + 0.5) / steps as f32 * length - 5.0;
        let place = Vec3::new(aside[0], aside[1], -z);
        let distance = place.length();
        // The camera looks along -Z. Light that goes straight on to it travels along +Z.
        let cosine = place.z / distance;
        let phase = 0.75 / (4.0 * PI * (1.25 - cosine).powf(1.5));
        arrives(place) * phase * (-scatter * distance).exp() / (distance * distance)
    });
    sum.sum::<f32>() * length / steps as f32 * scatter
}

#[test]
fn lamps_light_up_fog_around_them() {
    let scatter = 0.1;
    // The camera's near plane is at 4.9 and its far one at -5. Nothing hides the fog itself.
    for (solid, spot, bloom) in
        [(false, false, 0.0), (true, false, 0.0), (false, true, 0.0), (false, false, 1e-6)]
    {
        let mut scene = Scene::new();
        scene.look.bloom = bloom;
        scene.fog = Some(Fog::new(Color::BLACK, 100.0, 200.0).scatter(scatter));
        if solid {
            // Behind the lamp: less fog is seen. It reflects nothing.
            let black = BasicMaterial::new().color(0x000000);
            scene.add(Mesh::new(PlaneGeometry::new(4.0, 4.0), black).at(0.0, 0.0, -0.5));
        }
        if spot {
            // Towards the right, with an edge at 30 degrees.
            let light = SpotLight::new(0xffffff, 3.0).angle(30.0);
            scene.add(light.at(0.0, 0.0, 0.0).looking_at(1.0, 0.0, 0.0));
        } else {
            scene.add(PointLight::new(0xffffff, 3.0));
        }
        let quality = Quality { fog_samples: 64, ..Quality::STANDARD };
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(&scene, &camera()).unwrap();
        for (x, y) in [(44, 32), (60, 20), (10, 50), (32, 8), (50, 33)] {
            let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
            let aside = [world(x), -world(y)];
            let in_cone = |place: Vec3| {
                let inside = place.x / place.length() > 30f32.to_radians().cos();
                f32::from(u8::from(!spot || inside))
            };
            // Counted from the camera on: the near plane is at z = 4.9, which is -4.9 here.
            let end = if solid { 0.5 } else { 5.0 };
            let expected = 3.0 * light_in_fog(aside, end, scatter, in_cone);
            let actual = image.pixel(x, y).unwrap();
            let [want, ..] = Color::linear(expected, expected, expected).to_srgb8();
            assert!(
                actual[..3].iter().all(|a| a.abs_diff(want) <= 4),
                "solid {solid}, spot {spot}, bloom {bloom}: {actual:?}, not {want} at {aside:?}"
            );
        }
    }
}

#[test]
fn things_cast_shadows_in_fog() {
    // A lamp to the left, and a wall right of it that stops its light in the right half.
    let scene = |cast_shadow| {
        let mut scene = Scene::new();
        scene.fog = Some(Fog::new(Color::BLACK, 100.0, 200.0).scatter(0.2));
        scene.add(PointLight::new(0xffffff, 3.0).cast_shadow(cast_shadow).at(-0.5, 0.0, 0.0));
        let wall =
            Mesh::new(BoxGeometry::new(0.05, 8.0, 8.0), BasicMaterial::new().color(0x000000));
        scene.add(wall);
        scene
    };
    let (shaded, open) = (render(&scene(true)), render(&scene(false)));
    for y in [5, 32, 50] {
        for x in [2, 20, 28] {
            assert_eq!(shaded.pixel(x, y), open.pixel(x, y));
        }
        for x in [36, 45, 60] {
            assert_eq!(shaded.pixel(x, y), Some([0, 0, 0, 255]));
            assert!(open.pixel(x, y).unwrap()[0] > 20);
        }
    }
}

#[test]
fn a_frame_tells_when_it_leaves_out_lit_fog() {
    let camera = camera();
    let halves = HALVES.map(|half| View::new(&camera).viewport(half));
    let mut renderer = Renderer::builder(128, 64).build().unwrap();
    let mut scene = Scene::new();
    scene.add(PointLight::new(0xffffff, 1.0));
    scene.fog = Some(Fog::new(0xffffff, 1.0, 9.0));
    renderer.render_views(&scene, &halves).unwrap();
    assert_eq!(renderer.frame_quality(), Quality::STANDARD);
    scene.fog = Some(Fog::new(0xffffff, 1.0, 9.0).scatter(0.1));
    renderer.render_views(&scene, &halves).unwrap();
    let without = Quality { fog_samples: 0, ..Quality::STANDARD };
    assert_eq!(renderer.frame_quality(), without);
    renderer.render(&scene, &camera).unwrap();
    assert_eq!(renderer.frame_quality(), Quality::STANDARD);
}

#[test]
fn depth_write_decides_what_is_hidden_later() {
    // Opaque meshes are drawn in the order in which they were added.
    let scene = |front: BasicMaterial, back: BasicMaterial| {
        let mut scene = Scene::new();
        scene.add(square(front).at(0.0, 0.0, 1.0));
        scene.add(square(back));
        scene
    };
    let (red, blue) = (BasicMaterial::new().color(0xff0000), BasicMaterial::new().color(0x0000ff));
    assert_eq!(centre(&scene(red.clone(), blue.clone())), [255, 0, 0, 255]);
    assert_eq!(centre(&scene(red.depth_write(false), blue.clone())), [0, 0, 255, 255]);

    // Two sides of one transparent mesh, the nearer one first. Only without depth does the
    // farther one show through it.
    let sides = BufferGeometry::new(vec![
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [0.0, 1.0, 1.0],
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]);
    let sides = sides.build().unwrap();
    for (depth_write, expected) in [(false, 0.75), (true, 0.5)] {
        let glass = BasicMaterial::new().opacity(0.5).depth_write(depth_write);
        let mut scene = Scene::new();
        scene.add(Mesh::new(sides.clone(), glass));
        assert_close(centre(&scene), Color::linear(expected, expected, expected));
    }
}

#[test]
fn clip_planes_cut_in_the_world_and_differ_per_object() {
    let geometry = Geometry::from(PlaneGeometry::new(1.0, 1.0));
    let mesh = |planes: &[ClipPlane]| {
        Mesh::new(geometry.clone(), BasicMaterial::new()).clip_planes(planes)
    };
    let mut scene = Scene::new();
    // At the top left, what is right of x = -0.75 stays, and what is below y = 0.75.
    let right = ClipPlane::through(Vec3::new(-0.75, 0.0, 0.0), Vec3::X);
    let below = ClipPlane::through(Vec3::new(0.0, 0.75, 0.0), Vec3::NEG_Y);
    scene.add(mesh(&[right, below]).at(-0.5, 0.5, 0.0));
    // At the bottom right, turned, all four sides are cut to 0.5 x 0.5 around (0.5, -0.5).
    let middle = Vec3::new(0.5, -0.5, 0.0);
    let sides = [Vec3::X, Vec3::Y, Vec3::NEG_X, Vec3::NEG_Y];
    let sides = sides.map(|n| ClipPlane::through(middle - n * 0.25, n));
    scene.add(mesh(&sides).at(0.5, -0.5, 0.0).rotated(0.0, 0.0, 90.0));
    // At the top right, nothing stays.
    scene.add(mesh(&[ClipPlane::new(Vec3::X, -5.0)]).at(0.5, 0.5, 0.0));
    let image = render(&scene);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let world = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
            let (wx, wy) = (world(x), -world(y));
            let first = (-0.75..0.0).contains(&wx) && (0.0..0.75).contains(&wy);
            let second = (0.25..0.75).contains(&wx) && (-0.75..-0.25).contains(&wy);
            let expected = if first || second { [255; 4] } else { [0, 0, 0, 255] };
            assert_eq!(image.pixel(x, y), Some(expected), "at {x}, {y}");
        }
    }

    let many = scene.add(mesh(&[right; 5]).named("many"));
    let error = Renderer::new(SIZE, SIZE).unwrap().render(&scene, &camera());
    assert!(matches!(error, Err(RenderError::TooManyClipPlanes { name, .. }) if name == "many"));
    scene.remove(many);
}

#[test]
fn what_is_cut_off_casts_no_shadow() {
    let solid = Texture::new(1, 1, vec![[255; 4]]).unwrap();
    let cutout = BasicMaterial::new().color_map(solid).alpha_mode(AlphaMode::Cutoff(0.5));
    for posed in [false, true] {
        for material in [BasicMaterial::new(), cutout.clone()] {
            let mut scene = Scene::new();
            scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
            let sun = DirectionalLight::new(0xffffff, 2.0).cast_shadow(true);
            scene.add(sun.at(1.0, 0.0, 1.0).looking_at(0.0, 0.0, 0.0));
            let unshadowed = centre(&scene);
            assert!(unshadowed[0] > 50);

            // One in front of the wall, from x = 0.25 to 0.75, so its shadow is from -0.75 to
            // -0.25. Only its right half stays, and so does that of its shadow.
            let square = [[-0.25, -0.25], [0.25, -0.25], [0.25, 0.25], [-0.25, 0.25]];
            let mut shape = BufferGeometry::new(square.map(|[x, y]| [x, y, 0.0]).to_vec())
                .indices(vec![0, 1, 2, 0, 2, 3]);
            if posed {
                shape = shape.influences(vec![[0; 4]; 4], vec![[1.0, 0.0, 0.0, 0.0]; 4]);
            }
            let place = Object3D::group().at(0.5, 0.0, 1.0);
            let joint = scene.add(place.clone());
            let mut mesh = Mesh::new(shape.build().unwrap(), material)
                .clip_planes([ClipPlane::through(Vec3::new(0.5, 0.0, 0.0), Vec3::X)]);
            if posed {
                mesh.joints = vec![Joint { object: joint, joint_from_mesh: math::Mat4::IDENTITY }];
            }
            let mut object = Object3D::from(mesh);
            if !posed {
                object.transform = place.transform;
            }
            scene.add(object);
            let image = render(&scene);
            // At x = -0.625 and -0.375.
            assert_eq!(image.pixel(12, 32), Some(unshadowed), "posed {posed}");
            assert_eq!(image.pixel(20, 32), Some([0, 0, 0, 255]), "posed {posed}");
        }
    }
}

/// Two views side by side, each of 2 x 2 world units in 64 x 64 pixels.
const HALVES: [Viewport; 2] = [
    Viewport { x: 0, y: 0, width: 64, height: 64 },
    Viewport { x: 64, y: 0, width: 64, height: 64 },
];

fn render_views(scene: &Scene, views: &[View<'_>]) -> Image {
    let mut renderer = Renderer::new(128, 64).unwrap();
    renderer.render_views(scene, views).unwrap();
    renderer.read_image().unwrap()
}

#[test]
fn views_have_their_own_camera_and_surroundings() {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x101010);
    let paint = Color::linear(0.5, 0.0, 0.0);
    let left = scene.add(square(BasicMaterial::new().color(paint)));
    let far = scene.add(Object3D::group().at(100.0, 0.0, 0.0));
    let green = square(BasicMaterial::new().color(Color::linear(0.0, 0.5, 0.0)));
    scene.add_child(far, green).unwrap();
    let there = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(100.0, 0.0, 5.0);
    let here = camera();
    for bloom in [0.0, 1e-6] {
        scene.look.bloom = bloom;
        let fog = Fog::new(Color::linear(0.0, 0.0, 1.0), 4.0, 6.0);
        let image = render_views(
            &scene,
            &[
                View::new(&here).viewport(HALVES[0]).background(0x336699),
                View::new(&there).viewport(HALVES[1]).fog(Some(fog)),
            ],
        );
        for y in 0..64 {
            for x in 0..128 {
                let inside = (16..48).contains(&(x % 64)) && (16..48).contains(&y);
                let expected = match (inside, x < 64) {
                    (true, true) => paint,
                    // Halfway through the fog.
                    (true, false) => Color::linear(0.0, 0.25, 0.5),
                    (false, true) => Color::hex(0x336699),
                    (false, false) => scene.background,
                };
                assert_close(image.pixel(x, y).unwrap(), expected);
            }
        }
        // Hiding a parent hides what is below it, only in that view.
        let image = render_views(
            &scene,
            &[
                View::new(&there).viewport(HALVES[0]).hide([left]),
                View::new(&there).viewport(HALVES[1]).hide([far]),
            ],
        );
        assert_close(image.pixel(32, 32).unwrap(), Color::linear(0.0, 0.5, 0.0));
        assert_close(image.pixel(96, 32).unwrap(), scene.background);
    }
}

#[test]
fn later_views_are_on_top_whatever_is_nearer() {
    let mut scene = Scene::new();
    let near = scene.add(square(BasicMaterial::new().color(0xff0000)).at(0.0, 0.0, 4.0));
    scene.add(square(BasicMaterial::new().color(0x00ff00)));
    let camera = camera();
    let inset = Viewport::new(16, 16, 32, 32);
    let image = render_views(
        &scene,
        &[
            View::new(&camera).viewport(HALVES[0]),
            View::new(&camera).viewport(inset).hide([near]).background(0x0000ff),
        ],
    );
    // The inset covers the red square exactly. Its own square is half as large.
    assert_eq!(image.pixel(18, 18), Some([0, 0, 255, 255]));
    assert_eq!(image.pixel(32, 32), Some([0, 255, 0, 255]));
    assert_eq!(image.pixel(8, 32), Some([0, 0, 0, 255]));
}

#[test]
fn views_can_change_lights_and_share_shadows() {
    let mut scene = Scene::new();
    let white = StandardMaterial::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), white));
    let ambient = scene.add(AmbientLight::new(0xffffff, 1.0));
    let sun = DirectionalLight::new(0xffffff, 2.0);
    let shining = sun.cast_shadow(true);
    let sun_id = scene.add(shining.at(1.0, 0.0, 1.0).looking_at(0.0, 0.0, 0.0));
    let lamp = PointLight::new(0xffffff, 1.0).cast_shadow(true);
    let lamp_id = scene.add(lamp.at(1.0, 0.0, 1.0));
    // Its shadow is around x = -0.5 for the sun; see `what_is_cut_off_casts_no_shadow`.
    let small = Mesh::new(PlaneGeometry::new(0.5, 0.5), BasicMaterial::new());
    let caster = scene.add(small.at(0.5, 0.0, 1.0));
    let camera = camera();

    // Without the lamp, and with the sun one and a half times as bright in the second view.
    let bright = DirectionalLight { intensity: 3.0, ..shining };
    let views = |light: Light| {
        [
            View::new(&camera).viewport(HALVES[0]).hide([lamp_id]),
            View::new(&camera)
                .viewport(HALVES[1])
                .hide([lamp_id, caster])
                .light(ambient, AmbientLight::new(0xffffff, 0.5))
                .light(sun_id, light),
        ]
    };
    let image = render_views(&scene, &views(bright.into()));
    let grey = |light: f32| Color::linear(light, light, light);
    // In the shadow there is only ambient light, also where what casts it is hidden.
    assert_close(image.pixel(16, 32).unwrap(), grey(1.0 / PI));
    assert_close(image.pixel(64 + 16, 32).unwrap(), grey(0.5 / PI));
    // Above it, both suns shine at 45 degrees. Half as much light again, apart from the ambient.
    let linear = |x: u32| {
        let c = f32::from(image.pixel(x, 8).unwrap()[0]) / 255.0;
        ((c + 0.055) / 1.055).powf(2.4)
    };
    let (once, more) = (linear(16) - 1.0 / PI, linear(64 + 16) - 0.5 / PI);
    assert!((more / once - 1.5).abs() < 0.02, "{once}, {more}");
    // Without a shadow of its own, the replaced sun also shines there.
    let image = render_views(&scene, &views(sun.into()));
    assert_eq!(image.pixel(64 + 16, 32), image.pixel(64 + 16, 8));

    // The lamp's shadow is where it is without other views, also as the second one.
    let mut alone = Renderer::new(SIZE, SIZE).unwrap();
    let alone = alone.render_image(&scene, &camera).unwrap();
    let both = [0, 1].map(|i| View::new(&camera).viewport(HALVES[i]));
    let both = render_views(&scene, &both);
    for y in 0..64 {
        for x in 0..64 {
            let expected = alone.pixel(x, y);
            assert_eq!([both.pixel(x, y), both.pixel(x + 64, y)], [expected; 2], "at {x}, {y}");
        }
    }
}

#[test]
fn one_view_is_the_same_as_none() {
    let mut scene = Scene::new();
    scene.background = Color::hex(0x336699);
    scene.environment = Some(Environment::studio());
    scene.add(Mesh::new(SphereGeometry::new(0.7), StandardMaterial::new().roughness(0.3)));
    scene.add(PointLight::new(0xffffff, 3.0).at(1.0, 1.0, 2.0));
    let camera = camera();
    let expected = render(&scene);
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    let whole = Viewport::new(0, 0, SIZE, SIZE);
    for view in [View::new(&camera), View::new(&camera).viewport(whole)] {
        renderer.render_views(&scene, &[view]).unwrap();
        assert_eq!(renderer.read_image().unwrap(), expected);
    }
    // Without the environment's light, only the lamp's is left.
    renderer.render_views(&scene, &[View::new(&camera).environment_intensity(0.0)]).unwrap();
    let dark = renderer.read_image().unwrap();
    scene.environment = None;
    assert_eq!(dark, render(&scene));
}

#[test]
fn unusable_views_are_errors() {
    let (scene, camera) = (Scene::new(), camera());
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    let none = renderer.render_views(&scene, &[]);
    assert!(matches!(none, Err(RenderError::Views { count: 0, .. })));
    let many = vec![View::new(&camera); MAX_VIEWS + 1];
    assert!(matches!(renderer.render_views(&scene, &many), Err(RenderError::Views { .. })));
    renderer.render_views(&scene, &many[1..]).unwrap();
    for (x, width) in [(0, 0), (1, SIZE), (u32::MAX, 2)] {
        let view = View::new(&camera).viewport(Viewport::new(x, 0, width, SIZE));
        let error = renderer.render_views(&scene, &[view]);
        assert!(matches!(error, Err(RenderError::Viewport { width: SIZE, .. })), "{x}, {width}");
    }
}

#[test]
fn shadows_can_be_limited_to_an_area() {
    let mut scene = Scene::new();
    scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), StandardMaterial::new()));
    let sun = DirectionalLight::new(0xffffff, 2.0).cast_shadow(true);
    let sun = scene.add(sun.at(1.0, 0.0, 1.0).looking_at(0.0, 0.0, 0.0));
    // Two squares whose shadows are around (-0.5, 0) and (-0.5, 0.75).
    let square = Geometry::from(PlaneGeometry::new(0.5, 0.5));
    let small = || Mesh::new(square.clone(), BasicMaterial::new());
    scene.add(small().at(0.5, 0.0, 1.0));
    scene.add(small().at(0.5, 0.75, 1.0));
    // And one so far away that the shadow map gets much too coarse.
    scene.add(small().at(0.0, 5000.0, 0.0));
    let lit = 2.0 / 2.0_f32.sqrt() / PI;
    let lit = Color::linear(lit, lit, lit);

    let draw = |scene: &Scene, quality| {
        let mut renderer = Renderer::builder(SIZE, SIZE).quality(quality).build().unwrap();
        let image = renderer.render_image(scene, &camera()).unwrap();
        (image, renderer.draw_calls())
    };
    for quality in [Quality::STANDARD, Quality::HIGH] {
        // Looks at each pixel, except those on the edge of a shadow.
        let check = |scene: &Scene, second: bool| {
            let (image, _) = draw(scene, quality);
            for y in 0..SIZE {
                // Farther right are the squares themselves.
                for x in 0..36 {
                    let at = |i: u32| (i as f32 + 0.5) / 32.0 - 1.0;
                    let (px, py) = (at(x), -at(y));
                    // More than 0 outside the shadow.
                    let outside = |cy: f32| ((px + 0.5).abs() - 0.25).max((py - cy).abs() - 0.25);
                    let distance =
                        if second { outside(0.0).min(outside(0.75)) } else { outside(0.0) };
                    if distance.abs() > 1.0 / 32.0 {
                        let expected = if distance < 0.0 { Color::BLACK } else { lit };
                        assert_close(image.pixel(x, y).unwrap(), expected);
                    }
                }
            }
        };
        let set = |scene: &mut Scene, center: Vec3, half_size: f32| {
            let light = DirectionalLight::new(0xffffff, 2.0).cast_shadow(true);
            scene[sun].kind = ObjectKind::Light(light.shadow_area(center, half_size).into());
        };
        // Seen from the light, the first shadow is 0.31 around the middle at most. The other
        // starts at 0.5, beyond the corners of the area at 0.45.
        set(&mut scene, Vec3::new(-0.5, 0.0, 0.0), 0.32);
        check(&scene, false);
        set(&mut scene, Vec3::ZERO, 3.0);
        check(&scene, true);
        // Nothing casts shadows there.
        set(&mut scene, Vec3::new(0.0, -5000.0, 0.0), 3.0);
        let (image, draws) = draw(&scene, quality);
        assert_close(image.pixel(16, 32).unwrap(), lit);
        // The wall and the squares.
        assert_eq!(draws, 2);
    }
}

#[test]
fn many_small_meshes_take_few_draws() {
    let geometries: Vec<Geometry> = (0..80)
        .map(|i| {
            let shape = Geometry::from(BoxGeometry::new(0.01, 0.01, 0.01 + i as f32 * 1e-4));
            // Some with colours and parts to tint.
            if i % 2 == 0 { shape } else { shape.colored(0x8080ff).tintable(1.0) }
        })
        .collect();
    let mut scene = Scene::new();
    scene.add(AmbientLight::new(0xffffff, 1.0));
    scene.add(HemisphereLight::new(0xffffff, 0x404040, 1.0));
    scene.fog = Some(Fog::new(0xffffff, 1.0, 50.0));
    let sun = DirectionalLight::new(0xffffff, 2.0).cast_shadow(true);
    let sun = sun.shadow_area(Vec3::ZERO, 2.0);
    scene.add(sun.at(1.0, 1.0, 1.0).looking_at(0.0, 0.0, 0.0));
    for i in 0..1500_u32 {
        let shade = (i % 7) as f32 / 7.0;
        let material = StandardMaterial::new().color(Color::linear(shade, 0.5, 1.0 - shade));
        let mesh = Mesh::new(geometries[(i * 37 % 80) as usize].clone(), material);
        let (x, y) = ((i % 50) as f32 / 27.0 - 0.9, (i / 50) as f32 / 17.0 - 0.9);
        scene.add(mesh.tint(Color::linear(1.0, shade, 0.0)).at(x, y, 0.0));
    }
    let mut renderer = Renderer::new(SIZE, SIZE).unwrap();
    renderer.render(&scene, &camera()).unwrap();
    // One for each geometry, in the picture and in the shadow map.
    assert_eq!(renderer.draw_calls(), 160);
    // Each view has its own.
    let camera = camera();
    let half = Viewport::new(0, 0, SIZE / 2, SIZE);
    renderer
        .render_views(&scene, &[View::new(&camera), View::new(&camera).viewport(half)])
        .unwrap();
    assert_eq!(renderer.draw_calls(), 240);
}

#[test]
fn a_frame_tells_when_it_leaves_out_occlusion() {
    let quality = Quality { occlusion_samples: 8, ..Quality::FAST };
    let without = Quality { occlusion_samples: 0, ..quality };
    let mut renderer = Renderer::builder(128, 64).quality(quality).build().unwrap();
    let camera = camera();
    let halves = HALVES.map(|half| View::new(&camera).viewport(half));
    let mut scene = Scene::new();
    scene.add(square(StandardMaterial::new()));

    // Without light from all around there is nothing to leave out.
    renderer.render_views(&scene, &halves).unwrap();
    assert_eq!(renderer.frame_quality(), quality);

    scene.add(AmbientLight::new(0xffffff, 1.0));
    renderer.render_views(&scene, &halves).unwrap();
    assert_eq!((renderer.frame_quality(), renderer.quality()), (without, quality));
    renderer.render(&scene, &camera).unwrap();
    assert_eq!(renderer.frame_quality(), quality);

    scene.occlusion_radius = 0.0;
    renderer.render_views(&scene, &halves).unwrap();
    assert_eq!(renderer.frame_quality(), quality);
}
