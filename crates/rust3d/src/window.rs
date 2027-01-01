//! Showing a scene in a window.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use rust3d_core::{Camera, OrbitControls, Scene, math::Vec2};
use rust3d_render::{Quality, RenderError, Renderer};
use web_time::Instant;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent},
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

/// What the mouse, or fingers on a touch screen, did since the previous frame.
///
/// Distances are fractions of the window's height, with X to the right and Y
/// down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// Movement with the left button held, or of a single finger.
    pub left_drag: Vec2,
    /// Movement with the right or middle button held, or of two fingers together.
    pub right_drag: Vec2,
    /// Notches the wheel was turned, away from the user if positive. Fingers that
    /// move apart count as the notches with which [`orbit`](Self::orbit) enlarges
    /// the scene as much as they do.
    pub scroll: f32,
    /// Where the mouse is, if it is over the window: `(0, 0)` is the top left and
    /// `(1, 1)` the bottom right, as [`Camera::ray`] expects.
    pub pointer: Option<Vec2>,
    /// Where the left button was clicked or a finger tapped, in the same way.
    /// Dragging is not a click.
    pub click: Option<Vec2>,
}

impl Input {
    /// Lets the user look around: the left button or one finger turns, the right or
    /// middle button or two fingers move, and the wheel or pinching zooms.
    pub fn orbit(&self, controls: &mut OrbitControls, camera: &mut dyn Camera) {
        if self.left_drag != Vec2::ZERO {
            controls.rotate(camera, self.left_drag.x, self.left_drag.y);
        }
        if self.right_drag != Vec2::ZERO {
            controls.pan(camera, self.right_drag.x, self.right_drag.y);
        }
        if self.scroll != 0.0 {
            controls.zoom(camera, ZOOM_PER_NOTCH.powf(self.scroll));
        }
    }
}

/// How much closer a notch of the wheel gets.
const ZOOM_PER_NOTCH: f32 = 0.9;

/// How far a click or tap may move, as a fraction of the window's height.
const CLICK_DISTANCE: f32 = 0.015;

/// Collects mouse and touch events between frames.
#[derive(Debug, Default)]
struct Pointers {
    position: Option<Vec2>,
    /// Where the left button or the only finger went down, until it moves too far.
    pressed: Option<Vec2>,
    left: bool,
    right: bool,
    middle: bool,
    /// Where each finger is.
    fingers: Vec<(u64, Vec2)>,
    input: Input,
}

impl Pointers {
    /// What happened since the previous call.
    fn take(&mut self, size: PhysicalSize<u32>) -> Input {
        let pointer = self.position.map(|position| fraction(position, size));
        Input { pointer, ..std::mem::take(&mut self.input) }
    }

