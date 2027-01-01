//! Scenes as JSON, for tools and AI agents that would rather not write Rust.
//!
//! A [`SceneFile`] is parsed strictly: unknown fields are errors, and
//! [`SceneFile::problems`] reports every out-of-range value at once, each with
//! the path to the offending field. The format is documented in
//! `docs/scene-format.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    AlphaMode, AmbientLight, Animation, BasicMaterial, Bevel, BoxGeometry, BufferGeometry, Camera,
    CapsuleGeometry, Channel, CircleGeometry, ClipPlane, Color, ConeGeometry, Curve, CurveError,
    CylinderGeometry, DirectionalLight, Environment, ExtrudeGeometry, Filter, Fog, Geometry,
    HemisphereLight, IcosahedronGeometry, LatheGeometry, Lens, Light, Look, MapSlot, Material,
    Mesh, Object3D, ObjectId, ObjectKind, OctahedronGeometry, OrthographicCamera, Outline,
    PerspectiveCamera, PlaneGeometry, PointLight, RingGeometry, Scene, ShadowArea, ShapeGeometry,
    SphereGeometry, SpotLight, StandardMaterial, Texture, ToneMapping, TorusGeometry, Transform,
    Wrap,
};

/// The only format version there is so far.
pub const VERSION: u32 = 1;

/// Tessellation is quadratic in this, so it is capped to keep a typo from
/// exhausting memory.
const MAX_SEGMENTS: u32 = 1024;

/// The same for the `detail` of polyhedra, each of which has up to 20 faces.
const MAX_DETAIL: u32 = 64;

/// A complete scene and the camera to view it with.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneFile {
    /// Format version; must be [`VERSION`].
    pub version: u32,
    /// Background colour.
    #[serde(default)]
    pub background: Color,
    /// Light from all around.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentSpec>,
    /// What hides distant objects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog: Option<Fog>,
    /// How brightness beyond white is shown.
    #[serde(default)]
    pub tone_mapping: ToneMapping,
    /// Exposure, bloom, vignette and grain.
    #[serde(default)]
    pub look: Look,
    /// What blurs things that are out of focus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// How near things must be to keep light from all around away from each other.
    #[serde(default = "defaults::occlusion_radius")]
    pub occlusion_radius: f32,
    /// The viewpoint.
    pub camera: CameraSpec,
    /// Top-level objects.
    #[serde(default)]
    pub objects: Vec<ObjectSpec>,
}

/// See [`Environment`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EnvironmentSpec {
    /// See [`Environment::studio`].
    Studio {
        /// Brightness multiplier.
        #[serde(default = "defaults::one")]
        intensity: f32,
    },
    /// See [`Environment::sky`].
    Sky {
        /// Colour overhead.
        sky: Color,
        /// Colour at the horizon.
        horizon: Color,
        /// Colour below.
        ground: Color,
        /// Brightness multiplier.
        #[serde(default = "defaults::one")]
        intensity: f32,
    },
}

impl EnvironmentSpec {
    fn intensity(&self) -> f32 {
        match *self {
            Self::Studio { intensity } | Self::Sky { intensity, .. } => intensity,
        }
    }

    fn build(&self) -> Environment {
        let environment = match *self {
            Self::Studio { .. } => Environment::studio(),
            Self::Sky { sky, horizon, ground, .. } => Environment::sky(sky, horizon, ground),
        };
        environment.intensity(self.intensity())
    }
}

/// A camera. The aspect ratio comes from the output size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CameraSpec {
    /// See [`PerspectiveCamera`].
    Perspective {
        /// Vertical field of view in degrees.
        #[serde(default = "defaults::fov")]
        fov: f32,
        /// Near clipping distance.
        #[serde(default = "defaults::near")]
        near: f32,
        /// Far clipping distance.
        #[serde(default = "defaults::far")]
        far: f32,
        /// Position.
        position: [f32; 3],
        /// Point in the centre of the view.
        #[serde(default)]
        look_at: [f32; 3],
    },
    /// See [`OrthographicCamera`].
    Orthographic {
        /// Visible height in world units.
        height: f32,
        /// Near clipping distance.
        #[serde(default = "defaults::near")]
        near: f32,
        /// Far clipping distance.
        #[serde(default = "defaults::far")]
        far: f32,
        /// Position.
        position: [f32; 3],
        /// Point in the centre of the view.
        #[serde(default)]
        look_at: [f32; 3],
    },
}

impl CameraSpec {
    /// The point in the centre of the view.
    pub fn look_at(&self) -> Vec3 {
        match *self {
            Self::Perspective { look_at, .. } | Self::Orthographic { look_at, .. } => {
                look_at.into()
            }
        }
    }
}

/// One object: a mesh, a light, a model, or (with none of these) a group.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectSpec {
    /// Name shown by tools.
    #[serde(default)]
    pub name: String,
    /// Position relative to the parent.
    #[serde(default)]
    pub position: [f32; 3],
    /// XYZ Euler angles in degrees.
    #[serde(default)]
    pub rotation: [f32; 3],
    /// Per-axis scale.
    #[serde(default = "defaults::one3")]
    pub scale: [f32; 3],
    /// Aim local -Z at this point in the parent's space, instead of `rotation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_at: Option<[f32; 3]>,
    /// Whether this object and its children are drawn.
    #[serde(default = "defaults::yes")]
    pub visible: bool,
    /// Makes the object a mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshSpec>,
    /// Makes the object a light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<LightSpec>,
    /// Path of a glTF model, relative to the scene file. Its objects become
    /// children of this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Name of the model's animation to play, instead of the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<String>,
    /// How the object moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<AnimationSpec>,
    /// Objects that move with this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ObjectSpec>,
}

/// How an object moves: when it is where. See [`Animation`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationSpec {
    /// Seconds, in ascending order. The lists below have one value for each.
    pub times: Vec<f32>,
    /// Positions relative to the parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Vec<[f32; 3]>>,
    /// XYZ Euler angles in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Vec<[f32; 3]>>,
    /// Per-axis scales.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Vec<[f32; 3]>>,
    /// What happens between the times.
    #[serde(default)]
    pub interpolation: Interpolation,
    /// When it starts, in seconds.
    #[serde(default)]
    pub start: f32,
    /// Whether it starts again when it ends.
    #[serde(default = "defaults::yes")]
    pub repeat: bool,
}

/// What happens between the keys of an animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    /// See [`Curve::linear`].
    #[default]
    Linear,
    /// See [`Curve::smooth`].
    Smooth,
    /// See [`Curve::step`].
    Step,
}

impl AnimationSpec {
    /// The name and value of each list.
    fn lists(&self) -> impl Iterator<Item = (&'static str, &Vec<[f32; 3]>)> {
        [("position", &self.position), ("rotation", &self.rotation), ("scale", &self.scale)]
            .into_iter()
            .filter_map(|(name, list)| Some((name, list.as_ref()?)))
    }

    fn build(&self, name: &str, object: ObjectId) -> Result<Animation, CurveError> {
        let mut animation = Animation::new(name).start(self.start).repeat(self.repeat);
        for (property, list) in self.lists() {
            let keys = self.times.iter().copied().zip(list.iter().copied().map(Vec3::from));
            let curve = match self.interpolation {
                Interpolation::Linear => Curve::linear(keys),
                Interpolation::Smooth => Curve::smooth(keys),
                Interpolation::Step => Curve::step(keys),
            }?;
            let channel = match property {
                "position" => Channel::Position(curve),
                "rotation" => Channel::Angles(curve),
                _ => Channel::Scale(curve),
            };
            animation = animation.with(object, channel);
        }
        Ok(animation)
    }
}

/// A shape and its surface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshSpec {
    /// The shape.
    pub geometry: GeometrySpec,
    /// The surface; matte white if omitted.
    #[serde(default)]
    pub material: MaterialSpec,
    /// Whether it blocks light. See [`Mesh::cast_shadow`].
    #[serde(default = "defaults::yes")]
    pub cast_shadow: bool,
    /// The colour of its marked parts. See [`Mesh::tint`].
    #[serde(default = "defaults::white", skip_serializing_if = "is_white")]
    pub tint: Color,
    /// What cuts off parts of it. See [`Mesh::clip_planes`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip_planes: Vec<ClipPlaneSpec>,
}

/// See [`ClipPlane`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPlaneSpec {
    /// Points to the side that stays.
    pub normal: [f32; 3],
    /// Distance from the plane to the origin, if `normal` has length 1.
    #[serde(default)]
    pub constant: f32,
}

fn is_white(color: &Color) -> bool {
    *color == Color::WHITE
}

/// See [`ShadowArea`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowAreaSpec {
    /// Its middle, in the coordinates of the world.
    pub center: [f32; 3],
    /// From the middle to each side.
    pub half_size: f32,
}

