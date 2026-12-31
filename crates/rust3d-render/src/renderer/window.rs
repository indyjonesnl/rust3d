//! Windows that come, change and go.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use super::{Output, Renderer, check_size, is_srgb};
use crate::RenderError;

/// Makes any Android window something to draw to. The windows that `android-activity` and
/// `ndk` give lack a display handle, which drawing needs, although there is only one on
/// Android. `ndk` implements what this needs only with its feature `rwh_06`.
///
/// ```text
/// // On `MainEvent::InitWindow`:
/// let window = app.native_window().unwrap();
/// let (width, height) = (window.width() as u32, window.height() as u32);
/// renderer.attach_window(AndroidWindow(window), width, height)?;
/// ```
#[derive(Clone, Debug)]
pub struct AndroidWindow<W>(pub W);

impl<W: HasWindowHandle> HasWindowHandle for AndroidWindow<W> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl<W> HasDisplayHandle for AndroidWindow<W> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}

/// A canvas in a web page to draw to.
#[cfg(target_family = "wasm")]
#[derive(Clone, Debug)]
pub struct Canvas(pub web_sys::HtmlCanvasElement);

#[cfg(target_family = "wasm")]
impl From<Canvas> for wgpu::SurfaceTarget<'static> {
    fn from(canvas: Canvas) -> Self {
        Self::Canvas(canvas.0)
    }
}

impl Renderer {
    /// Draws to another window from now on, or to the same one after it was gone. Whatever
    /// was uploaded or prepared stays.
    ///
    /// Use this together with [`detach_window`](Self::detach_window) where windows come and
    /// go while a program runs, as on Android.
    ///
    /// # Errors
    ///
    /// Fails if the size is unusable, or if the graphics driver cannot draw to the window in
    /// the format it used before. Then there is no window, and a new renderer may work.
    pub fn attach_window<W>(
        &mut self,
        window: W,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError>
    where
        W: Into<wgpu::SurfaceTarget<'static>>,
    {
        check_size(width, height, self.max_size)?;
        // A window can have only one surface at a time.
        self.detach_window();
        let surface = self.instance.create_surface(window)?;
        if !self.gpu.is_surface_supported(&surface) {
            return Err(RenderError::NoSurfaceFormat);
        }
        let format = self.output.view_format();
        let mode = self.wanted_present_mode;
        let config = configuration(&surface, &self.gpu, (width, height), mode, |f| f == format)?;
        self.output = Output::Window { surface: None, config };
        self.resize(width, height)?;
        if let Output::Window { surface: slot, config } = &mut self.output {
            surface.configure(&self.device, config);
            *slot = Some(surface);
        }
        self.check()
    }

    /// Lets go of the window, as Android demands when a program goes to the background.
    /// Until there is another one, frames are skipped. Does nothing to renderers that draw
    /// into memory.
    pub fn detach_window(&mut self) {
        if let Output::Window { surface, .. } = &mut self.output {
            *surface = None;
        }
    }

    /// Whether there is a window to draw to.
    pub fn has_window(&self) -> bool {
        matches!(self.output, Output::Window { surface: Some(_), .. })
    }

    /// Sets when frames are shown: `AutoVsync`, the default, waits for the screen, and
    /// `AutoNoVsync` does not. If the window lacks a mode, the nearest of these two is used.
    ///
    /// # Errors
    ///
    /// Fails if the driver reports an error.
    pub fn set_present_mode(&mut self, mode: wgpu::PresentMode) -> Result<(), RenderError> {
        self.wanted_present_mode = mode;
        if let Output::Window { surface: Some(surface), config } = &mut self.output {
            let modes = surface.get_capabilities(&self.gpu).present_modes;
            let mode = usable_mode(mode, &modes);
            if config.present_mode != mode {
                config.present_mode = mode;
                surface.configure(&self.device, config);
            }
        }
        self.check()
    }

    /// When frames are shown, or `None` when drawing into memory.
    pub fn present_mode(&self) -> Option<wgpu::PresentMode> {
        match &self.output {
            Output::Window { config, .. } => Some(config.present_mode),
            Output::Offscreen(_) => None,
        }
    }

    /// What to draw the next frame to. `None` if there is nothing now, so that the frame is
    /// skipped.
    pub(super) fn acquire(
        &mut self,
    ) -> Result<Option<(Option<wgpu::SurfaceTexture>, wgpu::TextureView)>, RenderError> {
        let (surface, config) = match &self.output {
            Output::Offscreen(texture) => {
                return Ok(Some((None, texture.create_view(&Default::default()))));
            }
            Output::Window { surface: None, .. } => return Ok(None),
            Output::Window { surface: Some(surface), config } => (surface, config),
        };
        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(self.output.view_format()),
                    ..Default::default()
                });
                Ok(Some((Some(texture), view)))
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                surface.configure(&self.device, config);
                Ok(None)
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.detach_window();
                Err(RenderError::WindowLost)
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => Ok(None),
        }
    }
}

