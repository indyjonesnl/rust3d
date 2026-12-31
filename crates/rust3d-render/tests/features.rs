//! As `render.rs`: small scenes, checked against values worked out by hand. For colours of
//! vertices, fog, clipping, several views and the like.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::f32::consts::PI;

use rust3d_core::{math::Vec3, *};
use rust3d_render::{Image, RenderError, Renderer};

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