/// A shape.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(missing_docs, reason = "fields mirror the geometry structs they build")]
pub enum GeometrySpec {
    /// See [`BoxGeometry`].
    Box { size: [f32; 3] },
    /// See [`PlaneGeometry`].
    Plane { size: [f32; 2] },
    /// See [`SphereGeometry`].
    Sphere {
        radius: f32,
        #[serde(default = "defaults::sphere_segments")]
        segments: [u32; 2],
    },
    /// See [`CylinderGeometry`].
    Cylinder {
        radius_top: f32,
        radius_bottom: f32,
        height: f32,
        #[serde(default = "defaults::radial_segments")]
        segments: u32,
    },
    /// See [`ConeGeometry`].
    Cone {
        radius: f32,
        height: f32,
        #[serde(default = "defaults::radial_segments")]
        segments: u32,
    },
    /// See [`TorusGeometry`].
    Torus {
        radius: f32,
        tube: f32,
        #[serde(default = "defaults::torus_segments")]
        segments: [u32; 2],
    },
    /// See [`CircleGeometry`].
    Circle {
        radius: f32,
        #[serde(default = "defaults::radial_segments")]
        segments: u32,
        #[serde(default = "defaults::circle")]
        arc: [f32; 2],
    },
    /// See [`RingGeometry`].
    Ring {
        inner_radius: f32,
        outer_radius: f32,
        #[serde(default = "defaults::ring_segments")]
        segments: [u32; 2],
        #[serde(default = "defaults::circle")]
        arc: [f32; 2],
    },
    /// See [`CapsuleGeometry`].
    Capsule {
        radius: f32,
        height: f32,
        #[serde(default = "defaults::capsule_segments")]
        segments: [u32; 2],
    },
    /// See [`OctahedronGeometry`].
    Octahedron {
        radius: f32,
        #[serde(default)]
        detail: u32,
    },
    /// See [`IcosahedronGeometry`].
    Icosahedron {
        radius: f32,
        #[serde(default)]
        detail: u32,
    },
    /// See [`LatheGeometry`].
    Lathe {
        points: Vec<[f32; 2]>,
        #[serde(default = "defaults::lathe_segments")]
        segments: u32,
        #[serde(default = "defaults::circle")]
        arc: [f32; 2],
    },
    /// See [`ShapeGeometry`].
    Shape {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f32; 2]>>,
    },
    /// See [`ExtrudeGeometry`].
    Extrude {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f32; 2]>>,
        depth: f32,
        #[serde(default = "defaults::one_step")]
        steps: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bevel: Option<Bevel>,
    },
    /// See [`BufferGeometry`].
    Buffer {
        positions: Vec<[f32; 3]>,
        #[serde(default)]
        normals: Option<Vec<[f32; 3]>>,
        #[serde(default)]
        uvs: Option<Vec<[f32; 2]>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        light_uvs: Option<Vec<[f32; 2]>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        colors: Option<Vec<Color>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint_mask: Option<Vec<f32>>,
        #[serde(default)]
        indices: Option<Vec<u32>>,
    },
}

/// A surface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(missing_docs, reason = "fields mirror the material structs they build")]
#[allow(clippy::large_enum_variant, reason = "there are few, and most are of the large kind")]
pub enum MaterialSpec {
    /// See [`BasicMaterial`].
    Basic {
        #[serde(default = "defaults::white")]
        color: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_map: Option<TextureSpec>,
        #[serde(default = "defaults::one")]
        opacity: f32,
        #[serde(default)]
        alpha_mode: AlphaMode,
        #[serde(default)]
        wireframe: bool,
        #[serde(default)]
        double_sided: bool,
        #[serde(default = "defaults::yes")]
        fog: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_write: Option<bool>,
    },
    /// See [`StandardMaterial`].
    Standard {
        #[serde(default = "defaults::white")]
        color: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_map: Option<TextureSpec>,
        #[serde(default = "defaults::one")]
        roughness: f32,
        /// 0, or 1 if there is a `metallic_roughness_map`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metalness: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metallic_roughness_map: Option<TextureSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        normal_map: Option<TextureSpec>,
        #[serde(default = "defaults::one")]
        normal_scale: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        occlusion_map: Option<TextureSpec>,
        /// Black, or white if there is an `emissive_map`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emissive: Option<Color>,
        /// Multiplies `emissive`, for what is brighter than white.
        #[serde(default = "defaults::one")]
        emissive_intensity: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emissive_map: Option<TextureSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        light_map: Option<TextureSpec>,
        #[serde(default = "defaults::pi")]
        light_map_intensity: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height_map: Option<TextureSpec>,
        #[serde(default = "defaults::relief")]
        relief: f32,
        #[serde(default = "defaults::one")]
        opacity: f32,
        #[serde(default)]
        alpha_mode: AlphaMode,
        #[serde(default)]
        wireframe: bool,
        #[serde(default)]
        double_sided: bool,
        #[serde(default = "defaults::yes")]
        fog: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth_write: Option<bool>,
    },
}

/// A texture: either an image file or a few pixels written out.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureSpec {
    /// Path of an image, relative to the scene file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Rows of pixels, from the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixels: Option<Vec<Vec<Color>>>,
    /// See [`Texture::repeat`].
    #[serde(default = "defaults::one2")]
    pub repeat: [f32; 2],
    /// See [`Texture::filter`].
    #[serde(default)]
    pub filter: Filter,
    /// See [`Texture::wrap`].
    #[serde(default)]
    pub wrap: Wrap,
}

/// A light.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(missing_docs, reason = "fields mirror the light structs they build")]
pub enum LightSpec {
    /// See [`AmbientLight`].
    Ambient {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
    },
    /// See [`HemisphereLight`].
    Hemisphere {
        #[serde(default = "defaults::white")]
        color: Color,
        #[serde(default = "defaults::white")]
        ground_color: Color,
        intensity: f32,
    },
    /// See [`DirectionalLight`].
    Directional {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
        #[serde(default)]
        cast_shadow: bool,
        #[serde(default = "defaults::sun_size")]
        angular_size: f32,
        #[serde(default)]
        baked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_area: Option<ShadowAreaSpec>,
    },
    /// See [`PointLight`].
    Point {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
        #[serde(default)]
        cast_shadow: bool,
        #[serde(default = "defaults::bulb_radius")]
        radius: f32,
        #[serde(default)]
        baked: bool,
    },
    /// See [`SpotLight`].
    Spot {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
        #[serde(default = "defaults::spot_angle")]
        angle: f32,
        #[serde(default)]
        penumbra: f32,
        #[serde(default)]
        cast_shadow: bool,
        #[serde(default = "defaults::bulb_radius")]
        radius: f32,
        #[serde(default)]
        baked: bool,
    },
}

mod defaults {
    use crate::Color;

    pub fn occlusion_radius() -> f32 {
        crate::Scene::new().occlusion_radius
    }
    pub fn relief() -> f32 {
        crate::StandardMaterial::new().relief
    }
    pub fn sun_size() -> f32 {
        crate::light::SUN_SIZE
    }
    pub fn bulb_radius() -> f32 {
        crate::light::BULB_RADIUS
    }
    pub fn spot_angle() -> f32 {
        crate::light::SPOT_ANGLE
    }
    pub fn fov() -> f32 {
        50.0
    }
    pub fn near() -> f32 {
        0.1
    }
    pub fn far() -> f32 {
        1000.0
    }
    pub fn one() -> f32 {
        1.0
    }
    pub fn pi() -> f32 {
        std::f32::consts::PI
    }
    pub fn one2() -> [f32; 2] {
        [1.0; 2]
    }
    pub fn one3() -> [f32; 3] {
        [1.0; 3]
    }
    pub fn yes() -> bool {
        true
    }
    pub fn white() -> Color {
        Color::WHITE
    }
    pub fn sphere_segments() -> [u32; 2] {
        [32, 16]
    }
    pub fn radial_segments() -> u32 {
        32
    }
    pub fn torus_segments() -> [u32; 2] {
        [16, 48]
    }
    pub fn ring_segments() -> [u32; 2] {
        [32, 1]
    }
    pub fn capsule_segments() -> [u32; 2] {
        [4, 8]
    }
    pub fn lathe_segments() -> u32 {
        12
    }
    pub fn one_step() -> u32 {
        1
    }
    /// All around, in degrees.
    pub fn circle() -> [f32; 2] {
        [0.0, 360.0]
    }
}

impl Default for MaterialSpec {
    fn default() -> Self {
        Self::Standard {
            color: Color::WHITE,
            color_map: None,
            roughness: 1.0,
            metalness: None,
            metallic_roughness_map: None,
            normal_map: None,
            normal_scale: 1.0,
            occlusion_map: None,
            emissive: None,
            emissive_intensity: 1.0,
            emissive_map: None,
            light_map: None,
            light_map_intensity: defaults::pi(),
            height_map: None,
            relief: defaults::relief(),
            opacity: 1.0,
            alpha_mode: AlphaMode::Blend,
            wireframe: false,
            double_sided: false,
            fog: true,
            depth_write: None,
        }
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}

/// A value the format allows but a scene cannot use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Where, e.g. `objects[2].mesh.geometry.radius`.
    pub path: String,
    /// What is wrong and what would be accepted.
    pub message: String,
}

/// A scene file could not be used.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SceneFileError {
    /// Not JSON, or not this format.
    #[error("cannot parse scene: {0}")]
    Parse(#[from] serde_json::Error),
    /// Well-formed, but some values are unusable.
    #[error("invalid scene:{}", .0.iter().map(|p| format!("\n  {}: {}", p.path, p.message)).collect::<String>())]
    Invalid(Vec<Problem>),
}

/// Gets the files that a scene file mentions. This crate does not read files, so
/// it leaves that to others; `rust3d-assets` has an implementation.
pub trait Loader {
    /// Gets an image.
    ///
    /// # Errors
    ///
    /// Fails with the reason if it cannot be used.
    fn image(&mut self, path: &str) -> Result<Texture, String>;

    /// Gets a model.
    ///
    /// # Errors
    ///
    /// Fails with the reason if it cannot be used.
    fn model(&mut self, path: &str) -> Result<Scene, String>;
}

/// For files that should not mention others.
struct NoLoader;

impl Loader for NoLoader {
    fn image(&mut self, _: &str) -> Result<Texture, String> {
        Err("this program does not load images".to_owned())
    }

    fn model(&mut self, _: &str) -> Result<Scene, String> {
        Err("this program does not load models".to_owned())
    }
}

/// Files by the path that scene files know them by, or why they are unusable.
#[derive(Default)]
struct Files {
    images: BTreeMap<String, Result<Texture, String>>,
    models: BTreeMap<String, Result<Scene, String>>,
}

/// Collects problems along with where they were found.
struct Checker<'a> {
    problems: Vec<Problem>,
    /// Empty if nothing has been loaded.
    files: &'a Files,
}

