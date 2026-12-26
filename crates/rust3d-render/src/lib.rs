//! Draws [`rust3d_core`] scenes with [`wgpu`].
//!
//! [`Renderer`] draws into memory by default, so it needs no window or display
//! server. Whether pixels are computed by a GPU or by a software Vulkan driver
//! is a matter of which adapter is selected; see [`AdapterPreference`].

mod adapter;
mod error;
mod image;
mod renderer;
mod texture;

pub use adapter::{AdapterInfo, AdapterPreference, list_adapters};
pub use error::RenderError;
pub use image::{Image, ImageDiff, ImageError};
pub use renderer::{MAX_LIGHTS, Renderer, RendererBuilder};
pub use wgpu;
