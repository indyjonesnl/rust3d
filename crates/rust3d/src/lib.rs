//! An approachable 3D framework, inspired by three.js.
//!
//! ```no_run
//! use rust3d::prelude::*;
//!
//! fn main() -> rust3d::Result<()> {
//!     let mut scene = Scene::new();
//!     scene.add(Mesh::new(
//!         BoxGeometry::new(1.0, 1.0, 1.0),
//!         StandardMaterial::new().color(0x44aa88).roughness(0.5),
//!     ));
//!     scene.add(AmbientLight::new(0xffffff, 0.5));
//!     scene.add(DirectionalLight::new(0xffffff, 3.0).at(2.0, 3.0, 4.0).looking_at(0.0, 0.0, 0.0));
//!
//!     let camera = PerspectiveCamera::new(50.0, 16.0 / 9.0, 0.1, 100.0)
//!         .at(1.5, 1.2, 2.5)
//!         .looking_at(0.0, 0.0, 0.0);
//!
//!     let mut renderer = Renderer::new(1280, 720)?;
//!     renderer.render_image(&scene, &camera)?.save_png("cube.png")?;
//!     Ok(())
//! }
//! ```
//!
//! This crate re-exports the pieces: [`core`] is the scene, [`render`] draws it, [`assets`]
//! reads files. Each can be used alone.
//!
//! # Features
//!
//! - `window`: `window::run`, which shows a scene in a window.
//! - `json`: scene files and reports, in [`core`], and `snapshot`, which writes a
//!   picture and a report of any scene.
//! - `gltf`: glTF models, in [`assets`].
//! - `overlay`: shapes, images and text over scenes or alone, in `overlay`.

/// Compiles the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;

/// Compiles the examples in the guide for agents.
#[cfg(all(doctest, feature = "json"))]
#[doc = include_str!("../../../docs/agents.md")]
struct AgentGuide;

#[cfg(all(feature = "json", not(target_family = "wasm")))]
mod snapshot;
#[cfg(feature = "window")]
pub mod window;

pub use rust3d_assets as assets;
pub use rust3d_core as core;
#[cfg(feature = "overlay")]
pub use rust3d_overlay as overlay;
pub use rust3d_render as render;
#[cfg(all(feature = "json", not(target_family = "wasm")))]
pub use snapshot::{SnapshotError, snapshot};

/// Everything a typical program needs.
pub mod prelude {
    #[cfg(feature = "gltf")]
    pub use rust3d_assets::Gltf;
    pub use rust3d_assets::Image;
    pub use rust3d_core::{
        AlphaMode, AmbientLight, Animation, BasicMaterial, Bevel, BoxGeometry, BufferGeometry,
        Camera, CapsuleGeometry, Channel, CircleGeometry, ClipPlane, Color, ConeGeometry, Curve,
        CylinderGeometry, DirectionalLight, Environment, ExtrudeGeometry, Filter, Fog, Geometry,
        HemisphereLight, Hit, IcosahedronGeometry, IntoObject, LatheGeometry, Lens, Look, Mesh,
        Object3D, ObjectId, OctahedronGeometry, OrbitControls, OrthographicCamera, Outline,
        PerspectiveCamera, PlaneGeometry, PointLight, Ray, RingGeometry, Scene, ShadowArea,
        ShapeGeometry, SphereGeometry, SpotLight, StandardMaterial, Texture, ToneMapping,
        TorusGeometry, Transform, Wrap, math::Vec3,
    };
    pub use rust3d_render::{AdapterPreference, Quality, Renderer, View, Viewport};
}

/// Any error from this framework, so that programs can use `?` throughout.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Drawing failed.
    #[error(transparent)]
    Render(#[from] rust3d_render::RenderError),
    /// A font could not be used.
    #[cfg(feature = "overlay")]
    #[error(transparent)]
    Font(#[from] rust3d_overlay::FontError),
    /// Reading or writing an image failed.
    #[error(transparent)]
    Image(#[from] rust3d_assets::ImageError),
    /// A glTF model could not be used.
    #[cfg(feature = "gltf")]
    #[error(transparent)]
    Gltf(#[from] rust3d_assets::GltfError),
    /// Vertex data was rejected.
    #[error(transparent)]
    Geometry(#[from] rust3d_core::GeometryError),
    /// The keys of an animation were rejected.
    #[error(transparent)]
    Curve(#[from] rust3d_core::CurveError),
    /// Pixels do not form a texture.
    #[error(transparent)]
    Texture(#[from] rust3d_core::TextureError),
    /// A scene graph operation was refused.
    #[error(transparent)]
    Scene(#[from] rust3d_core::SceneError),
    /// A colour string was malformed.
    #[error(transparent)]
    Color(#[from] rust3d_core::ParseColorError),
    /// A scene file could not be used.
    #[cfg(feature = "json")]
    #[error(transparent)]
    SceneFile(#[from] rust3d_core::scene_file::SceneFileError),
    /// A snapshot could not be written.
    #[cfg(all(feature = "json", not(target_family = "wasm")))]
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
    /// No window could be opened.
    #[cfg(feature = "window")]
    #[error("cannot open a window: {0}")]
    Window(#[from] window::WindowError),
}

/// A result with this framework's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;
