//! A machine-readable description of what a camera sees.
//!
//! [`SceneReport`] answers the questions someone staring at a wrong picture
//! asks: what is in the scene, where did it end up in the world, where is it on
//! screen, and is there an obvious reason it cannot be seen?

use std::collections::HashSet;

use glam::{Mat4, Vec3, Vec4};
use serde::Serialize;

use crate::{
    Aabb, AlphaMode, Animation, Camera, Color, Filter, Fog, Lens, Light, Look, MapSlot, Material,
    ObjectKind, Scene, Texture, ToneMapping, Wrap,
};

/// A scene as seen by one camera. Serialises to JSON.
#[derive(Clone, Debug, Serialize)]
pub struct SceneReport {
    /// Background colour.
    pub background: Color,
    /// Light from all around, if there is any.
    pub environment: Option<EnvironmentReport>,
    /// What hides distant objects, if anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fog: Option<Fog>,
    /// How brightness beyond white is shown.
    pub tone_mapping: ToneMapping,
    /// Exposure, bloom, vignette and grain.
    pub look: Look,
    /// What blurs things that are out of focus, if anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// How near things must be to keep light from all around away from each other.
    pub occlusion_radius: f32,
    /// Totals over the whole scene.
    pub totals: Totals,
    /// World-space bounds of all visible meshes.
    pub bounds: Option<BoundsReport>,
    /// The viewpoint.
    pub camera: CameraReport,
    /// How objects move.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<AnimationReport>,
    /// Every object, parents before children.
    pub objects: Vec<ObjectReport>,
    /// Likely mistakes.
    pub warnings: Vec<Warning>,
}

/// Light from all around.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct EnvironmentReport {
    /// Brightness multiplier.
    pub intensity: f32,
}

/// An animation. The rest of the report shows objects as they are at one moment.
#[derive(Clone, Debug, Serialize)]
pub struct AnimationReport {
    /// Its name.
    pub name: String,
    /// Whether it affects the scene: whether its weight is more than 0.
    pub playing: bool,
    /// Length in seconds.
    pub duration: f32,
    /// When it starts, in seconds.
    pub start: f32,
    /// Whether it starts again when it ends.
    pub repeat: bool,
    /// Paths of the objects that it moves.
    pub objects: Vec<String>,
}

impl AnimationReport {
    fn new(animation: &Animation, scene: &Scene) -> Self {
        let mut objects: Vec<_> = animation.tracks.iter().map(|track| track.object).collect();
        // Tracks of one object need not be together.
        let mut seen = HashSet::new();
        objects.retain(|&id| seen.insert(id));
        Self {
            name: animation.name.clone(),
            playing: animation.weight > 0.0,
            duration: animation.duration(),
            start: animation.start,
            repeat: animation.repeat,
            objects: objects.into_iter().filter_map(|id| scene.path(id)).collect(),
        }
    }
}

/// Totals over the whole scene.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Totals {
    /// All objects.
    pub objects: usize,
    /// Meshes, visible or not.
    pub meshes: usize,
    /// Lights, visible or not.
    pub lights: usize,
    /// Triangles in visible meshes.
    pub triangles: usize,
}

/// The viewpoint.
#[derive(Clone, Debug, Serialize)]
pub struct CameraReport {
    /// World position.
    pub position: Vec3Array,
    /// Unit vector the camera looks along.
    pub forward: Vec3Array,
}

/// Three numbers, serialised as an array.
pub type Vec3Array = [f32; 3];

/// A bounding box.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct BoundsReport {
    /// Smallest corner.
    pub min: Vec3Array,
    /// Largest corner.
    pub max: Vec3Array,
}

impl From<Aabb> for BoundsReport {
    fn from(b: Aabb) -> Self {
        Self { min: b.min.to_array(), max: b.max.to_array() }
    }
}