/// How to draw to a window, in a format whose sRGB version is accepted.
pub(super) fn configuration(
    surface: &wgpu::Surface<'static>,
    gpu: &wgpu::Adapter,
    (width, height): (u32, u32),
    mode: wgpu::PresentMode,
    accepted: impl Fn(wgpu::TextureFormat) -> bool,
) -> Result<wgpu::SurfaceConfiguration, RenderError> {
    let capabilities = surface.get_capabilities(gpu);
    let usable = |f: &wgpu::TextureFormat| {
        let srgb = f.add_srgb_suffix();
        is_srgb(srgb) && accepted(srgb)
    };
    let formats = || capabilities.formats.iter().copied().filter(usable);
    let format = formats().find(|&f| is_srgb(f)).or_else(|| formats().next());
    let format = format.ok_or(RenderError::NoSurfaceFormat)?;
    let default = surface.get_default_config(gpu, width, height);
    Ok(wgpu::SurfaceConfiguration {
        format,
        present_mode: usable_mode(mode, &capabilities.present_modes),
        view_formats: vec![format.add_srgb_suffix()],
        ..default.ok_or(RenderError::NoSurfaceFormat)?
    })
}

fn usable_mode(wanted: wgpu::PresentMode, modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    use wgpu::PresentMode::{AutoNoVsync, AutoVsync, Fifo, FifoRelaxed, Immediate, Mailbox};
    match wanted {
        AutoVsync | AutoNoVsync => wanted,
        _ if modes.contains(&wanted) => wanted,
        Fifo | FifoRelaxed => AutoVsync,
        Immediate | Mailbox => AutoNoVsync,
    }
}

#[cfg(test)]
mod tests {
    use raw_window_handle::RawDisplayHandle;
    use wgpu::PresentMode::{AutoNoVsync, AutoVsync, Fifo, FifoRelaxed, Immediate, Mailbox};

    use super::*;

    #[test]
    fn missing_present_modes_have_a_substitute() {
        assert_eq!(usable_mode(Mailbox, &[Fifo, Mailbox]), Mailbox);
        assert_eq!(usable_mode(Mailbox, &[Fifo]), AutoNoVsync);
        assert_eq!(usable_mode(Immediate, &[Fifo]), AutoNoVsync);
        assert_eq!(usable_mode(FifoRelaxed, &[Fifo]), AutoVsync);
        assert_eq!(usable_mode(AutoVsync, &[]), AutoVsync);
    }

    #[test]
    fn android_windows_get_a_display() {
        let display = AndroidWindow(()).display_handle().unwrap().as_raw();
        assert!(matches!(display, RawDisplayHandle::Android(_)));
    }

    #[test]
    fn renderers_into_memory_have_no_window() {
        let mut renderer = Renderer::new(8, 8).unwrap();
        assert!(!renderer.has_window() && renderer.present_mode().is_none());
        renderer.detach_window();
        renderer.set_present_mode(Mailbox).unwrap();
        renderer.read_image().unwrap();
    }
}