impl Checker<'_> {
    fn require(
        &mut self,
        ok: bool,
        path: &str,
        field: &str,
        expected: &str,
        actual: impl std::fmt::Debug,
    ) {
        if !ok {
            self.problems.push(Problem {
                path: format!("{path}.{field}"),
                message: format!("must be {expected}, got {actual:?}"),
            });
        }
    }

    fn positive(&mut self, path: &str, field: &str, value: f32) {
        self.require(value.is_finite() && value > 0.0, path, field, "greater than 0", value);
    }

    fn not_negative(&mut self, path: &str, field: &str, value: f32) {
        self.require(value.is_finite() && value >= 0.0, path, field, "0 or more", value);
    }

    fn unit(&mut self, path: &str, field: &str, value: f32) {
        self.require((0.0..=1.0).contains(&value), path, field, "between 0 and 1", value);
    }

    fn finite(&mut self, path: &str, field: &str, value: [f32; 3]) {
        self.require(value.iter().all(|v| v.is_finite()), path, field, "finite", value);
    }

    fn segments(&mut self, path: &str, value: u32, least: u32) {
        let ok = (least..=MAX_SEGMENTS).contains(&value);
        self.require(ok, path, "segments", &format!("between {least} and {MAX_SEGMENTS}"), value);
    }

    fn camera(&mut self, camera: &CameraSpec) {
        let path = "camera";
        let (near, far, position, look_at) = match *camera {
            CameraSpec::Perspective { fov, near, far, position, look_at } => {
                self.require(
                    fov > 0.0 && fov < 180.0,
                    path,
                    "fov",
                    "between 0 and 180 degrees",
                    fov,
                );
                self.positive(path, "near", near);
                (near, far, position, look_at)
            }
            CameraSpec::Orthographic { height, near, far, position, look_at } => {
                self.positive(path, "height", height);
                self.not_negative(path, "near", near);
                (near, far, position, look_at)
            }
        };
        self.require(far.is_finite() && far > near, path, "far", "greater than near", far);
        self.finite(path, "position", position);
        self.finite(path, "look_at", look_at);
        self.require(position != look_at, path, "look_at", "different from position", look_at);
    }

    fn object(&mut self, path: &str, object: &ObjectSpec) {
        self.finite(path, "position", object.position);
        self.finite(path, "rotation", object.rotation);
        self.finite(path, "scale", object.scale);
        if let Some(target) = object.look_at {
            self.finite(path, "look_at", target);
            self.require(
                target != object.position,
                path,
                "look_at",
                "different from position",
                target,
            );
            self.require(
                object.rotation == [0.0; 3],
                path,
                "rotation",
                "omitted when look_at is given",
                object.rotation,
            );
        }
        if let Some(mesh) = &object.mesh {
            self.geometry(&format!("{path}.mesh.geometry"), &mesh.geometry);
            self.material(&format!("{path}.mesh.material"), &mesh.material);
            let planes = &mesh.clip_planes;
            let expected = format!("at most {} planes", ClipPlane::MAX);
            let few = planes.len() <= ClipPlane::MAX;
            self.require(few, path, "mesh.clip_planes", &expected, planes.len());
            for (i, plane) in planes.iter().enumerate() {
                let path = format!("{path}.mesh.clip_planes[{i}]");
                self.finite(&path, "normal", plane.normal);
                self.require(plane.normal != [0.0; 3], &path, "normal", "not 0", plane.normal);
                self.require(
                    plane.constant.is_finite(),
                    &path,
                    "constant",
                    "finite",
                    plane.constant,
                );
            }
        }
        if let Some(light) = &object.light {
            self.require(
                object.mesh.is_none(),
                path,
                "light",
                "on its own object, not combined with mesh",
                light,
            );
            let (LightSpec::Ambient { intensity, .. }
            | LightSpec::Hemisphere { intensity, .. }
            | LightSpec::Directional { intensity, .. }
            | LightSpec::Point { intensity, .. }
            | LightSpec::Spot { intensity, .. }) = *light;
            self.not_negative(&format!("{path}.light"), "intensity", intensity);
            if let LightSpec::Directional { angular_size, shadow_area, .. } = *light {
                if let Some(ShadowAreaSpec { center, half_size }) = shadow_area {
                    let path = format!("{path}.light.shadow_area");
                    self.finite(&path, "center", center);
                    self.positive(&path, "half_size", half_size);
                }
                self.require(
                    (0.0..=90.0).contains(&angular_size),
                    &format!("{path}.light"),
                    "angular_size",
                    "from 0 to 90 degrees",
                    angular_size,
                );
            }
            if let LightSpec::Point { radius, .. } | LightSpec::Spot { radius, .. } = *light {
                self.not_negative(&format!("{path}.light"), "radius", radius);
            }
            if let LightSpec::Spot { angle, penumbra, .. } = *light {
                let path = format!("{path}.light");
                let ok = angle > 0.0 && angle <= 90.0;
                self.require(ok, &path, "angle", "more than 0 and up to 90 degrees", angle);
                self.unit(&path, "penumbra", penumbra);
            }
        }
        if let Some(model) = &object.model {
            self.require(
                object.mesh.is_none() && object.light.is_none(),
                path,
                "model",
                "on its own object, not combined with mesh or light",
                model,
            );
            if let Some(Err(error)) = self.files.models.get(model) {
                let message = format!("cannot use {model:?}: {error}");
                self.problems.push(Problem { path: format!("{path}.model"), message });
            }
        }
        if let Some(play) = &object.play {
            let field = format!("{path}.play");
            match object.model.as_ref().map(|model| self.files.models.get(model)) {
                None => self.problems.push(Problem {
                    path: field,
                    message: "needs a model, whose animation it names".to_owned(),
                }),
                Some(Some(Ok(model))) if !model.animations.iter().any(|a| a.name == *play) => {
                    let names: Vec<_> = model.animations.iter().map(|a| &a.name).collect();
                    let message = format!("must be one of {names:?}, got {play:?}");
                    self.problems.push(Problem { path: field, message });
                }
                Some(_) => {}
            }
        }
        if let Some(animation) = &object.animation {
            self.animation(&format!("{path}.animation"), animation);
            self.require(
                object.look_at.is_none() || animation.rotation.is_none(),
                path,
                "animation.rotation",
                "omitted when look_at is given",
                &animation.rotation,
            );
        }
        for (i, child) in object.children.iter().enumerate() {
            self.object(&format!("{path}.children[{i}]"), child);
        }
    }

    fn animation(&mut self, path: &str, animation: &AnimationSpec) {
        let times = &animation.times;
        self.require(!times.is_empty(), path, "times", "at least one time", times);
        for (i, &time) in times.iter().enumerate() {
            self.not_negative(path, &format!("times[{i}]"), time);
            if let Some(&before) = i.checked_sub(1).and_then(|i| times.get(i)) {
                let expected = format!("at least {before}, the time before it");
                self.require(time >= before, path, &format!("times[{i}]"), &expected, time);
            }
        }
        self.require(animation.start.is_finite(), path, "start", "finite", animation.start);
        if animation.lists().next().is_none() {
            let message = "must have position, rotation or scale".to_owned();
            self.problems.push(Problem { path: path.to_owned(), message });
        }
        for (name, list) in animation.lists() {
            let expected = format!("{} values, one for each time", times.len());
            self.require(list.len() == times.len(), path, name, &expected, list.len());
            for (i, &value) in list.iter().enumerate() {
                self.finite(path, &format!("{name}[{i}]"), value);
            }
        }
    }

    fn arc(&mut self, path: &str, [start, length]: [f32; 2]) {
        self.require(start.is_finite(), path, "arc[0]", "finite", start);
        let ok = length > 0.0 && length <= 360.0;
        self.require(ok, path, "arc[1]", "greater than 0, up to 360 degrees", length);
    }

    /// Tries to build a shape, unless its fields already had problems.
    fn buildable(&mut self, path: &str, geometry: &GeometrySpec, before: usize) {
        if self.problems.len() == before
            && let Err(error) = geometry.build()
        {
            self.problems.push(Problem { path: path.to_owned(), message: error.to_string() });
        }
    }

    fn geometry(&mut self, path: &str, geometry: &GeometrySpec) {
        match *geometry {
            GeometrySpec::Box { size } => {
                for (i, v) in size.into_iter().enumerate() {
                    self.positive(path, &format!("size[{i}]"), v);
                }
            }
            GeometrySpec::Plane { size } => {
                for (i, v) in size.into_iter().enumerate() {
                    self.positive(path, &format!("size[{i}]"), v);
                }
            }
            GeometrySpec::Sphere { radius, segments } => {
                self.positive(path, "radius", radius);
                self.segments(path, segments[0], 3);
                self.segments(path, segments[1], 2);
            }
            GeometrySpec::Cylinder { radius_top, radius_bottom, height, segments } => {
                self.not_negative(path, "radius_top", radius_top);
                self.not_negative(path, "radius_bottom", radius_bottom);
                if radius_top == 0.0 {
                    self.positive(path, "radius_bottom", radius_bottom);
                }
                self.positive(path, "height", height);
                self.segments(path, segments, 3);
            }
            GeometrySpec::Cone { radius, height, segments } => {
                self.positive(path, "radius", radius);
                self.positive(path, "height", height);
                self.segments(path, segments, 3);
            }
            GeometrySpec::Torus { radius, tube, segments } => {
                self.positive(path, "radius", radius);
                self.positive(path, "tube", tube);
                self.segments(path, segments[0], 3);
                self.segments(path, segments[1], 3);
            }
            GeometrySpec::Circle { radius, segments, arc } => {
                self.positive(path, "radius", radius);
                self.segments(path, segments, 3);
                self.arc(path, arc);
            }
            GeometrySpec::Ring { inner_radius, outer_radius, segments, arc } => {
                self.not_negative(path, "inner_radius", inner_radius);
                let ok = outer_radius.is_finite() && outer_radius > inner_radius;
                self.require(ok, path, "outer_radius", "greater than inner_radius", outer_radius);
                self.segments(path, segments[0], 3);
                self.segments(path, segments[1], 1);
                self.arc(path, arc);
            }
            GeometrySpec::Capsule { radius, height, segments } => {
                self.positive(path, "radius", radius);
                self.not_negative(path, "height", height);
                self.segments(path, segments[0], 1);
                self.segments(path, segments[1], 3);
            }
            GeometrySpec::Octahedron { radius, detail }
            | GeometrySpec::Icosahedron { radius, detail } => {
                self.positive(path, "radius", radius);
                let most = format!("at most {MAX_DETAIL}");
                self.require(detail <= MAX_DETAIL, path, "detail", &most, detail);
            }
            GeometrySpec::Lathe { segments, arc, .. } => {
                let before = self.problems.len();
                self.segments(path, segments, 3);
                self.arc(path, arc);
                self.buildable(path, geometry, before);
            }
            GeometrySpec::Extrude { depth, steps, bevel, .. } => {
                let before = self.problems.len();
                self.positive(path, "depth", depth);
                let most = format!("between 1 and {MAX_SEGMENTS}");
                self.require((1..=MAX_SEGMENTS).contains(&steps), path, "steps", &most, steps);
                if let Some(Bevel { thickness, size, segments }) = bevel {
                    let path = format!("{path}.bevel");
                    self.not_negative(&path, "thickness", thickness);
                    self.require(size.is_finite(), &path, "size", "finite", size);
                    self.segments(&path, segments, 1);
                }
                self.buildable(path, geometry, before);
            }
            GeometrySpec::Shape { .. } => self.buildable(path, geometry, self.problems.len()),
            GeometrySpec::Buffer { .. } => {
                if let Err(error) = geometry.build() {
                    self.problems
                        .push(Problem { path: path.to_owned(), message: error.to_string() });
                }
            }
        }
    }

    fn material(&mut self, path: &str, material: &MaterialSpec) {
        for (slot, map) in material.maps() {
            self.texture(&format!("{path}.{}", slot.name()), map);
        }
        let (MaterialSpec::Basic { alpha_mode, .. } | MaterialSpec::Standard { alpha_mode, .. }) =
            material;
        if let AlphaMode::Cutoff(cutoff) = *alpha_mode {
            self.unit(path, "alpha_mode.cutoff", cutoff);
        }
        match *material {
            MaterialSpec::Basic { opacity, .. } => self.unit(path, "opacity", opacity),
            MaterialSpec::Standard {
                opacity,
                roughness,
                metalness,
                normal_scale,
                light_map_intensity,
                emissive_intensity,
                relief,
                ..
            } => {
                self.not_negative(path, "relief", relief);
                self.not_negative(path, "emissive_intensity", emissive_intensity);
                self.not_negative(path, "light_map_intensity", light_map_intensity);
                self.unit(path, "opacity", opacity);
                self.unit(path, "roughness", roughness);
                self.unit(path, "metalness", metalness.unwrap_or(0.0));
                self.require(
                    normal_scale.is_finite(),
                    path,
                    "normal_scale",
                    "finite",
                    normal_scale,
                );
            }
        }
    }

    fn texture(&mut self, path: &str, texture: &TextureSpec) {
        let TextureSpec { image, pixels, repeat, .. } = texture;
        self.require(repeat.iter().all(|v| v.is_finite()), path, "repeat", "finite", repeat);
        let mut problem = |path, message| self.problems.push(Problem { path, message });
        match (image, pixels) {
            (Some(image), None) => {
                if let Some(Err(error)) = self.files.images.get(image) {
                    problem(format!("{path}.image"), format!("cannot use {image:?}: {error}"));
                }
            }
            (None, Some(rows)) => {
                let width = rows.first().map_or(0, Vec::len);
                if width == 0 || rows.iter().any(|row| row.len() != width) {
                    let message = "must be rows of equal length with at least one colour";
                    problem(format!("{path}.pixels"), message.to_owned());
                }
            }
            _ => problem(path.to_owned(), "must have either image or pixels".to_owned()),
        }
    }
}