/// One object.
#[derive(Clone, Debug, Serialize)]
pub struct ObjectReport {
    /// Names from the top level down, e.g. `"car/wheel"`; unnamed objects appear
    /// as `#n`, their position among their siblings.
    pub path: String,
    /// `group`, `mesh` or `light`.
    pub kind: &'static str,
    /// Whether the object and all its ancestors are visible.
    pub visible: bool,
    /// Position relative to the parent.
    pub position: Vec3Array,
    /// XYZ Euler angles relative to the parent, in degrees.
    pub rotation: Vec3Array,
    /// Scale relative to the parent.
    pub scale: Vec3Array,
    /// Position in the world.
    pub world_position: Vec3Array,
    /// Present for meshes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshReport>,
    /// Present for lights.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<LightReport>,
}

/// A mesh.
#[derive(Clone, Debug, Serialize)]
pub struct MeshReport {
    /// Kind of geometry, e.g. `box`.
    pub geometry: &'static str,
    /// Vertex count.
    pub vertices: usize,
    /// Triangle count.
    pub triangles: usize,
    /// Whether its vertices have colours, which `color` is multiplied with.
    #[serde(skip_serializing_if = "is_false")]
    pub vertex_colors: bool,
    /// The colour of its marked parts, if there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<Color>,
    /// Number of planes that cut off parts of it. The bounds are those without them.
    #[serde(skip_serializing_if = "is_zero")]
    pub clip_planes: usize,
    /// Number of joints in its skeleton, if it has one.
    #[serde(skip_serializing_if = "is_zero")]
    pub joints: usize,
    /// `basic` or `standard`.
    pub material: &'static str,
    /// Base colour.
    pub color: Color,
    /// Images on the surface.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<TextureReport>,
    /// Opacity.
    pub opacity: f32,
    /// Whether its colour is added to what is behind it.
    #[serde(skip_serializing_if = "is_false")]
    pub additive: bool,
    /// Whether it may block light. Transparent and wireframe meshes do not, whatever this says.
    pub cast_shadow: bool,
    /// World-space bounds.
    pub world_bounds: BoundsReport,
    /// Where the bounds land on screen, or `null` if entirely out of view.
    /// Occlusion by other objects is not considered.
    pub screen: Option<ScreenRect>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde wants it like this")]
fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde wants it like this")]
fn is_false(value: &bool) -> bool {
    !value
}

/// A texture.
#[derive(Clone, Debug, Serialize)]
pub struct TextureReport {
    /// What it is used for, e.g. `color_map`.
    pub slot: &'static str,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Whether every pixel is opaque.
    pub opaque: bool,
    /// See [`Texture::repeat`].
    pub repeat: [f32; 2],
    /// See [`Texture::filter`].
    pub filter: Filter,
    /// See [`Texture::wrap`].
    pub wrap: [Wrap; 2],
}

impl TextureReport {
    fn new((slot, texture): (MapSlot, &Texture)) -> Self {
        let data = texture.data();
        Self {
            slot: slot.name(),
            width: data.width(),
            height: data.height(),
            opaque: data.is_opaque(),
            repeat: texture.repeat,
            filter: texture.filter,
            wrap: texture.wrap,
        }
    }
}

/// A rectangle on screen, as fractions of the image: `(0, 0)` is the top left
/// and `(1, 1)` the bottom right.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ScreenRect {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
}

/// A light.
#[derive(Clone, Debug, Serialize)]
pub struct LightReport {
    /// `ambient`, `hemisphere`, `directional`, `point` or `spot`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Colour.
    pub color: Color,
    /// Colour from below, of a hemisphere light.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground_color: Option<Color>,
    /// Intensity.
    pub intensity: f32,
    /// World-space unit vector along which a directional light or the middle of a spotlight
    /// travels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Vec3Array>,
    /// Whether meshes block the light.
    pub cast_shadow: bool,
    /// How wide a directional light looks, in degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angular_size: Option<f32>,
    /// The only place where a directional light casts shadows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow_area: Option<crate::scene_file::ShadowAreaSpec>,
    /// How large the bulb of a point light or spotlight is, in metres from its centre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// From the middle of a spotlight to its edge, in degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f32>,
    /// How much of a spotlight fades towards its edge, from 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub penumbra: Option<f32>,
    /// Whether light maps contain the light already.
    pub baked: bool,
}