    fn event(&mut self, event: &WindowEvent, size: PhysicalSize<u32>) {
        let height = size.height.max(1) as f32;
        match *event {
            WindowEvent::CursorMoved { position, .. } => {
                let position = Vec2::new(position.x as f32, position.y as f32);
                let moved = (position - self.position.unwrap_or(position)) / height;
                self.position = Some(position);
                self.moved(position, height);
                if self.left {
                    self.input.left_drag += moved;
                }
                if self.right || self.middle {
                    self.input.right_drag += moved;
                }
            }
            WindowEvent::CursorLeft { .. } => self.position = None,
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        self.left = pressed;
                        if pressed {
                            self.pressed = self.position;
                        } else {
                            self.released(size);
                        }
                    }
                    MouseButton::Right => self.right = pressed,
                    MouseButton::Middle => self.middle = pressed,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.input.scroll += match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    // Touchpads report pixels; this many feel like a notch.
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 40.0,
                };
            }
            WindowEvent::Touch(Touch { phase, location, id, .. }) => {
                let position = Vec2::new(location.x as f32, location.y as f32);
                self.touch(phase, id, position, size);
            }
            // A button released elsewhere is not reported.
            WindowEvent::Focused(false) => *self = Self::default(),
            _ => {}
        }
    }

    fn moved(&mut self, position: Vec2, height: f32) {
        self.pressed = self.pressed.filter(|p| p.distance(position) <= CLICK_DISTANCE * height);
    }

    fn released(&mut self, size: PhysicalSize<u32>) {
        if let Some(position) = self.pressed.take() {
            self.input.click = Some(fraction(position, size));
        }
    }

    fn touch(&mut self, phase: TouchPhase, id: u64, position: Vec2, size: PhysicalSize<u32>) {
        let height = size.height.max(1) as f32;
        let known = self.fingers.iter().position(|(finger, _)| *finger == id);
        match (phase, known) {
            (TouchPhase::Started, None) => {
                self.fingers.push((id, position));
                self.pressed = (self.fingers.len() == 1).then_some(position);
            }
            (TouchPhase::Started | TouchPhase::Moved, Some(index)) => {
                let before = self.fingers[index].1;
                self.fingers[index].1 = position;
                let moved = (position - before) / height;
                self.moved(position, height);
                match *self.fingers {
                    [_] => self.input.left_drag += moved,
                    [(_, a), (_, b)] => {
                        // The point halfway between them moves half as far.
                        self.input.right_drag += moved / 2.0;
                        let other = if index == 0 { b } else { a };
                        let grown = position.distance(other) / before.distance(other);
                        if grown.is_finite() && grown > 0.0 {
                            self.input.scroll -= grown.log(ZOOM_PER_NOTCH);
                        }
                    }
                    _ => {}
                }
            }
            (TouchPhase::Ended | TouchPhase::Cancelled, Some(index)) => {
                self.fingers.remove(index);
                if phase == TouchPhase::Ended {
                    self.released(size);
                }
            }
            (_, None) => {}
        }
    }
}

fn fraction(position: Vec2, size: PhysicalSize<u32>) -> Vec2 {
    position / Vec2::new(size.width.max(1) as f32, size.height.max(1) as f32)
}

/// Timing and input for one frame, passed to the update function.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Seconds since the first frame.
    pub time: f32,
    /// Seconds since the previous frame.
    pub delta: f32,
    /// What the mouse or fingers did.
    pub input: Input,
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
/// To let the user look around:
///
/// ```no_run
/// # use rust3d::prelude::*;
/// # let (scene, camera) = (Scene::new(), PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0));
/// let mut controls = OrbitControls::new(Vec3::ZERO);
/// rust3d::window::run("Drag me", scene, camera, |_scene, camera, frame| {
///     frame.input.orbit(&mut controls, camera);
/// })?;
/// # Ok::<(), rust3d::Error>(())
/// ```
///
/// To find out what was clicked or tapped:
///
/// ```no_run
/// # use rust3d::prelude::*;
/// # let (scene, camera) = (Scene::new(), PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0));
/// rust3d::window::run("Click me", scene, camera, |scene, camera, frame| {
///     if let Some(at) = frame.input.click {
///         if let Some(hit) = scene.raycast(&camera.ray(at.x, at.y)).first() {
///             println!("{:?} at {}", scene.path(hit.object), hit.point);
///         }
///     }
/// })?;
/// # Ok::<(), rust3d::Error>(())
/// ```
///
/// # In a browser
///
/// The same program works when compiled to WebAssembly. It uses WebGPU if the browser has it, or else WebGL 2.
/// It draws to the page's `<canvas id="rust3d">`, or adds a canvas if there is
/// none. The canvas's style determines its size.
///
/// There, `run` returns at once while the scene lives on, so `update` must own
/// what it uses: write `move |..|`. Later errors appear in the browser's console and
/// in the canvas's `data-error` attribute.
///
/// # Errors
///
/// Fails if there is no display, or if drawing fails.
#[cfg(not(target_family = "wasm"))]
pub fn run<C: Camera>(
    title: &str,
    scene: Scene,
    camera: C,
    update: impl FnMut(&mut Scene, &mut C, &mut Frame),
) -> Result<(), Error> {
    run_with_quality(title, Quality::default(), scene, camera, update)
}

