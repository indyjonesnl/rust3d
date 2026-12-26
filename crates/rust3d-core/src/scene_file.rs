//! Scenes as JSON, for tools and AI agents that would rather not write Rust.
//!
//! A [`SceneFile`] is parsed strictly: unknown fields are errors, and
//! [`SceneFile::problems`] reports every out-of-range value at once, each with
//! the path to the offending field. The format is documented in
//! `docs/scene-format.md`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Display,
};

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    AmbientLight, BasicMaterial, BoxGeometry, BufferGeometry, Camera, Color, ConeGeometry,
    CylinderGeometry, DirectionalLight, Filter, Geometry, Light, Material, Mesh, Object3D,
    ObjectKind, OrthographicCamera, PerspectiveCamera, PlaneGeometry, PointLight, Scene,
    SphereGeometry, StandardMaterial, Texture, TorusGeometry, Transform, Wrap,
};

/// The only format version there is so far.
pub const VERSION: u32 = 1;

/// Tessellation is quadratic in this, so it is capped to keep a typo from
/// exhausting memory.
const MAX_SEGMENTS: u32 = 1024;

/// A complete scene and the camera to view it with.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneFile {
    /// Format version; must be [`VERSION`].
    pub version: u32,
    /// Background colour.
    #[serde(default)]
    pub background: Color,
    /// The viewpoint.
    pub camera: CameraSpec,
    /// Top-level objects.
    #[serde(default)]
    pub objects: Vec<ObjectSpec>,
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

/// One object: a mesh, a light, or (with neither) a group.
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
    /// Objects that move with this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ObjectSpec>,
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
    /// See [`BufferGeometry`].
    Buffer {
        positions: Vec<[f32; 3]>,
        #[serde(default)]
        normals: Option<Vec<[f32; 3]>>,
        #[serde(default)]
        uvs: Option<Vec<[f32; 2]>>,
        #[serde(default)]
        indices: Option<Vec<u32>>,
    },
}

/// A surface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(missing_docs, reason = "fields mirror the material structs they build")]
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
        wireframe: bool,
        #[serde(default)]
        double_sided: bool,
    },
    /// See [`StandardMaterial`].
    Standard {
        #[serde(default = "defaults::white")]
        color: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_map: Option<TextureSpec>,
        #[serde(default = "defaults::one")]
        roughness: f32,
        #[serde(default)]
        metalness: f32,
        #[serde(default)]
        emissive: Color,
        #[serde(default = "defaults::one")]
        opacity: f32,
        #[serde(default)]
        wireframe: bool,
        #[serde(default)]
        double_sided: bool,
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
    /// See [`DirectionalLight`].
    Directional {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
        #[serde(default)]
        cast_shadow: bool,
    },
    /// See [`PointLight`].
    Point {
        #[serde(default = "defaults::white")]
        color: Color,
        intensity: f32,
    },
}

mod defaults {
    use crate::Color;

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
}