/// A likely mistake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Warning {
    /// Stable identifier, e.g. `out-of-view`.
    pub code: &'static str,
    /// The object concerned, or `null` for the whole scene.
    pub object: Option<String>,
    /// Explanation.
    pub message: String,
}

impl SceneReport {
    /// Examines a scene from a camera's point of view.
    pub fn new(scene: &Scene, camera: &dyn Camera) -> Self {
        let view = camera.view_matrix();
        let clip_from_world = camera.projection_matrix() * view;
        let eye = camera.transform();
        let mut report = Self {
            background: scene.background,
            environment: scene
                .environment
                .as_ref()
                .map(|environment| EnvironmentReport { intensity: environment.intensity }),
            fog: scene.fog,
            tone_mapping: scene.tone_mapping,
            look: scene.look,
            lens: scene.lens,
            occlusion_radius: scene.occlusion_radius,
            totals: Totals::default(),
            bounds: None,
            camera: CameraReport {
                position: eye.position.to_array(),
                forward: (eye.rotation * Vec3::NEG_Z).to_array(),
            },
            animations: scene.animations.iter().map(|a| AnimationReport::new(a, scene)).collect(),
            objects: Vec::with_capacity(scene.len()),
            warnings: Vec::new(),
        };
        let mut any_light = scene.environment.as_ref().is_some_and(|e| e.intensity > 0.0);
        let mut any_lit = false;
        let mut path: Vec<String> = Vec::new();
        for visit in scene.traverse() {
            path.truncate(visit.depth);
            path.push(scene.label(visit.id));
            let path = path.join("/");
            report.totals.objects += 1;

            let mut warn = |code, message: String| {
                report.warnings.push(Warning { code, object: Some(path.clone()), message });
            };
            if !visit.object.transform.is_finite() {
                warn("not-finite", "transform contains NaN or infinity".to_owned());
            } else if visit.object.transform.scale.min_element() == 0.0
                && visit.object.transform.scale.max_element() == 0.0
            {
                warn("zero-scale", "scale is 0, so the object has no size".to_owned());
            }

            let mut mesh_report = None;
            let mut light_report = None;
            let kind = match &visit.object.kind {
                ObjectKind::Group => "group",
                ObjectKind::Mesh(mesh) => {
                    report.totals.meshes += 1;
                    let bounds = scene.mesh_bounds(mesh, visit.world);
                    let screen = if mesh.joints.is_empty() {
                        screen_rect(mesh.geometry.bounds(), clip_from_world * visit.world)
                    } else {
                        screen_rect(bounds, clip_from_world)
                    };
                    if visit.visible {
                        report.totals.triangles += mesh.geometry.triangle_count();
                        any_lit |= matches!(&mesh.material, Material::Standard(m) if m.light_map.is_none());
                        if screen.is_none() {
                            warn(
                                "out-of-view",
                                "mesh is entirely outside the camera's view".to_owned(),
                            );
                        }
                        if mesh.clip_planes.iter().any(|plane| plane.hides(&bounds)) {
                            warn("cut-off", "clip planes cut off the whole mesh".to_owned());
                        }
                        if let Some(fog) = scene.fog
                            && mesh.material.has_fog()
                            && bounds.corners().iter().all(|c| depth_of(view, *c) >= fog.far)
                        {
                            warn("in-fog", "mesh is entirely hidden by fog".to_owned());
                        }
                    }
                    let no_uvs = mesh.material.maps().any(|(slot, _)| {
                        let uvs = match slot {
                            MapSlot::Light => mesh.geometry.light_uvs(),
                            _ => mesh.geometry.uvs(),
                        };
                        uvs.iter().all(|uv| *uv == uvs[0])
                    });
                    if visit.visible && no_uvs {
                        warn(
                            "no-uvs",
                            "geometry has no texture coordinates, so its texture shows as one \
                             colour"
                                .to_owned(),
                        );
                    }
                    if mesh.tint != Color::WHITE && mesh.geometry.tint_mask().is_empty() {
                        warn(
                            "no-tint-mask",
                            "geometry marks no parts for the tint, so it changes nothing"
                                .to_owned(),
                        );
                    }
                    mesh_report = Some(MeshReport {
                        geometry: mesh.geometry.kind(),
                        vertices: mesh.geometry.positions().len(),
                        triangles: mesh.geometry.triangle_count(),
                        vertex_colors: !mesh.geometry.colors().is_empty(),
                        tint: (!mesh.geometry.tint_mask().is_empty()).then_some(mesh.tint),
                        clip_planes: mesh.clip_planes.len(),
                        joints: mesh.joints.len(),
                        material: match mesh.material {
                            Material::Basic(_) => "basic",
                            Material::Standard(_) => "standard",
                        },
                        color: mesh.material.color(),
                        maps: mesh.material.maps().map(TextureReport::new).collect(),
                        opacity: mesh.material.opacity(),
                        additive: mesh.material.alpha_mode() == AlphaMode::Add,
                        cast_shadow: mesh.cast_shadow,
                        world_bounds: bounds.into(),
                        screen,
                    });
                    "mesh"
                }
                ObjectKind::Light(light) => {
                    report.totals.lights += 1;
                    let (color, intensity) = light.color_and_intensity();
                    let ground_color = match light {
                        Light::Hemisphere(l) => Some(l.ground_color),
                        _ => None,
                    };
                    let dark = color == Color::BLACK && ground_color.unwrap_or(color) == color;
                    any_light |= visit.visible && intensity > 0.0 && !dark;
                    let (kind, direction) = match light {
                        Light::Ambient(_) => ("ambient", None),
                        Light::Hemisphere(_) => ("hemisphere", None),
                        Light::Directional(_) => ("directional", Some(Vec3::NEG_Z)),
                        Light::Point(_) => ("point", None),
                        Light::Spot(_) => ("spot", Some(Vec3::NEG_Z)),
                    };
                    let direction = direction.map(|along| {
                        visit.world.transform_vector3(along).normalize_or_zero().to_array()
                    });
                    let (angle, penumbra) = match light {
                        Light::Spot(l) => (Some(l.angle), Some(l.penumbra)),
                        _ => (None, None),
                    };
                    let radius = match light {
                        Light::Point(l) => Some(l.radius),
                        Light::Spot(l) => Some(l.radius),
                        _ => None,
                    };
                    let angular_size = match light {
                        Light::Directional(l) => Some(l.angular_size),
                        _ => None,
                    };
                    let shadow_area = match light {
                        Light::Directional(l) => l.shadow_area,
                        _ => None,
                    };
                    let shadow_area = shadow_area.map(|area| crate::scene_file::ShadowAreaSpec {
                        center: area.center.into(),
                        half_size: area.half_size,
                    });
                    light_report = Some(LightReport {
                        kind,
                        color,
                        ground_color,
                        intensity,
                        direction,
                        cast_shadow: light.casts_shadow(),
                        angular_size,
                        shadow_area,
                        radius,
                        angle,
                        penumbra,
                        baked: light.is_baked(),
                    });
                    "light"
                }
            };
            let transform = &visit.object.transform;
            report.objects.push(ObjectReport {
                path,
                kind,
                visible: visit.visible,
                position: transform.position.to_array(),
                rotation: transform.euler_degrees().to_array(),
                scale: transform.scale.to_array(),
                world_position: visit.world.w_axis.truncate().to_array(),
                mesh: mesh_report,
                light: light_report,
            });
        }
        report.bounds = scene.bounds().map(Into::into);
        if any_lit && !any_light {
            report.warnings.push(Warning {
                code: "no-light",
                object: None,
                message: "standard materials need a light or an environment; without either they render black"
                    .to_owned(),
            });
        }
        if report.totals.triangles == 0 {
            report.warnings.push(Warning {
                code: "nothing-visible",
                object: None,
                message: "there are no visible meshes".to_owned(),
            });
        }
        report
    }
}