/// As [`run`], at another quality than usual: faster, or better looking.
///
/// ```no_run
/// use rust3d::prelude::*;
///
/// let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 3.0);
/// rust3d::window::run_with_quality("Fast", Quality::FAST, Scene::new(), camera, |_, _, _| {})?;
/// # Ok::<(), rust3d::Error>(())
/// ```
///
/// # Errors
///
/// As [`run`].
#[cfg(not(target_family = "wasm"))]
pub fn run_with_quality<C: Camera>(
    title: &str,
    quality: Quality,
    scene: Scene,
    camera: C,
    update: impl FnMut(&mut Scene, &mut C, &mut Frame),
) -> Result<(), Error> {
    let mut app = App::new(title, quality, scene, camera, update);
    event_loop()?.run_app(&mut app).map_err(WindowError::from)?;
    app.result
}

/// Shows the scene in the page and calls `update` before every frame. The camera's
/// aspect ratio follows the canvas.
///
/// Draws to the page's `<canvas id="rust3d">`, or adds a canvas if there is none.
/// Returns at once. Later errors appear in the browser's console and in the
/// canvas's `data-error` attribute, as do panics.
///
/// # Errors
///
/// Fails if the program already called this.
#[cfg(target_family = "wasm")]
pub fn run<C: Camera + 'static>(
    title: &str,
    scene: Scene,
    camera: C,
    update: impl FnMut(&mut Scene, &mut C, &mut Frame) + 'static,
) -> Result<(), Error> {
    run_with_quality(title, Quality::default(), scene, camera, update)
}

/// As [`run`], at another quality than usual: faster, or better looking.
///
/// # Errors
///
/// As [`run`].
#[cfg(target_family = "wasm")]
pub fn run_with_quality<C: Camera + 'static>(
    title: &str,
    quality: Quality,
    scene: Scene,
    camera: C,
    update: impl FnMut(&mut Scene, &mut C, &mut Frame) + 'static,
) -> Result<(), Error> {
    use winit::platform::web::EventLoopExtWebSys;

    web::show_panics();
    event_loop()?.spawn_app(App::new(title, quality, scene, camera, update));
    Ok(())
}

fn event_loop() -> Result<EventLoop<()>, WindowError> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    Ok(event_loop)
}

struct View {
    // Dropped before the window it draws to.
    renderer: Renderer,
    window: Arc<Window>,
}

struct App<C, U> {
    title: String,
    quality: Quality,
    scene: Scene,
    camera: C,
    update: U,
    view: Option<View>,
    /// Where a renderer that takes time to start will appear.
    starting: Rc<RefCell<Option<Result<View, Error>>>>,
    pointers: Pointers,
    /// Times of the first and the latest frame.
    clock: Option<(Instant, Instant)>,
    result: Result<(), Error>,
}

impl<C: Camera, U: FnMut(&mut Scene, &mut C, &mut Frame)> App<C, U> {
    fn new(title: &str, quality: Quality, scene: Scene, camera: C, update: U) -> Self {
        Self {
            title: title.to_owned(),
            quality,
            scene,
            camera,
            update,
            view: None,
            starting: Rc::default(),
            pointers: Pointers::default(),
            clock: None,
            result: Ok(()),
        }
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(LogicalSize::new(1280, 720));
        #[cfg(target_family = "wasm")]
        let attributes = web::in_page(attributes);
        let window = Arc::new(event_loop.create_window(attributes).map_err(WindowError::from)?);
        let size = window.inner_size();
        let renderer = Renderer::builder(size.width.max(1), size.height.max(1));
        let renderer = renderer.quality(self.quality);

        #[cfg(not(target_family = "wasm"))]
        {
            let renderer = renderer.build_for_window(Arc::clone(&window))?;
            self.view = Some(View { renderer, window });
        }
        #[cfg(target_family = "wasm")]
        {
            let starting = Rc::clone(&self.starting);
            wasm_bindgen_futures::spawn_local(async move {
                let renderer = renderer.build_for_window_async(Arc::clone(&window)).await;
                let redraw = Arc::clone(&window);
                let view = renderer.map(|renderer| View { renderer, window });
                *starting.borrow_mut() = Some(view.map_err(Error::from));
                redraw.request_redraw();
            });
        }
        Ok(())
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        if let Some(view) = self.starting.take() {
            self.view = Some(view?);
        }
        let Some(View { renderer, window }) = &mut self.view else { return Ok(()) };
        // Minimised windows have no size on some systems.
        let PhysicalSize { width, height } = window.inner_size();
        if width == 0 || height == 0 {
            return Ok(());
        }
        renderer.resize(width, height)?;
        let aspect = width as f32 / height as f32;
        self.camera.set_aspect(aspect);

        let now = Instant::now();
        let (first, previous) = self.clock.unwrap_or((now, now));
        self.clock = Some((first, now));
        let mut frame = Frame {
            time: (now - first).as_secs_f32(),
            delta: (now - previous).as_secs_f32(),
            input: self.pointers.take(window.inner_size()),
            exit: false,
        };
        (self.update)(&mut self.scene, &mut self.camera, &mut frame);
        // Again, in case the camera was replaced.
        self.camera.set_aspect(aspect);
        window.pre_present_notify();
        match renderer.render(&self.scene, &self.camera) {
            // Skips one frame.
            Err(RenderError::WindowLost) => {
                renderer.attach_window(Arc::clone(window), width, height)?;
            }
            result => result?,
        }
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
            #[cfg(target_family = "wasm")]
            web::show(&result);
            self.result = result;
            event_loop.exit();
        }
    }
}