impl SceneFile {
    /// Parses JSON without checking values; see [`problems`](Self::problems).
    ///
    /// # Errors
    ///
    /// Fails if the text is not JSON or does not follow the format.
    pub fn parse(json: &str) -> Result<Self, SceneFileError> {
        Ok(serde_json::from_str(json)?)
    }

    /// Every unusable value in the file; empty if it is valid. Other files are not
    /// looked at; [`build_with`](Self::build_with) does that.
    pub fn problems(&self) -> Vec<Problem> {
        self.check(&Files::default())
    }

    fn check(&self, files: &Files) -> Vec<Problem> {
        let mut checker = Checker { problems: Vec::new(), files };
        if self.version != VERSION {
            checker.problems.push(Problem {
                path: "version".to_owned(),
                message: format!("must be {VERSION}, got {}", self.version),
            });
        }
        let intensity = self.environment.as_ref().map_or(0.0, EnvironmentSpec::intensity);
        if !intensity.is_finite() || intensity < 0.0 {
            checker.problems.push(Problem {
                path: "environment.intensity".to_owned(),
                message: format!("must not be negative, got {intensity}"),
            });
        }
        let Look { exposure, bloom, vignette, grain } = self.look;
        checker.not_negative("look", "exposure", exposure);
        checker.not_negative("look", "bloom", bloom);
        checker.unit("look", "vignette", vignette);
        checker.unit("look", "grain", grain);
        if let Some(Lens { focus, aperture }) = self.lens {
            checker.positive("lens", "focus", focus);
            checker.not_negative("lens", "aperture", aperture);
        }
        if let Some(Fog { near, far, scatter, .. }) = self.fog {
            checker.not_negative("fog", "scatter", scatter);
            checker.require(near.is_finite(), "fog", "near", "finite", near);
            checker.require(far.is_finite() && far > near, "fog", "far", "greater than near", far);
        }
        checker.not_negative("scene", "occlusion_radius", self.occlusion_radius);
        checker.camera(&self.camera);
        for (i, object) in self.objects.iter().enumerate() {
            checker.object(&format!("objects[{i}]"), object);
        }
        checker.problems
    }

    /// The path of every image and model the file mentions, each once.
    pub fn files(&self) -> BTreeSet<&str> {
        let (mut images, models) = self.mentions();
        images.extend(models);
        images
    }

    /// The images and the models that the file mentions.
    fn mentions(&self) -> (BTreeSet<&str>, BTreeSet<&str>) {
        let (mut images, mut models) = (BTreeSet::new(), BTreeSet::new());
        let mut pending: Vec<&ObjectSpec> = self.objects.iter().collect();
        while let Some(object) = pending.pop() {
            let maps = object.mesh.iter().flat_map(|mesh| mesh.material.maps());
            images.extend(maps.filter_map(|(_, map)| map.image.as_deref()));
            models.extend(object.model.as_deref());
            pending.extend(&object.children);
        }
        (images, models)
    }

    /// Builds a scene that needs no other files, and its camera. The camera's
    /// aspect ratio is 1 until [`Camera::set_aspect`] is called.
    ///
    /// # Errors
    ///
    /// Fails with every problem found if any value is unusable, or if the file
    /// mentions others; see [`build_with`](Self::build_with).
    pub fn build(&self) -> Result<(Scene, Box<dyn Camera>), SceneFileError> {
        self.build_with(&mut NoLoader)
    }

    /// As [`build`](Self::build), using `loader` to get images and models.
    ///
    /// # Errors
    ///
    /// Fails with every problem found if any value or other file is unusable.
    pub fn build_with(
        &self,
        loader: &mut impl Loader,
    ) -> Result<(Scene, Box<dyn Camera>), SceneFileError> {
        let (images, models) = self.mentions();
        let files = Files {
            images: images.into_iter().map(|p| (p.to_owned(), loader.image(p))).collect(),
            models: models.into_iter().map(|p| (p.to_owned(), loader.model(p))).collect(),
        };
        let problems = self.check(&files);
        if !problems.is_empty() {
            return Err(SceneFileError::Invalid(problems));
        }
        let mut scene = Scene::new();
        scene.background = self.background;
        scene.environment = self.environment.as_ref().map(EnvironmentSpec::build);
        scene.fog = self.fog;
        scene.tone_mapping = self.tone_mapping;
        scene.look = self.look;
        scene.lens = self.lens;
        scene.occlusion_radius = self.occlusion_radius;
        let mut geometries = HashMap::new();
        let mut pending: Vec<_> = self.objects.iter().rev().map(|o| (o, None)).collect();
        while let Some((spec, parent)) = pending.pop() {
            let object = spec.object(&files, &mut geometries)?;
            let id = match parent {
                Some(parent) => scene.add_child(parent, object).expect("parents are added first"),
                None => scene.add(object),
            };
            if let Some(Ok(model)) = spec.model.as_ref().map(|path| &files.models[path]) {
                let mut model = model.clone();
                if let Some(name) = &spec.play {
                    model.play(name).expect("names were checked");
                }
                scene.copy_below(id, &model);
            }
            if let Some(animation) = &spec.animation {
                let animation = animation.build(&spec.name, id);
                scene.animations.push(animation.expect("animations were checked"));
            }
            pending.extend(spec.children.iter().rev().map(|child| (child, Some(id))));
        }
        Ok((scene, self.camera.build()))
    }
}

