use crate::adapter::AdapterPreference;

/// Rendering failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RenderError {
    /// No graphics driver matched the request.
    #[error(
        "no adapter matches {wanted:?}; available: {}. Without a GPU, install a software \
         Vulkan driver (Debian/Ubuntu: mesa-vulkan-drivers)",
        if available.is_empty() { "none".to_owned() } else { available.join(", ") }
    )]
    NoAdapter {
        /// What was asked for.
        wanted: AdapterPreference,
        /// Names of the adapters that do exist.
        available: Vec<String>,
    },
    /// The browser has WebGPU or WebGL 2, but wgpu cannot use it.
    #[error("cannot use this browser's WebGPU or WebGL 2: {0}")]
    Browser(String),
    /// The driver refused to create a device.
    #[error("cannot create a device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
    /// The window cannot be drawn to.
    #[error("cannot create a surface: {0}")]
    Surface(#[from] wgpu::CreateSurfaceError),
    /// The window and the adapter have no colour format in common.
    #[error("the window supports no sRGB colour format on this adapter")]
    NoSurfaceFormat,
    /// The output size is zero or too large.
    #[error("cannot render at {width}x{height}: each side must be between 1 and {max}")]
    Size {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Largest side the adapter supports.
        max: u32,
    },
    /// Unsupported multisampling.
    #[error("cannot use {0} samples per pixel: only 1 and 4 are supported")]
    Samples(u32),
    /// Photos need more than the driver can do.
    #[error("this graphics driver cannot draw photos: it lacks 32-bit numbers in pictures")]
    Photo,
    /// The camera's matrices contain NaN or infinity.
    #[error("the camera is unusable: check that aspect, fov and near/far are positive and finite")]
    Camera,
    /// No views, or too many.
    #[error("cannot draw {count} views in one frame: there must be between 1 and {max}")]
    Views {
        /// Views that were asked for.
        count: usize,
        /// The limit.
        max: usize,
    },
    /// A view is empty or not entirely on the output.
    #[error("{viewport:?} does not fit in an output of {width}x{height}")]
    Viewport {
        /// What was asked for.
        viewport: crate::Viewport,
        /// Width of the output.
        width: u32,
        /// Height of the output.
        height: u32,
    },
    /// An object's world matrix contains NaN or infinity.
    #[error("object {name:?} has a transform that is not finite")]
    Transform {
        /// The object's name.
        name: String,
    },
    /// More lights than the shader supports.
    #[error(
        "the scene has {count} directional lights, point lights and spotlights, but at most {max} are supported"
    )]
    TooManyLights {
        /// Lights in the scene.
        count: usize,
        /// The limit.
        max: usize,
    },
    /// More joints than fit in a texture.
    #[error("the scene has {count} joints; at most {max} are supported")]
    TooManyJoints {
        /// Joints in the scene.
        count: usize,
        /// Most supported.
        max: usize,
    },
    /// A mesh has more clip planes than supported.
    #[error("object {name:?} has {count} clip planes, but at most {max} are supported")]
    TooManyClipPlanes {
        /// The object's name.
        name: String,
        /// Planes it has.
        count: usize,
        /// The limit.
        max: usize,
    },
    /// More shadow-casting directional lights than supported.
    #[error(
        "{count} directional lights cast shadows, but only one can: turn off `cast_shadow` on the others"
    )]
    TooManyShadows {
        /// Lights that cast shadows.
        count: usize,
    },
    /// More shadow-casting point lights and spotlights than supported.
    #[error(
        "{count} point lights and spotlights cast shadows, but at most {max} can: turn off `cast_shadow` on the others"
    )]
    TooManyLampShadows {
        /// Point lights that cast shadows.
        count: usize,
        /// The limit.
        max: usize,
    },
    /// A texture is larger than the adapter supports.
    #[error("object {name:?} has a {width}x{height} texture, but each side can be at most {max}")]
    TextureSize {
        /// The object's name.
        name: String,
        /// Width of the texture.
        width: u32,
        /// Height of the texture.
        height: u32,
        /// Largest side the adapter supports.
        max: u32,
    },
    /// Pixels can only be read from an offscreen renderer.
    #[error("this renderer draws to a window, so its pixels cannot be read: use `capture`")]
    NotOffscreen,
    /// The window system took the window's contents away.
    #[error("the window can no longer be drawn to: pass it to `attach_window` again")]
    WindowLost,
    /// Text in an overlay is too large.
    #[cfg(feature = "overlay")]
    #[error("cannot draw text of {size} pixels: letters can be at most {max}")]
    TextSize {
        /// Size of the text.
        size: f32,
        /// Largest width and height of a letter.
        max: u32,
    },
    /// An image in an overlay is larger than the adapter supports.
    #[cfg(feature = "overlay")]
    #[error("the overlay has a {width}x{height} image, but each side can be at most {max}")]
    OverlayImageSize {
        /// Width of the image.
        width: u32,
        /// Height of the image.
        height: u32,
        /// Largest side the adapter supports.
        max: u32,
    },
    /// An overlay shows more at once than there is room for.
    #[cfg(feature = "overlay")]
    #[error("the overlay has too many different images or sizes of text for one frame")]
    OverlayFull,
    /// The graphics driver reported a problem.
    #[error("graphics error: {0}")]
    Gpu(String),
}