impl<C: Camera, U: FnMut(&mut Scene, &mut C, &mut Frame)> ApplicationHandler for App<C, U> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_none() {
            let result = self.open(event_loop);
            self.finish_on_error(event_loop, result);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(view) = &self.view {
            self.pointers.event(&event, view.window.inner_size());
        }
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

/// What only browsers need.
#[cfg(target_family = "wasm")]
mod web {
    use wasm_bindgen::JsCast;
    use web_sys::{Element, HtmlCanvasElement};
    use winit::{platform::web::WindowAttributesExtWebSys, window::WindowAttributes};

    use crate::Error;

    const CANVAS: &str = "rust3d";

    fn canvas() -> Option<Element> {
        web_sys::window()?.document()?.get_element_by_id(CANVAS)
    }

    /// Uses the page's canvas, or adds one. A canvas in the page has a size from its
    /// style, which must not be overruled.
    pub fn in_page(mut attributes: WindowAttributes) -> WindowAttributes {
        let canvas = canvas().and_then(|c| c.dyn_into::<HtmlCanvasElement>().ok());
        if canvas.is_some() {
            attributes.inner_size = None;
        }
        attributes.with_canvas(canvas).with_append(true)
    }

    pub fn show(result: &Result<(), Error>) {
        if let Err(error) = result {
            report(&format!("rust3d: {error}"));
        }
    }

    /// Without this, a panic says no more than "unreachable".
    pub fn show_panics() {
        std::panic::set_hook(Box::new(|info| report(&info.to_string())));
    }

