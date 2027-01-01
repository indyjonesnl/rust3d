//! Draws [`rust3d_core`] scenes with [`wgpu`].
//!
//! [`Renderer`] draws into memory by default, so it needs no window or display
//! server. Whether pixels are computed by a GPU or by a software Vulkan driver
//! is a matter of which adapter is selected; see [`AdapterPreference`].

mod adapter;
#[cfg(feature = "overlay")]
mod atlas;
mod environment;
mod error;
mod film;
mod occlusion;
#[cfg(feature = "overlay")]
mod overlay;
mod quality;
mod renderer;
mod texture;
mod view;

#[cfg(not(target_family = "wasm"))]
pub use adapter::list_adapters;
pub use adapter::{AdapterInfo, AdapterPreference};
pub use error::RenderError;
pub use quality::{ParseQualityError, Quality};
#[cfg(target_family = "wasm")]
pub use renderer::Canvas;
pub use renderer::{
    AndroidWindow, ImageFuture, MAX_LAMP_SHADOWS, MAX_LIGHTS, MAX_VIEWS, Renderer, RendererBuilder,
};
pub use rust3d_assets::{Image, ImageDiff, ImageError};
#[cfg(feature = "overlay")]
pub use rust3d_overlay::Overlay;
pub use view::{View, Viewport};
pub use wgpu;