impl CameraSpec {
    fn build(&self) -> Box<dyn Camera> {
        match *self {
            Self::Perspective { fov, near, far, position: [x, y, z], look_at: [tx, ty, tz] } => {
                Box::new(
                    PerspectiveCamera::new(fov, 1.0, near, far).at(x, y, z).looking_at(tx, ty, tz),
                )
            }
            Self::Orthographic {
                height,
                near,
                far,
                position: [x, y, z],
                look_at: [tx, ty, tz],
            } => Box::new(
                OrthographicCamera::new(height, 1.0, near, far).at(x, y, z).looking_at(tx, ty, tz),
            ),
        }
    }
}

impl ObjectSpec {
    /// `geometries` has those made before, by description: objects of the same shape
    /// share one, so that they are drawn together.
    fn object(
        &self,
        files: &Files,
        geometries: &mut HashMap<String, Geometry>,
    ) -> Result<Object3D, SceneFileError> {
        let kind = match (&self.mesh, &self.light) {
            (Some(mesh), _) => {
                let description = format!("{:?}", mesh.geometry);
                let geometry = match geometries.get(&description) {
                    Some(geometry) => geometry.clone(),
                    None => {
                        let geometry = mesh.geometry.build().map_err(|error| {
                            let (path, message) = ("mesh.geometry".to_owned(), error.to_string());
                            SceneFileError::Invalid(vec![Problem { path, message }])
                        })?;
                        geometries.insert(description, geometry.clone());
                        geometry
                    }
                };
                let planes = mesh.clip_planes.iter();
                let planes: Vec<_> =
                    planes.map(|p| ClipPlane::new(p.normal.into(), p.constant)).collect();
                let built = Mesh::new(geometry, mesh.material.build(files));
                ObjectKind::Mesh(
                    built.cast_shadow(mesh.cast_shadow).tint(mesh.tint).clip_planes(planes),
                )
            }
            (None, Some(light)) => ObjectKind::Light(light.build()),
            (None, None) => ObjectKind::Group,
        };
        let [x, y, z] = self.rotation.map(f32::to_radians);
        let mut transform = Transform {
            position: self.position.into(),
            rotation: Quat::from_euler(EulerRot::XYZ, x, y, z),
            scale: self.scale.into(),
        };
        if let Some(target) = self.look_at {
            transform.look_at(Vec3::from(target));
        }
        Ok(Object3D { name: self.name.clone(), transform, visible: self.visible, kind })
    }
}

impl GeometrySpec {
    fn build(&self) -> Result<Geometry, crate::GeometryError> {
        Ok(match self {
            &Self::Box { size: [w, h, d] } => BoxGeometry::new(w, h, d).into(),
            &Self::Plane { size: [w, h] } => PlaneGeometry::new(w, h).into(),
            &Self::Sphere { radius, segments: [w, h] } => {
                SphereGeometry::new(radius).segments(w, h).into()
            }
            &Self::Cylinder { radius_top, radius_bottom, height, segments } => {
                CylinderGeometry::new(radius_top, radius_bottom, height).segments(segments).into()
            }
            &Self::Cone { radius, height, segments } => {
                ConeGeometry::new(radius, height).segments(segments).into()
            }
            &Self::Torus { radius, tube, segments: [r, t] } => {
                TorusGeometry::new(radius, tube).segments(r, t).into()
            }
            &Self::Circle { radius, segments, arc: [start, length] } => {
                CircleGeometry::new(radius).segments(segments).arc(start, length).into()
            }
            &Self::Ring { inner_radius, outer_radius, segments: [t, p], arc: [start, length] } => {
                let ring = RingGeometry::new(inner_radius, outer_radius);
                ring.segments(t, p).arc(start, length).into()
            }
            &Self::Capsule { radius, height, segments: [c, r] } => {
                CapsuleGeometry::new(radius, height).segments(c, r).into()
            }
            &Self::Octahedron { radius, detail } => {
                OctahedronGeometry::new(radius).detail(detail).into()
            }
            &Self::Icosahedron { radius, detail } => {
                IcosahedronGeometry::new(radius).detail(detail).into()
            }
            Self::Lathe { points, segments, arc: [start, length] } => {
                let lathe = LatheGeometry::new(points.clone()).segments(*segments);
                lathe.arc(*start, *length).build()?
            }
            Self::Shape { points, holes } => {
                let outline = Outline { points: points.clone(), holes: holes.clone() };
                ShapeGeometry::new(outline).build()?
            }
            &Self::Extrude { ref points, ref holes, depth, steps, bevel } => {
                let outline = Outline { points: points.clone(), holes: holes.clone() };
                ExtrudeGeometry { outline, depth, steps, bevel }.build()?
            }
            Self::Buffer { positions, normals, uvs, light_uvs, colors, tint_mask, indices } => {
                let mut buffer = BufferGeometry::new(positions.clone());
                if let Some(normals) = normals {
                    buffer = buffer.normals(normals.clone());
                }
                if let Some(uvs) = uvs {
                    buffer = buffer.uvs(uvs.clone());
                }
                if let Some(uvs) = light_uvs {
                    buffer = buffer.light_uvs(uvs.clone());
                }
                if let Some(colors) = colors {
                    buffer = buffer.colors(colors.clone());
                }
                if let Some(mask) = tint_mask {
                    buffer = buffer.tint_mask(mask.clone());
                }
                if let Some(indices) = indices {
                    buffer = buffer.indices(indices.clone());
                }
                buffer.build()?
            }
        })
    }
}

impl MaterialSpec {
    fn map(&self, slot: MapSlot) -> Option<&TextureSpec> {
        match (self, slot) {
            (Self::Basic { color_map: map, .. }, MapSlot::Color)
            | (Self::Standard { color_map: map, .. }, MapSlot::Color)
            | (Self::Standard { metallic_roughness_map: map, .. }, MapSlot::MetallicRoughness)
            | (Self::Standard { normal_map: map, .. }, MapSlot::Normal)
            | (Self::Standard { occlusion_map: map, .. }, MapSlot::Occlusion)
            | (Self::Standard { emissive_map: map, .. }, MapSlot::Emissive)
            | (Self::Standard { light_map: map, .. }, MapSlot::Light)
            | (Self::Standard { height_map: map, .. }, MapSlot::Height) => map.as_ref(),
            (Self::Basic { .. }, _) => None,
        }
    }

    fn maps(&self) -> impl Iterator<Item = (MapSlot, &TextureSpec)> {
        MapSlot::ALL.into_iter().filter_map(|slot| Some((slot, self.map(slot)?)))
    }

    /// Only for checked files.
    fn build(&self, files: &Files) -> Material {
        let map = |slot| self.map(slot).map(|map| map.build(files));
        match *self {
            Self::Basic {
                color,
                opacity,
                alpha_mode,
                wireframe,
                double_sided,
                fog,
                depth_write,
                ..
            } => BasicMaterial {
                color,
                color_map: map(MapSlot::Color),
                opacity,
                alpha_mode,
                wireframe,
                double_sided,
                fog,
                depth_write,
            }
            .into(),
            Self::Standard {
                color,
                roughness,
                metalness,
                normal_scale,
                emissive,
                emissive_intensity: strength,
                relief,
                light_map_intensity,
                opacity,
                alpha_mode,
                wireframe,
                double_sided,
                fog,
                depth_write,
                ..
            } => {
                let metallic_roughness_map = map(MapSlot::MetallicRoughness);
                let emissive_map = map(MapSlot::Emissive);
                let metal = if metallic_roughness_map.is_some() { 1.0 } else { 0.0 };
                let glow = if emissive_map.is_some() { Color::WHITE } else { Color::BLACK };
                let glow = emissive.unwrap_or(glow);
                StandardMaterial {
                    color,
                    color_map: map(MapSlot::Color),
                    roughness,
                    metalness: metalness.unwrap_or(metal),
                    metallic_roughness_map,
                    normal_map: map(MapSlot::Normal),
                    normal_scale,
                    occlusion_map: map(MapSlot::Occlusion),
                    emissive: Color::linear(
                        glow.r * strength,
                        glow.g * strength,
                        glow.b * strength,
                    ),
                    emissive_map,
                    light_map: map(MapSlot::Light),
                    height_map: map(MapSlot::Height),
                    relief,
                    light_map_intensity,
                    opacity,
                    alpha_mode,
                    wireframe,
                    double_sided,
                    fog,
                    depth_write,
                }
                .into()
            }
        }
    }
}

impl TextureSpec {
    fn build(&self, files: &Files) -> Texture {
        let texture = match (&self.image, &self.pixels) {
            (Some(image), _) => files.images[image].clone().expect("images were checked"),
            (None, pixels) => {
                let rows = pixels.as_deref().unwrap_or_default();
                let pixels: Vec<_> = rows
                    .iter()
                    .flatten()
                    .map(|color| {
                        let [r, g, b] = color.to_srgb8();
                        [r, g, b, 255]
                    })
                    .collect();
                let height = rows.len() as u32;
                Texture::new(pixels.len() as u32 / height.max(1), height, pixels)
                    .expect("pixels were checked")
            }
        };
        let [across, up] = self.repeat;
        texture.repeat(across, up).filter(self.filter).wrap(self.wrap)
    }
}