/// How far in front of the camera a point is.
fn depth_of(view: Mat4, point: Vec3) -> f32 {
    -view.transform_point3(point).z
}

/// The part of the screen a box covers. Clips the box's edges against the near
/// and far planes, so boxes that reach behind the camera are handled.
fn screen_rect(bounds: Aabb, clip_from_local: Mat4) -> Option<ScreenRect> {
    let corners = bounds.corners().map(|c| clip_from_local * c.extend(1.0));
    let mut points: Vec<Vec4> = Vec::with_capacity(32);
    for (i, &a) in corners.iter().enumerate() {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                points.extend(clip_depth(a, corners[i | bit]).into_iter().flatten());
            }
        }
    }
    let ndc = Aabb::from_points(points.iter().filter(|p| p.w > 0.0).map(|p| p.truncate() / p.w))?;
    let rect = ScreenRect {
        left: (ndc.min.x * 0.5 + 0.5).max(0.0),
        top: (0.5 - ndc.max.y * 0.5).max(0.0),
        right: (ndc.max.x * 0.5 + 0.5).min(1.0),
        bottom: (0.5 - ndc.min.y * 0.5).min(1.0),
    };
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

/// The part of a clip-space segment between the near (z = 0) and far (z = w)
/// planes.
fn clip_depth(a: Vec4, b: Vec4) -> Option<[Vec4; 2]> {
    let (mut start, mut end) = (0.0f32, 1.0f32);
    for (da, db) in [(a.z, b.z), (a.w - a.z, b.w - b.z)] {
        if da < 0.0 && db < 0.0 {
            return None;
        }
        if da < 0.0 {
            start = start.max(da / (da - db));
        } else if db < 0.0 {
            end = end.min(da / (da - db));
        }
    }
    (start <= end).then(|| [a.lerp(b, start), a.lerp(b, end)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn cube(material: impl Into<Material>) -> Mesh {
        Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), material)
    }

    fn camera() -> PerspectiveCamera {
        PerspectiveCamera::new(90.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 5.0)
    }

    fn codes(scene: &Scene) -> Vec<&'static str> {
        SceneReport::new(scene, &camera()).warnings.iter().map(|w| w.code).collect()
    }

    #[test]
    fn a_healthy_scene_has_no_warnings() {
        let mut scene = Scene::new();
        scene.add(cube(StandardMaterial::new()));
        scene.add(AmbientLight::new(Color::WHITE, 1.0));
        assert!(codes(&scene).is_empty());
    }

    #[test]
    fn common_mistakes_are_reported() {
        let mut scene = Scene::new();
        assert_eq!(codes(&scene), ["nothing-visible"]);
        let id = scene.add(cube(StandardMaterial::new()));
        assert_eq!(codes(&scene), ["no-light"]);
        scene.environment = Some(crate::Environment::studio());
        assert_eq!(codes(&scene), [""; 0]);
        scene.environment = None;
        scene[id].transform.position.z = 50.0;
        assert_eq!(codes(&scene), ["out-of-view", "no-light"]);
        scene[id].visible = false;
        assert_eq!(codes(&scene), ["nothing-visible"]);
    }

    #[test]
    fn spotlights_are_described() {
        let mut scene = Scene::new();
        let light = SpotLight::new(Color::WHITE, 1.0).angle(20.0).penumbra(0.5);
        scene.add(light.at(1.0, 0.0, 0.0).looking_at(1.0, -2.0, 0.0));
        let report = SceneReport::new(&scene, &camera());
        let light = report.objects[0].light.as_ref().unwrap();
        assert_eq!((light.kind, light.angle, light.penumbra), ("spot", Some(20.0), Some(0.5)));
        assert!(Vec3::from(light.direction.unwrap()).abs_diff_eq(Vec3::NEG_Y, 1e-6));
    }

    #[test]
    fn a_texture_needs_coordinates() {
        let white = Texture::new(1, 1, vec![[255; 4]]).unwrap();
        let material = BasicMaterial::new().color_map(white);
        let mut scene = Scene::new();
        scene.add(cube(material.clone()));
        assert!(codes(&scene).is_empty());
        let corners = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        scene.add(Mesh::new(BufferGeometry::new(corners).build().unwrap(), material));
        assert_eq!(codes(&scene), ["no-uvs"]);
    }

    #[test]
    fn what_fog_hides_is_reported() {
        let mut scene = Scene::new();
        scene.add(cube(BasicMaterial::new()));
        // From 4.5 to 5.5 in front of the camera.
        scene.fog = Some(Fog::new(Color::WHITE, 1.0, 5.0));
        assert!(codes(&scene).is_empty());
        scene.fog = Some(Fog::new(Color::WHITE, 1.0, 4.4));
        assert_eq!(codes(&scene), ["in-fog"]);
        let id = scene.roots()[0];
        scene[id].mesh_mut().unwrap().material = BasicMaterial::new().fog(false).into();
        assert!(codes(&scene).is_empty());
    }

    #[test]
    fn a_mesh_that_is_cut_off_is_reported() {
        let mut scene = Scene::new();
        let plane = |constant| ClipPlane::new(Vec3::X, constant);
        let id = scene.add(cube(BasicMaterial::new()).clip_planes([plane(0.4)]));
        assert!(codes(&scene).is_empty());
        scene[id].mesh_mut().unwrap().clip_planes = vec![plane(-0.6)];
        assert_eq!(codes(&scene), ["cut-off"]);
    }

    #[test]
    fn a_tint_needs_marked_parts() {
        let mut scene = Scene::new();
        let id = scene.add(cube(BasicMaterial::new()).tint(0xff0000));
        assert_eq!(codes(&scene), ["no-tint-mask"]);
        let mesh = scene[id].mesh_mut().unwrap();
        mesh.geometry = mesh.geometry.tintable(1.0);
        assert!(codes(&scene).is_empty());
        let report = SceneReport::new(&scene, &camera());
        assert_eq!(report.objects[0].mesh.as_ref().unwrap().tint, Some(Color::hex(0xff0000)));
    }

    #[test]
    fn screen_rect_matches_hand_projection() {
        let mut scene = Scene::new();
        scene.add(cube(BasicMaterial::new()));
        let report = SceneReport::new(&scene, &camera());
        // The front face is 4.5 away; at 90 degrees the view is 9 units across.
        let rect = report.objects[0].mesh.as_ref().unwrap().screen.unwrap();
        let half = 0.5 / 9.0;
        assert!(
            (rect.left - (0.5 - half)).abs() < 1e-5 && (rect.bottom - (0.5 + half)).abs() < 1e-5
        );
    }

    #[test]
    fn a_floor_passing_under_the_camera_is_in_view() {
        let mut scene = Scene::new();
        scene.add(
            Mesh::new(PlaneGeometry::new(100.0, 100.0), BasicMaterial::new())
                .rotated(-90.0, 0.0, 0.0)
                .at(0.0, -1.0, 0.0),
        );
        let report = SceneReport::new(&scene, &camera());
        let rect = report.objects[0].mesh.as_ref().unwrap().screen.unwrap();
        assert!(rect.bottom == 1.0 && rect.top > 0.5, "{rect:?}");
    }

    #[test]
    fn paths_follow_the_hierarchy() {
        let mut scene = Scene::new();
        let car = scene.add(Object3D::group().named("car"));
        scene.add_child(car, Object3D::group().named("body")).unwrap();
        let wheel = scene.add_child(car, Object3D::group()).unwrap();
        scene.add_child(wheel, Object3D::group().named("tyre")).unwrap();
        let report = SceneReport::new(&scene, &camera());
        let paths: Vec<_> = report.objects.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths, ["car", "car/body", "car/#1", "car/#1/tyre"]);
    }
}