    fn report(text: &str) {
        web_sys::console::error_1(&text.into());
        // Failing to report a failure is not worth another.
        let _ = canvas().map(|c| c.set_attribute("data-error", text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::{dpi::PhysicalPosition, event::DeviceId};

    const SIZE: PhysicalSize<u32> = PhysicalSize::new(400, 200);

    fn moved(x: f64, y: f64) -> WindowEvent {
        let position = PhysicalPosition::new(x, y);
        WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position }
    }

    fn button(button: MouseButton, state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button }
    }

    #[test]
    fn only_movement_with_a_button_held_is_a_drag() {
        let mut mouse = Pointers::default();
        for event in [
            moved(100.0, 100.0),
            moved(150.0, 100.0),
            button(MouseButton::Left, ElementState::Pressed),
            moved(170.0, 90.0),
            moved(190.0, 80.0),
            button(MouseButton::Left, ElementState::Released),
            moved(0.0, 0.0),
            button(MouseButton::Middle, ElementState::Pressed),
            moved(0.0, 50.0),
        ] {
            mouse.event(&event, SIZE);
        }
        assert!(mouse.input.left_drag.abs_diff_eq(Vec2::new(0.2, -0.1), 1e-6));
        assert!(mouse.input.right_drag.abs_diff_eq(Vec2::new(0.0, 0.25), 1e-6));
    }

    #[test]
    fn losing_focus_ends_a_drag() {
        let mut mouse = Pointers::default();
        mouse.event(&button(MouseButton::Left, ElementState::Pressed), SIZE);
        mouse.event(&WindowEvent::Focused(false), SIZE);
        mouse.event(&moved(0.0, 0.0), SIZE);
        mouse.event(&moved(99.0, 0.0), SIZE);
        assert_eq!(mouse.input, Input::default());
    }

    fn touch(phase: TouchPhase, id: u64, x: f64, y: f64) -> WindowEvent {
        let location = PhysicalPosition::new(x, y);
        WindowEvent::Touch(Touch { device_id: DeviceId::dummy(), phase, location, force: None, id })
    }

    #[test]
    fn one_finger_drags_like_the_left_button() {
        let mut pointers = Pointers::default();
        for event in [
            touch(TouchPhase::Started, 7, 100.0, 100.0),
            touch(TouchPhase::Moved, 7, 120.0, 90.0),
            touch(TouchPhase::Ended, 7, 120.0, 90.0),
            touch(TouchPhase::Started, 8, 0.0, 0.0),
        ] {
            pointers.event(&event, SIZE);
        }
        let expected = Input { left_drag: Vec2::new(0.1, -0.05), ..Input::default() };
        assert_eq!(pointers.input, expected);
    }

    #[test]
    fn two_fingers_move_and_zoom() {
        let mut pointers = Pointers::default();
        for event in [
            touch(TouchPhase::Started, 1, 100.0, 100.0),
            touch(TouchPhase::Started, 2, 200.0, 100.0),
            // Both 40 to the right, as far apart as before.
            touch(TouchPhase::Moved, 1, 140.0, 100.0),
            touch(TouchPhase::Moved, 2, 240.0, 100.0),
        ] {
            pointers.event(&event, SIZE);
        }
        assert!(pointers.input.right_drag.abs_diff_eq(Vec2::new(0.2, 0.0), 1e-6));
        assert!(pointers.input.scroll.abs() < 1e-5);
        assert_eq!(pointers.input.left_drag, Vec2::ZERO);

        // Twice as far apart: everything becomes twice as large, so half as far away.
        pointers.event(&touch(TouchPhase::Moved, 2, 340.0, 100.0), SIZE);
        let distance = ZOOM_PER_NOTCH.powf(pointers.input.scroll);
        assert!((distance - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_click_stays_in_place_and_a_drag_does_not() {
        use ElementState::{Pressed, Released};
        let mut mouse = Pointers::default();
        let mut play = |events: &[WindowEvent]| {
            for event in events {
                mouse.event(event, SIZE);
            }
            mouse.take(SIZE)
        };
        let click = [
            moved(100.0, 50.0),
            button(MouseButton::Left, Pressed),
            moved(101.0, 51.0),
            button(MouseButton::Left, Released),
        ];
        let input = play(&click);
        assert_eq!(input.click, Some(Vec2::new(0.25, 0.25)));
        assert_eq!(input.pointer, Some(Vec2::new(0.2525, 0.255)));
        // Even if it returns to where it began.
        let drag = [
            button(MouseButton::Left, Pressed),
            moved(140.0, 51.0),
            moved(101.0, 51.0),
            button(MouseButton::Left, Released),
        ];
        assert_eq!(play(&drag).click, None);
        let right = [button(MouseButton::Right, Pressed), button(MouseButton::Right, Released)];
        assert_eq!(play(&right).click, None);
        let left = WindowEvent::CursorLeft { device_id: DeviceId::dummy() };
        assert_eq!(play(&[left]), Input::default());
    }

    #[test]
    fn a_tap_is_a_click_unless_there_is_a_second_finger() {
        let mut pointers = Pointers::default();
        pointers.event(&touch(TouchPhase::Started, 1, 200.0, 100.0), SIZE);
        pointers.event(&touch(TouchPhase::Ended, 1, 200.0, 100.0), SIZE);
        let tap = Input { click: Some(Vec2::new(0.5, 0.5)), ..Input::default() };
        assert_eq!(pointers.take(SIZE), tap);
        for (phase, id) in [
            (TouchPhase::Started, 1),
            (TouchPhase::Started, 2),
            (TouchPhase::Ended, 1),
            (TouchPhase::Ended, 2),
            (TouchPhase::Started, 3),
            (TouchPhase::Cancelled, 3),
        ] {
            pointers.event(&touch(phase, id, 200.0, 100.0), SIZE);
        }
        assert_eq!(pointers.take(SIZE), Input::default());
    }
}