impl LightSpec {
    fn build(&self) -> Light {
        match *self {
            Self::Ambient { color, intensity } => AmbientLight { color, intensity }.into(),
            Self::Hemisphere { color, ground_color, intensity } => {
                HemisphereLight { color, ground_color, intensity }.into()
            }
            Self::Directional {
                color,
                intensity,
                cast_shadow,
                angular_size,
                baked,
                shadow_area,
            } => {
                let shadow_area = shadow_area.map(|area| ShadowArea {
                    center: area.center.into(),
                    half_size: area.half_size,
                });
                DirectionalLight { color, intensity, cast_shadow, angular_size, baked, shadow_area }
                    .into()
            }
            Self::Point { color, intensity, cast_shadow, radius, baked } => {
                PointLight { color, intensity, cast_shadow, radius, baked }.into()
            }
            Self::Spot { color, intensity, angle, penumbra, cast_shadow, radius, baked } => {
                SpotLight { color, intensity, angle, penumbra, cast_shadow, radius, baked }.into()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str =
        r#"{"version": 1, "camera": {"type": "perspective", "position": [0, 0, 5]}}"#;

    /// Has any image but `gone.png`, and the model `duck.glb`.
    struct TestLoader(Texture);

    impl Loader for TestLoader {
        fn image(&mut self, path: &str) -> Result<Texture, String> {
            if path == "gone.png" { Err("no".to_owned()) } else { Ok(self.0.clone()) }
        }

        fn model(&mut self, path: &str) -> Result<Scene, String> {
            let mut scene = Scene::new();
            let beak = scene.add(Object3D { name: "beak".to_owned(), ..Object3D::group() });
            for (name, to) in [("swim", Vec3::Z), ("dive", Vec3::NEG_Y)] {
                let there = Channel::Position(Curve::linear([(0.0, to)]).unwrap());
                scene.animations.push(Animation::new(name).with(beak, there));
            }
            scene.animations[1].weight = 0.0;
            if path == "duck.glb" { Ok(scene) } else { Err("no".to_owned()) }
        }
    }

    fn with_objects(objects: &str) -> SceneFile {
        let json = format!(
            r#"{{"version": 1, "camera": {{"type": "perspective", "position": [0, 0, 5]}}, "objects": {objects}}}"#
        );
        SceneFile::parse(&json).unwrap()
    }

    #[test]
    fn the_documented_example_is_valid() {
        let guide = include_str!("../../../docs/scene-format.md");
        let example = guide.split("```").nth(1).unwrap().strip_prefix("json").unwrap();
        let file: SceneFile = serde_json::from_str(example).unwrap();
        assert_eq!(file.problems(), []);
    }

    #[test]
    fn a_minimal_file_is_an_empty_scene() {
        let (scene, camera) = SceneFile::parse(MINIMAL).unwrap().build().unwrap();
        assert!(scene.is_empty());
        assert_eq!(camera.transform().position, Vec3::new(0.0, 0.0, 5.0));
    }

    #[test]
    fn nesting_becomes_hierarchy() {
        let file = with_objects(
            r#"[{"name": "arm", "position": [1, 0, 0], "children": [
                {"name": "hand", "position": [2, 0, 0], "mesh": {"geometry": {"type": "box", "size": [1, 1, 1]}}}
            ]}]"#,
        );
        let (scene, _) = file.build().unwrap();
        let hand = scene.find("hand").unwrap();
        assert_eq!(scene.parent(hand), scene.find("arm"));
        assert_eq!(
            scene.world_matrix(hand).unwrap().transform_point3(Vec3::ZERO),
            Vec3::new(3.0, 0.0, 0.0)
        );
        assert_eq!(scene[hand].mesh().unwrap().geometry.kind(), "box");
    }

