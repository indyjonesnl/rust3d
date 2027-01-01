//! The renderer-independent half of rust3d: what a scene *is*.
//!
//! This crate knows nothing about GPUs, windows or files on disk. A [`Scene`]
//! is plain data that any renderer can traverse, so it can be built, tested and
//! inspected on a machine that cannot draw.
//!
//! Conventions, shared with three.js: right-handed, +Y up, cameras look along
//! their local -Z, front faces wind counter-clockwise, distances are metres and
//! light intensities match three.js values.

mod animation;
mod camera;
mod clip;
mod color;
mod environment;
mod fog;
mod geometry;
mod lens;
mod light;
mod look;
mod material;
mod orbit;
mod raycast;
#[cfg(feature = "json")]
pub mod report;
mod scene;
#[cfg(feature = "json")]
pub mod scene_file;
mod shapes;
mod texture;
mod transform;

pub use animation::{Animation, Channel, Curve, CurveError, CurveValue, Track};
pub use camera::{Camera, OrthographicCamera, PerspectiveCamera};
pub use clip::ClipPlane;
pub use color::{Color, ParseColorError};
pub use environment::{Environment, ToneMapping};
pub use fog::Fog;
pub use geometry::{
    Aabb, BoxGeometry, BufferGeometry, ConeGeometry, CylinderGeometry, Geometry, GeometryData,
    GeometryError, Influences, PlaneGeometry, SphereGeometry, TorusGeometry,
};
pub use glam as math;
pub use lens::Lens;
pub use light::{
    AmbientLight, DirectionalLight, HemisphereLight, Light, PointLight, ShadowArea, SpotLight,
};
pub use look::Look;
pub use material::{AlphaMode, BasicMaterial, MapSlot, Material, StandardMaterial};
pub use orbit::OrbitControls;
pub use raycast::{Hit, Ray};
pub use scene::{
    IntoObject, Joint, Mesh, Object3D, ObjectId, ObjectKind, Scene, SceneError, Traverse, Visit,
};
pub use shapes::{
    Bevel, CapsuleGeometry, CircleGeometry, ExtrudeGeometry, IcosahedronGeometry, LatheGeometry,
    OctahedronGeometry, Outline, RingGeometry, ShapeGeometry,
};
pub use texture::{Filter, Texture, TextureData, TextureError, Wrap};
pub use transform::Transform;
