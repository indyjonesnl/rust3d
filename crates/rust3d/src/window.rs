//! Showing a scene in a window.

use std::{sync::Arc, time::Instant};

use rust3d_core::{Camera, Scene};
use rust3d_render::Renderer;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::Error;

/// The window system refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WindowError {
    /// There is no usable display, or its event loop failed.
    #[error(transparent)]
    EventLoop(#[from] winit::error::EventLoopError),
    /// The window could not be created.
    #[error(transparent)]
    Create(#[from] winit::error::OsError),
}

/// Timing for one frame, passed to the update function.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Seconds since the first frame.
    pub time: f32,
    /// Seconds since the previous frame.
    pub delta: f32,
    exit: bool,
}

impl Frame {
    /// Closes the window after this frame.
    pub fn exit(&mut self) {
        self.exit = true;
    }
}

/// Opens a window and draws the scene until it is closed, calling `update`
/// before every frame. The camera's aspect ratio follows the window.
///
/// Call this from the main thread, once per program: operating systems do not
/// support more.
///
/// ```no_run
/// use rust3d::prelude::*;
///
/// let mut scene = Scene::new();
/// let cube = scene.add(Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), BasicMaterial::new()));
/// let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 3.0);
/// rust3d::window::run("Cube", scene, camera, move |scene, _camera, frame| {
///     scene[cube].transform.rotate_y(frame.delta);
/// })?;
/// # Ok::<(), rust3d::Error>(())
/// ```
///
/// # Errors
///
/// Fails if there is no display, or if drawing fails.
pub fn run<C: Camera>(
    title: &str,
    scene: Scene,
    camera: C,
    update: impl FnMut(&mut Scene, &mut C, &mut Frame),
) -> Result<(), Error> {
    let event_loop = EventLoop::new().map_err(WindowError::from)?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { title, scene, camera, update, view: None, clock: None, result: Ok(()) };
    event_loop.run_app(&mut app).map_err(WindowError::from)?;
    app.result
}

struct View {
    // Dropped before the window it draws to.
    renderer: Renderer,
    window: Arc<Window>,
}

struct App<'a, C, U> {
    title: &'a str,
    scene: Scene,
    camera: C,
    update: U,
    view: Option<View>,
    /// Times of the first and the latest frame.
    clock: Option<(Instant, Instant)>,
    result: Result<(), Error>,
}

impl<C: Camera, U: FnMut(&mut Scene, &mut C, &mut Frame)> App<'_, C, U> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let attributes = Window::default_attributes()
            .with_title(self.title)
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes).map_err(WindowError::from)?);
        let size = window.inner_size();
        let renderer = Renderer::builder(size.width.max(1), size.height.max(1))
            .build_for_window(Arc::clone(&window))?;
        self.view = Some(View { renderer, window });
        Ok(())
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let Some(View { renderer, window }) = &mut self.view else { return Ok(()) };
        // Minimised windows have no size on some systems.
        let PhysicalSize { width, height } = window.inner_size();
        if width == 0 || height == 0 {
            return Ok(());
        }
        renderer.resize(width, height)?;
        self.camera.set_aspect(width as f32 / height as f32);

        let now = Instant::now();
        let (first, previous) = self.clock.unwrap_or((now, now));
        self.clock = Some((first, now));
        let mut frame = Frame {
            time: (now - first).as_secs_f32(),
            delta: (now - previous).as_secs_f32(),
            exit: false,
        };
        (self.update)(&mut self.scene, &mut self.camera, &mut frame);
        window.pre_present_notify();
        renderer.render(&self.scene, &self.camera)?;
        if frame.exit {
            event_loop.exit();
        } else {
            window.request_redraw();
        }
        Ok(())
    }

    /// Stops the program on the first error; `run` returns it.
    fn finish_on_error(&mut self, event_loop: &ActiveEventLoop, result: Result<(), Error>) {
        if result.is_err() {
            self.result = result;
            event_loop.exit();
        }
    }
}

impl<C: Camera, U: FnMut(&mut Scene, &mut C, &mut Frame)> ApplicationHandler for App<'_, C, U> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_none() {
            let result = self.open(event_loop);
            self.finish_on_error(event_loop, result);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                let result = self.draw(event_loop);
                self.finish_on_error(event_loop, result);
            }
            // Wakes up a window that stopped drawing while it had no size.
            WindowEvent::Resized(_) => {
                if let Some(view) = &self.view {
                    view.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}