impl Default for MaterialSpec {
    fn default() -> Self {
        Self::Standard {
            color: Color::WHITE,
            color_map: None,
            roughness: 1.0,
            metalness: 0.0,
            emissive: Color::BLACK,
            opacity: 1.0,
            wireframe: false,
            double_sided: false,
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

/// Images by the path that scene files know them by, or why they are unusable.
type Images = BTreeMap<String, Result<Texture, String>>;

/// Collects problems along with where they were found.
struct Checker<'a> {
    problems: Vec<Problem>,
    /// Empty if images have not been loaded.
    images: &'a Images,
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
            | LightSpec::Directional { intensity, .. }
            | LightSpec::Point { intensity, .. }) = *light;
            self.not_negative(&format!("{path}.light"), "intensity", intensity);
        }
        for (i, child) in object.children.iter().enumerate() {
            self.object(&format!("{path}.children[{i}]"), child);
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
            GeometrySpec::Buffer { .. } => {
                if let Err(error) = geometry.build() {
                    self.problems
                        .push(Problem { path: path.to_owned(), message: error.to_string() });
                }
            }
        }
    }

    fn material(&mut self, path: &str, material: &MaterialSpec) {
        if let Some(map) = material.color_map() {
            self.texture(&format!("{path}.color_map"), map);
        }
        match *material {
            MaterialSpec::Basic { opacity, .. } => self.unit(path, "opacity", opacity),
            MaterialSpec::Standard { opacity, roughness, metalness, .. } => {
                self.unit(path, "opacity", opacity);
                self.unit(path, "roughness", roughness);
                self.unit(path, "metalness", metalness);
            }
        }
    }

    fn texture(&mut self, path: &str, texture: &TextureSpec) {
        let TextureSpec { image, pixels, repeat, .. } = texture;
        self.require(repeat.iter().all(|v| v.is_finite()), path, "repeat", "finite", repeat);
        let mut problem = |path, message| self.problems.push(Problem { path, message });
        match (image, pixels) {
            (Some(image), None) => {
                if let Some(Err(error)) = self.images.get(image) {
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

    /// Every unusable value in the file; empty if it is valid. Images are not
    /// looked at; [`build_with`](Self::build_with) does that.
    pub fn problems(&self) -> Vec<Problem> {
        self.check(&Images::new())
    }

    fn check(&self, images: &Images) -> Vec<Problem> {
        let mut checker = Checker { problems: Vec::new(), images };
        if self.version != VERSION {
            checker.problems.push(Problem {
                path: "version".to_owned(),
                message: format!("must be {VERSION}, got {}", self.version),
            });
        }
        checker.camera(&self.camera);
        for (i, object) in self.objects.iter().enumerate() {
            checker.object(&format!("objects[{i}]"), object);
        }
        checker.problems
    }

    /// The path of every image the file mentions, each once.
    pub fn images(&self) -> BTreeSet<&str> {
        let mut images = BTreeSet::new();
        let mut pending: Vec<&ObjectSpec> = self.objects.iter().collect();
        while let Some(object) = pending.pop() {
            let map = object.mesh.as_ref().and_then(|mesh| mesh.material.color_map());
            images.extend(map.and_then(|map| map.image.as_deref()));
            pending.extend(&object.children);
        }
        images
    }

    /// Builds a scene without images, and its camera. The camera's aspect ratio
    /// is 1 until [`Camera::set_aspect`] is called.
    ///
    /// # Errors
    ///
    /// Fails with every problem found if any value is unusable, or if the file
    /// mentions images; see [`build_with`](Self::build_with).
    pub fn build(&self) -> Result<(Scene, Box<dyn Camera>), SceneFileError> {
        self.build_with(|_| Err::<Texture, _>("this program does not load images"))
    }

    /// As [`build`](Self::build), using `load` to get each image by its path. This
    /// crate does not read files, so it leaves that to the caller.
    ///
    /// # Errors
    ///
    /// Fails with every problem found if any value or image is unusable.
    pub fn build_with<E: Display>(
        &self,
        mut load: impl FnMut(&str) -> Result<Texture, E>,
    ) -> Result<(Scene, Box<dyn Camera>), SceneFileError> {
        let images: Images = self
            .images()
            .into_iter()
            .map(|path| (path.to_owned(), load(path).map_err(|e| e.to_string())))
            .collect();
        let problems = self.check(&images);
        if !problems.is_empty() {
            return Err(SceneFileError::Invalid(problems));
        }
        let mut scene = Scene::new();
        scene.background = self.background;
        let mut pending: Vec<_> = self.objects.iter().rev().map(|o| (o, None)).collect();
        while let Some((spec, parent)) = pending.pop() {
            let object = spec.object(&images)?;
            let id = match parent {
                Some(parent) => scene.add_child(parent, object).expect("parents are added first"),
                None => scene.add(object),
            };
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
    fn object(&self, images: &Images) -> Result<Object3D, SceneFileError> {
        let kind = match (&self.mesh, &self.light) {
            (Some(mesh), _) => {
                let geometry = mesh.geometry.build().map_err(|error| {
                    let path = "mesh.geometry".to_owned();
                    SceneFileError::Invalid(vec![Problem { path, message: error.to_string() }])
                })?;
                ObjectKind::Mesh(Mesh::new(geometry, mesh.material.build(images)))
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
            Self::Buffer { positions, normals, uvs, indices } => {
                let mut buffer = BufferGeometry::new(positions.clone());
                if let Some(normals) = normals {
                    buffer = buffer.normals(normals.clone());
                }
                if let Some(uvs) = uvs {
                    buffer = buffer.uvs(uvs.clone());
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
    fn color_map(&self) -> Option<&TextureSpec> {
        let (Self::Basic { color_map, .. } | Self::Standard { color_map, .. }) = self;
        color_map.as_ref()
    }

    /// Only for checked files.
    fn build(&self, images: &Images) -> Material {
        let color_map = self.color_map().map(|map| map.build(images));
        match *self {
            Self::Basic { color, opacity, wireframe, double_sided, .. } => {
                BasicMaterial { color, color_map, opacity, wireframe, double_sided }.into()
            }
            Self::Standard {
                color,
                roughness,
                metalness,
                emissive,
                opacity,
                wireframe,
                double_sided,
                ..
            } => StandardMaterial {
                color,
                color_map,
                roughness,
                metalness,
                emissive,
                opacity,
                wireframe,
                double_sided,
            }
            .into(),
        }
    }
}

impl TextureSpec {
    fn build(&self, images: &Images) -> Texture {
        let texture = match (&self.image, &self.pixels) {
            (Some(image), _) => images[image].clone().expect("images were checked"),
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
            Self::Directional { color, intensity, cast_shadow } => {
                DirectionalLight { color, intensity, cast_shadow }.into()
            }
            Self::Point { color, intensity } => PointLight { color, intensity }.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str =
        r#"{"version": 1, "camera": {"type": "perspective", "position": [0, 0, 5]}}"#;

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
        assert!(file.images().into_iter().eq(["wood.png"]));
        let wood = Texture::new(1, 1, vec![[1, 2, 3, 4]]).unwrap();
        let (scene, _) = file
            .build_with(|path| {
                assert_eq!(path, "wood.png");
                Ok::<_, String>(wood.clone())
            })
            .unwrap();
        let maps: Vec<&Texture> =
            scene.traverse().filter_map(|v| v.object.mesh()?.material.color_map()).collect();
        assert_eq!((maps[0].data().width(), maps[0].data().height()), (2, 3));
        assert_eq!(maps[0].data().pixels()[2], [0, 0, 255, 255]);
        assert_eq!(maps[0].data().pixels()[5], [0x12, 0x34, 0x56, 255]);
        assert_eq!(
            (maps[0].repeat, maps[0].filter, maps[0].wrap),
            ([2.0, 3.0], Filter::Nearest, Wrap::Clamp)
        );
        assert_eq!(maps[1], &wood);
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
        let Err(SceneFileError::Invalid(problems)) = file.build_with(|path| {
            if path == "a.png" { Ok(Texture::new(1, 1, vec![[0; 4]]).unwrap()) } else { Err("no") }
        }) else {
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
