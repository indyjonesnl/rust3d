//! Files that scenes are made of. Knows nothing about GPUs.

#[cfg(feature = "json")]
mod files;
#[cfg(feature = "gltf")]
mod gltf;
mod image;

#[cfg(feature = "json")]
pub use files::FileLoader;
#[cfg(feature = "gltf")]
pub use gltf::{Gltf, GltfError};
pub use image::{Image, ImageDiff, ImageError};