    #[test]
    fn every_problem_is_reported_with_its_path() {
        let file = with_objects(
            r#"[{"children": [{"mesh": {
                "geometry": {"type": "sphere", "radius": -1, "segments": [9999, 16]},
                "material": {"type": "standard", "roughness": 2}
            }}]},
            {"mesh": {"geometry": {"type": "buffer", "positions": [[0, 0, 0]], "indices": [0, 0, 7]}}}]"#,
        );
        let paths: Vec<_> = file.problems().into_iter().map(|p| p.path).collect();
        assert_eq!(
            paths,
            [
                "objects[0].children[0].mesh.geometry.radius",
                "objects[0].children[0].mesh.geometry.segments",
                "objects[0].children[0].mesh.material.roughness",
                "objects[1].mesh.geometry",
            ]
        );
        assert!(matches!(file.build(), Err(SceneFileError::Invalid(p)) if p.len() == 4));
    }

    #[test]
    fn typos_are_errors_that_name_the_field() {
        let json = MINIMAL.replace("position", "positoin");
        let error = SceneFile::parse(&json).unwrap_err().to_string();
        assert!(error.contains("positoin") && error.contains("position"), "{error}");
        let json = MINIMAL.replace("\"version\": 1", "\"version\": 1, \"objcets\": []");
        assert!(SceneFile::parse(&json).unwrap_err().to_string().contains("objcets"));
    }

    #[test]
    fn unknown_versions_are_refused() {
        let file = SceneFile::parse(&MINIMAL.replace("\"version\": 1", "\"version\": 2")).unwrap();
        assert_eq!(file.problems()[0].path, "version");
    }

    #[test]
    fn textures_come_from_pixels_or_images() {
        let file = with_objects(
            r##"[
                {"mesh": {"geometry": {"type": "plane", "size": [1, 1]}, "material": {"type": "basic",
                    "color_map": {"pixels": [["#f00", "#0f0"], ["#00f", "#fff"], ["#000", "#123456"]],
                                  "repeat": [2, 3], "filter": "nearest", "wrap": "clamp"}}}},
                {"children": [{"mesh": {"geometry": {"type": "plane", "size": [1, 1]},
                    "material": {"type": "standard", "color_map": {"image": "wood.png"}}}}]}
            ]"##,
        );
        assert_eq!(file.problems(), []);
        assert!(file.files().into_iter().eq(["wood.png"]));
        let wood = Texture::new(1, 1, vec![[1, 2, 3, 4]]).unwrap();
        let mut loader = TestLoader(wood.clone());
        let (scene, _) = file.build_with(&mut loader).unwrap();
        let maps: Vec<&Texture> = scene
            .traverse()
            .filter_map(|v| v.object.mesh()?.material.map(MapSlot::Color))
            .collect();
        assert_eq!((maps[0].data().width(), maps[0].data().height()), (2, 3));
        assert_eq!(maps[0].data().pixels()[2], [0, 0, 255, 255]);
        assert_eq!(maps[0].data().pixels()[5], [0x12, 0x34, 0x56, 255]);
        assert_eq!(
            (maps[0].repeat, maps[0].filter, maps[0].wrap),
            ([2.0, 3.0], Filter::Nearest, [Wrap::Clamp; 2])
        );
        assert_eq!(maps[1], &wood);
    }

    #[test]
    fn models_become_children() {
        let mut loader = TestLoader(Texture::new(1, 1, vec![[0; 4]]).unwrap());
        let file = with_objects(
            r#"[{"name": "a", "model": "duck.glb", "position": [1, 0, 0],
                 "children": [{"name": "hat"}]}, {"name": "b", "model": "duck.glb"}]"#,
        );
        assert!(file.files().into_iter().eq(["duck.glb"]));
        let (scene, _) = file.build_with(&mut loader).unwrap();
        let names: Vec<_> = scene.traverse().map(|v| v.object.name.as_str()).collect();
        assert_eq!(names, ["a", "beak", "hat", "b", "beak"]);

        let file = with_objects(
            r#"[{"model": "gone.glb"}, {"model": "duck.glb", "light": {"type": "point", "intensity": 1}}]"#,
        );
        let Err(SceneFileError::Invalid(problems)) = file.build_with(&mut loader) else {
            panic!("must fail")
        };
        let paths: Vec<_> = problems.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(paths, ["objects[0].model", "objects[1].model"]);
    }

    #[test]
    fn equal_shapes_share_a_geometry() {
        let mesh =
            |size| format!(r#"{{"mesh": {{"geometry": {{"type": "box", "size": {size}}}}}}}"#);
        let [a, b] = ["[1, 2, 3]", "[1, 2, 4]"].map(mesh);
        let file = with_objects(&format!("[{a}, {b}, {a}]"));
        let (scene, _) = file.build_with(&mut NoLoader).unwrap();
        let shapes: Vec<_> = scene
            .traverse()
            .map(|visit| std::sync::Arc::as_ptr(visit.object.mesh().unwrap().geometry.as_arc()))
            .collect();
        assert_eq!(shapes[0], shapes[2]);
        assert_ne!(shapes[0], shapes[1]);
    }

    #[test]
    fn objects_and_models_can_move() {
        let mut loader = TestLoader(Texture::new(1, 1, vec![[0; 4]]).unwrap());
        let file = with_objects(
            r#"[{"name": "lift", "position": [9, 9, 9], "animation": {
                    "times": [0, 2, 4], "position": [[0, 0, 0], [0, 2, 0], [0, 0, 0]],
                    "rotation": [[0, 0, 0], [0, 180, 0], [0, 360, 0]], "start": 1}},
                {"name": "duck", "model": "duck.glb", "play": "dive"}]"#,
        );
        assert_eq!(file.problems(), []);
        let (mut scene, _) = file.build_with(&mut loader).unwrap();
        scene.animate(2.0);
        let lift = scene[scene.find("lift").unwrap()].transform;
        assert_eq!((lift.position, lift.scale), (Vec3::Y, Vec3::ONE));
        assert!((lift.rotation * Vec3::X).abs_diff_eq(Vec3::NEG_Z, 1e-5));
        assert_eq!(scene[scene.find("beak").unwrap()].transform.position, Vec3::NEG_Y);
        let playing = scene.animations.iter().map(|a| (a.name.as_str(), a.weight > 0.0));
        assert!(playing.eq([("lift", true), ("swim", false), ("dive", true)]));
    }

    #[test]
    fn animation_problems_are_reported_with_their_paths() {
        let file = with_objects(
            r#"[{"animation": {"times": []}},
                {"animation": {"times": [1, 0.5, -1], "scale": [[1, 1, 1]]}},
                {"look_at": [0, 0, 1], "animation": {"times": [0], "rotation": [[0, 0, 0]]}},
                {"play": "swim"}, {"model": "duck.glb", "play": "fly"}]"#,
        );
        let mut loader = TestLoader(Texture::new(1, 1, vec![[0; 4]]).unwrap());
        let Err(SceneFileError::Invalid(problems)) = file.build_with(&mut loader) else {
            panic!("must fail")
        };
        let paths: Vec<_> = problems.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "objects[0].animation.times",
                "objects[0].animation",
                "objects[1].animation.times[1]",
                "objects[1].animation.times[2]",
                "objects[1].animation.times[2]",
                "objects[1].animation.scale",
                "objects[2].animation.rotation",
                "objects[3].play",
                "objects[4].play",
            ]
        );
        assert_eq!(problems[8].message, r#"must be one of ["swim", "dive"], got "fly""#);
    }

    #[test]
    fn maps_make_their_factors_neutral_unless_given() {
        let material = |fields: &str| {
            let file = with_objects(&format!(
                r##"[{{"mesh": {{"geometry": {{"type": "plane", "size": [1, 1]}},
                    "material": {{"type": "standard", {fields}}}}}}}]"##
            ));
            let (scene, _) = file.build().unwrap();
            let Material::Standard(m) = scene[scene.roots()[0]].mesh().unwrap().material.clone()
            else {
                panic!("not standard")
            };
            m
        };
        let map = r##"{"pixels": [["#fff"]]}"##;
        let m = material(r#""alpha_mode": {"cutoff": 0.5}"#);
        assert_eq!((m.metalness, m.emissive), (0.0, Color::BLACK));
        assert_eq!(m.alpha_mode, AlphaMode::Cutoff(0.5));
        let maps = format!(r#""metallic_roughness_map": {map}, "emissive_map": {map}"#);
        let m = material(&maps);
        assert_eq!((m.metalness, m.emissive), (1.0, Color::WHITE));
        let m = material(&format!(r##"{maps}, "metalness": 0.25, "emissive": "#000""##));
        assert_eq!((m.metalness, m.emissive), (0.25, Color::BLACK));
    }

    #[test]
    fn light_maps_and_baked_lights_are_read() {
        let file = with_objects(
            r##"[{"mesh": {
                    "geometry": {"type": "buffer", "positions": [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
                        "light_uvs": [[0, 0], [0.5, 0], [0, 0.5]]},
                    "material": {"type": "standard", "light_map": {"pixels": [["#fff"]]},
                        "light_map_intensity": 9}}},
                {"light": {"type": "point", "intensity": 1, "baked": true}},
                {"light": {"type": "directional", "intensity": 1}}]"##,
        );
        let (scene, _) = file.build().unwrap();
        let [mesh, point, sun] = scene.roots() else { panic!("not three objects") };
        let mesh = scene[*mesh].mesh().unwrap();
        assert_eq!(mesh.geometry.light_uvs()[1], [0.5, 0.0]);
        assert_eq!(mesh.geometry.uvs()[1], [0.0, 0.0]);
        assert!(mesh.material.map(MapSlot::Light).is_some());
        assert!(matches!(&mesh.material, Material::Standard(m) if m.light_map_intensity == 9.0));
        assert!(scene[*point].light().unwrap().is_baked());
        assert!(!scene[*sun].light().unwrap().is_baked());
    }

    #[test]
    fn vertex_colors_are_read() {
        let triangle = |colors: &str| {
            with_objects(&format!(
                r##"[{{"mesh": {{"geometry": {{"type": "buffer",
                    "positions": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "colors": {colors},
                    "tint_mask": [0, 1, 0.5]}}, "tint": "#0f0"}}}}]"##
            ))
        };
        let (scene, _) = triangle(r##"["#f00", "#0f0", "#00f"]"##).build().unwrap();
        let mesh = scene[scene.roots()[0]].mesh().unwrap();
        assert_eq!(mesh.geometry.colors()[1], Color::linear(0.0, 1.0, 0.0));
        assert_eq!(mesh.geometry.tint_mask(), [0.0, 1.0, 0.5]);
        assert_eq!(mesh.tint, Color::linear(0.0, 1.0, 0.0));
        let problems = triangle(r##"["#f00"]"##).problems();
        assert_eq!(problems[0].message, "colors has 1 entries, expected one per vertex (3)");
    }

    #[test]
    fn all_shapes_are_read() {
        let shape = |geometry: &str| {
            with_objects(&format!(r#"[{{"mesh": {{"geometry": {{"type": {geometry}}}}}}}]"#))
        };
        let square = r#""points": [[0, 0], [1, 0], [1, 1], [0, 1]]"#;
        let hole = r#""holes": [[[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8]]]"#;
        for (json, kind, triangles) in [
            (r#""circle", "radius": 1"#, "circle", 32),
            (r#""circle", "radius": 1, "segments": 6, "arc": [0, 90]"#, "circle", 6),
            (r#""ring", "inner_radius": 1, "outer_radius": 2"#, "ring", 64),
            (r#""capsule", "radius": 1, "height": 2"#, "capsule", 8 * (2 * 9 - 2)),
            (r#""octahedron", "radius": 1"#, "octahedron", 8),
            (r#""icosahedron", "radius": 1, "detail": 1"#, "icosahedron", 80),
            (r#""lathe", "points": [[1, 0], [1, 1]]"#, "lathe", 24),
            (&format!(r#""shape", {square}"#), "shape", 2),
            (&format!(r#""shape", {square}, {hole}"#), "shape", 8),
            (&format!(r#""extrude", {square}, "depth": 1, "steps": 2"#), "extrude", 4 + 16),
            (
                &format!(
                    r#""extrude", {square}, "depth": 1,
                    "bevel": {{"thickness": 0.1, "size": 0.1, "segments": 1}}"#
                ),
                "extrude",
                4 + 24,
            ),
        ] {
            let (scene, _) = shape(json).build().unwrap();
            let geometry = &scene[scene.roots()[0]].mesh().unwrap().geometry;
            assert_eq!((geometry.kind(), geometry.triangle_count()), (kind, triangles), "{json}");
        }
        for (json, path) in [
            (r#""circle", "radius": 1, "arc": [0, 400]"#, ".arc[1]"),
            (r#""ring", "inner_radius": 2, "outer_radius": 1"#, ".outer_radius"),
            (r#""icosahedron", "radius": 1, "detail": 1000"#, ".detail"),
            (r#""lathe", "points": [[1, 0]]"#, ""),
            (r#""shape", "points": [[0, 0], [1, 1]]"#, ""),
            (&format!(r#""extrude", {square}, "depth": 0"#), ".depth"),
        ] {
            let problems = shape(json).problems();
            assert_eq!(problems.len(), 1, "{json}: {problems:?}");
            assert_eq!(problems[0].path, format!("objects[0].mesh.geometry{path}"));
        }
    }

    #[test]
    fn relief_and_occlusion_are_read() {
        let wall = |relief: &str| {
            let json = format!(
                r##"[{{"mesh": {{"geometry": {{"type": "plane", "size": [1, 1]}}, "material":
                {{"type": "standard", "height_map": {{"pixels": [["#ffffff"]]}}, "relief": {relief}}}}}}}]"##
            );
            with_objects(&json)
        };
        let (scene, _) = wall("0.1").build().unwrap();
        let mesh = scene.traverse().next().unwrap().object.mesh().unwrap();
        assert!(mesh.material.map(MapSlot::Height).is_some());
        assert!(matches!(&mesh.material, Material::Standard(m) if m.relief == 0.1));
        assert_eq!(wall("-1").problems().len(), 1);

        assert_eq!(SceneFile::parse(MINIMAL).unwrap().build().unwrap().0.occlusion_radius, 0.5);
        let radius = |r: &str| MINIMAL.replacen('{', &format!(r#"{{"occlusion_radius": {r}, "#), 1);
        let file = SceneFile::parse(&radius("2")).unwrap();
        assert_eq!(file.build().unwrap().0.occlusion_radius, 2.0);
        assert_eq!(SceneFile::parse(&radius("-1")).unwrap().problems().len(), 1);
    }

    #[test]
    fn additive_materials_and_depth_are_read() {
        let file = with_objects(
            r##"[{"mesh": {"geometry": {"type": "plane", "size": [1, 1]},
                "material": {"type": "basic", "alpha_mode": "add"}}},
                {"mesh": {"geometry": {"type": "plane", "size": [1, 1]},
                "material": {"type": "standard", "opacity": 0.5, "depth_write": true}}}]"##,
        );
        let (scene, _) = file.build().unwrap();
        let material = |i: usize| &scene[scene.roots()[i]].mesh().unwrap().material;
        assert_eq!(material(0).alpha_mode(), AlphaMode::Add);
        assert_eq!([material(0), material(1)].map(Material::is_transparent), [true, true]);
        assert_eq!([material(0), material(1)].map(Material::writes_depth), [false, true]);
    }

    #[test]
    fn clip_planes_are_read() {
        let planes = |planes: &str| {
            with_objects(&format!(
                r#"[{{"mesh": {{"geometry": {{"type": "box", "size": [1, 1, 1]}}, "clip_planes": {planes}}}}}]"#
            ))
        };
        let (scene, _) = planes(r#"[{"normal": [0, 1, 0], "constant": 2}]"#).build().unwrap();
        let mesh = scene[scene.roots()[0]].mesh().unwrap();
        assert_eq!(mesh.clip_planes, [ClipPlane::new(Vec3::Y, 2.0)]);
        let plane = r#"{"normal": [1, 0, 0]}"#;
        let many = planes(&format!("[{}]", [plane; 5].join(",")));
        assert_eq!(many.problems()[0].path, "objects[0].mesh.clip_planes");
        let flat = planes(r#"[{"normal": [0, 0, 0]}]"#).problems();
        assert_eq!(flat[0].path, "objects[0].mesh.clip_planes[0].normal");
    }

    #[test]
    fn fog_is_read() {
        let fog = |fog: &str| {
            let json = MINIMAL.replacen('{', &format!(r##"{{"fog": {fog}, "##), 1);
            SceneFile::parse(&json).unwrap()
        };
        let (scene, _) = fog(r##"{"color": "#fff", "near": 5, "far": 20}"##).build().unwrap();
        assert_eq!(scene.fog, Some(Fog::new(Color::WHITE, 5.0, 20.0)));
        let wrong = fog(r##"{"color": "#fff", "near": 5, "far": 5}"##);
        assert_eq!(wrong.problems()[0].path, "fog.far");
        let lit = fog(r##"{"color": "#fff", "near": 5, "far": 20, "scatter": 0.1}"##);
        let expected = Fog::new(Color::WHITE, 5.0, 20.0).scatter(0.1);
        assert_eq!(lit.build().unwrap().0.fog, Some(expected));
        let wrong = fog(r##"{"color": "#fff", "near": 5, "far": 20, "scatter": -1}"##);
        assert_eq!(wrong.problems()[0].path, "fog.scatter");

        let file = with_objects(
            r##"[{"mesh": {"geometry": {"type": "plane", "size": [1, 1]},
                "material": {"type": "basic", "fog": false}}},
                {"mesh": {"geometry": {"type": "plane", "size": [1, 1]}}}]"##,
        );
        let (scene, _) = file.build().unwrap();
        let fog = |i: usize| scene[scene.roots()[i]].mesh().unwrap().material.has_fog();
        assert_eq!([fog(0), fog(1)], [false, true]);
    }

    #[test]
    fn looks_and_strong_lamps_are_read() {
        let look = |look: &str| MINIMAL.replacen('{', &format!(r#"{{"look": {look}, "#), 1);
        let file = SceneFile::parse(&look(r#"{"exposure": 2, "bloom": 0.1}"#)).unwrap();
        assert_eq!(file.build().unwrap().0.look, Look::new().exposure(2.0).bloom(0.1));
        let wrong = look(r#"{"exposure": -1, "bloom": -1, "vignette": 2, "grain": 2}"#);
        assert_eq!(SceneFile::parse(&wrong).unwrap().problems().len(), 4);
        assert!(SceneFile::parse(&look(r#"{"blom": 1}"#)).is_err());

        let lens = |lens: &str| MINIMAL.replacen('{', &format!(r#"{{"lens": {lens}, "#), 1);
        let file = SceneFile::parse(&lens(r#"{"focus": 3, "aperture": 0.02}"#)).unwrap();
        assert_eq!(file.build().unwrap().0.lens, Some(Lens::new(3.0, 0.02)));
        let wrong = lens(r#"{"focus": 0, "aperture": -1}"#);
        assert_eq!(SceneFile::parse(&wrong).unwrap().problems().len(), 2);
        assert!(SceneFile::parse(&lens(r#"{"focus": 3}"#)).is_err());

        let file = with_objects(
            r##"[{"mesh": {"geometry": {"type": "plane", "size": [1, 1]},
                "material": {"type": "standard", "emissive": "#f00", "emissive_intensity": 9}}}]"##,
        );
        let (scene, _) = file.build().unwrap();
        let material = &scene[scene.roots()[0]].mesh().unwrap().material;
        let Material::Standard(material) = material else { panic!("not standard") };
        assert_eq!(material.emissive, Color::linear(9.0, 0.0, 0.0));
    }

    #[test]
    fn lights_have_a_size() {
        let size = |size: &str| {
            with_objects(&format!(
                r#"[{{"light": {{"type": "directional", "intensity": 1{size}}}}}]"#
            ))
        };
        let read = |file: SceneFile| {
            let (scene, _) = file.build().unwrap();
            let Some(Light::Directional(light)) = scene[scene.roots()[0]].light().copied() else {
                panic!("not a directional light")
            };
            light.angular_size
        };
        assert_eq!(read(size("")), 0.53);
        assert_eq!(read(size(r#", "angular_size": 12"#)), 12.0);
        for wrong in ["-1", "91"] {
            let problems = size(&format!(r#", "angular_size": {wrong}"#)).problems();
            assert_eq!(problems[0].path, "objects[0].light.angular_size");
        }
    }

    #[test]
    fn shadow_areas_are_read() {
        let file = |half_size: &str| {
            with_objects(&format!(
                r#"[{{"light": {{"type": "directional", "intensity": 1, "cast_shadow": true,
                    "shadow_area": {{"center": [1, 2, 3], "half_size": {half_size}}}}}}}]"#
            ))
        };
        let (scene, _) = file("20").build().unwrap();
        let Some(Light::Directional(light)) = scene[scene.roots()[0]].light().copied() else {
            panic!("not a directional light")
        };
        let expected = ShadowArea { center: Vec3::new(1.0, 2.0, 3.0), half_size: 20.0 };
        assert_eq!(light.shadow_area, Some(expected));
        assert_eq!(file("0").problems()[0].path, "objects[0].light.shadow_area.half_size");
    }

    #[test]
    fn hemisphere_lights_are_read() {
        let file = with_objects(
            r##"[{"light": {"type": "hemisphere", "color": "#f00", "ground_color": "#0f0", "intensity": 2}},
                {"light": {"type": "hemisphere", "intensity": -1}}]"##,
        );
        let [sky, _] = &file.objects[..] else { panic!("not two objects") };
        let expected = HemisphereLight::new(0xff0000, 0x00ff00, 2.0);
        assert_eq!(sky.light.as_ref().unwrap().build(), expected.into());
        assert_eq!(file.problems()[0].path, "objects[1].light.intensity");
        assert_eq!(file.problems().len(), 1);
    }

    #[test]
    fn lamps_and_what_blocks_them_are_read() {
        let lamp = r#""light": {"type": "point", "intensity": 1"#;
        let file = with_objects(&format!(
            r#"[{{{lamp}, "cast_shadow": true, "radius": 0.2}}}}, {{{lamp}}}}},
                {{"mesh": {{"geometry": {{"type": "box", "size": [1, 1, 1]}}, "cast_shadow": false}}}},
                {{"mesh": {{"geometry": {{"type": "box", "size": [1, 1, 1]}}}}}}]"#
        ));
        let (scene, _) = file.build().unwrap();
        let [first, second, glass, wall] = scene.roots() else { panic!("not four") };
        let read = |id| match scene[id].light() {
            Some(Light::Point(light)) => (light.cast_shadow, light.radius),
            _ => panic!("not a lamp"),
        };
        assert_eq!((read(*first), read(*second)), ((true, 0.2), (false, 0.05)));
        assert!(!scene[*glass].mesh().unwrap().cast_shadow);
        assert!(scene[*wall].mesh().unwrap().cast_shadow);
        let problems = with_objects(&format!(r#"[{{{lamp}, "radius": -1}}}}]"#)).problems();
        assert_eq!(problems[0].path, "objects[0].light.radius");
    }

    #[test]
    fn spotlights_are_read() {
        let file = with_objects(
            r##"[{"light": {"type": "spot", "color": "#f00", "intensity": 2, "angle": 20,
                    "penumbra": 0.5, "cast_shadow": true, "radius": 0.1, "baked": true}},
                {"light": {"type": "spot", "intensity": 1}},
                {"light": {"type": "spot", "intensity": 1, "angle": 0, "penumbra": 2, "radius": -1}},
                {"light": {"type": "spot", "intensity": 1, "angle": 91}}]"##,
        );
        let built: Vec<_> =
            file.objects.iter().map(|o| o.light.as_ref().unwrap().build()).collect();
        let all = SpotLight::new(0xff0000, 2.0).angle(20.0).penumbra(0.5).cast_shadow(true);
        assert_eq!(built[0], all.radius(0.1).baked(true).into());
        assert_eq!(built[1], SpotLight::new(0xffffff, 1.0).into());
        let problems: Vec<_> = file.problems().into_iter().map(|p| p.path).collect();
        let expected = ["2].light.radius", "2].light.angle", "2].light.penumbra", "3].light.angle"];
        assert_eq!(problems, expected.map(|end| format!("objects[{end}")));
    }

    #[test]
    fn texture_problems_are_reported_with_their_paths() {
        let mesh = |map: &str| {
            format!(
                r#"{{"mesh": {{"geometry": {{"type": "plane", "size": [1, 1]}},
                    "material": {{"type": "basic", "color_map": {map}}}}}}}"#
            )
        };
        let maps = [
            r##"{}"##,
            r##"{"image": "a.png", "pixels": [["#fff"]]}"##,
            r##"{"pixels": [["#fff"], []]}"##,
            r##"{"pixels": []}"##,
            r##"{"image": "gone.png"}"##,
        ];
        let file = with_objects(&format!("[{}]", maps.map(mesh).join(",")));
        assert_eq!(file.problems().len(), 4);
        let mut loader = TestLoader(Texture::new(1, 1, vec![[0; 4]]).unwrap());
        let Err(SceneFileError::Invalid(problems)) = file.build_with(&mut loader) else {
            panic!("must fail")
        };
        let paths: Vec<_> = problems.iter().map(|p| p.path.as_str()).collect();
        let map = |i| format!("objects[{i}].mesh.material.color_map");
        let expected = [map(0), map(1), map(2) + ".pixels", map(3) + ".pixels", map(4) + ".image"];
        assert_eq!(paths, expected);
        assert_eq!(problems[4].message, "cannot use \"gone.png\": no");
        assert!(file.build().is_err());
    }

    #[test]
    fn files_survive_serialisation() {
        let file = with_objects(
            r##"[{"look_at": [1, 2, 3], "light": {"type": "directional", "color": "#ffeedd", "intensity": 2}}]"##,
        );
        let json = serde_json::to_string(&file).unwrap();
        let again = SceneFile::parse(&json).unwrap();
        assert_eq!(serde_json::to_string(&again).unwrap(), json);
        assert!(json.contains("#ffeedd"));
    }
}
