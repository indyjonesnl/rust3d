# Overlays: menus, labels and icons

An `Overlay` is a list of flat things to draw over a scene, or alone: rectangles with round corners, borders and
shadows, circles, images and text. It is plain data, so programs can test their menus without a GPU.

They are an option, because they bring in a library for fonts: `rust3d = { ..., features = ["overlay"] }`.

rust3d only draws them. Buttons that respond, layout and focus are up to the program or a toolkit of its choice.

```rust,ignore
use rust3d::{overlay::*, prelude::*};

let font = Font::new(std::fs::read("font.ttf")?)?;
let title = Text::new(&font, 48.0, "A village by the river").wrap(400.0).align(Align::Center).layout();

let mut overlay = Overlay::new();
let panel = Rect::new(40.0, 40.0, 440.0, title.height() + 40.0);
overlay.shape(panel, Shape::new(0xfffaf0).radius(16.0).border(2.0, 0x7a5c3a)
    .shadow(Shadow::new((0x000000, 0.4), 24.0).offset(0.0, 8.0)));
overlay.text(&title, panel.x + 20.0, panel.y + 20.0, 0x2b1d12);

renderer.render_with_overlay(&scene, &camera, &overlay)?; // over a scene
renderer.render_overlay(0x203040, &overlay)?;             // or alone, at no cost for a scene
```

`cargo run -p rust3d-examples --features overlay --example overlay -- FONT.ttf` draws a game's screen, a menu, a page of text and a list of people into `out/`.

## What to know

- **Units** are pixels of the picture, from its top left. On screens with a scale factor, multiply by it yourself.
- **Order**: later items are in front.
- **Colours** are written like everywhere in rust3d: `0x44aa88`, or `(0x44aa88, 0.5)` with an opacity.
- **Clips** (`push_clip`, `pop_clip`) nest: only what is inside all of them shows. They have straight edges.
- **Groups** (`push_opacity`, `pop_opacity`) nest too, and fade each item by itself. Where items of a half-faded group
  overlap, the ones behind shine through.
- **Light** mixes as in the rest of rust3d, linearly. Half-transparent things look a little lighter than in a browser or
  a paint program. Text is corrected for that, so it has the weight it has elsewhere.
- **Tone mapping, bloom and film grain** of the scene leave the overlay alone.
- Overlays are not in JSON scenes: they belong to a program's interface.

## Text

`Text::layout` gives a `TextBlock`: its width and height, its lines, and whether words were left out. Text wraps with
`wrap`, and `max_lines` ends the last line with an ellipsis. `Font::metrics` tells the ascent, descent and line height for a size.

To check that text is large enough to read, or stays inside its panel, look at what an overlay has:

```rust,ignore
for run in overlay.text_runs() {
    // From the font's highest ascender to its lowest descender, in pixels.
    assert!(run.bounds().height >= 24.0, "too small: {}", run.text());
    // `run.ink()` is the box around what is really drawn, `run.clip()` what is visible of it.
}
```

Kerning and ligatures come from the font. Fonts are TrueType or OpenType, also variable ones
(`font.variation("wght", 700.0)`) and collections. **Not supported**: right-to-left scripts, coloured emoji, and
looking for missing letters in another font (`Font::has` tells whether a letter is there).

## Images

Any `Texture` works, also one made from pixels: `Texture::new(width, height, pixels)`. **Keep it** and pass clones, which
are cheap. A new texture each frame is uploaded each frame.

Images up to 512 pixels share large textures, so hundreds of icons are one draw call. Larger ones work too, at
one draw call for each time the image changes. The first frame with 300 new icons of 256 pixels takes about 0.2 s on an M1 Pro, so
show some of them on a loading screen first.

## Scenes in pictures

A `LivePicture` shows a scene of its own in the middle of an overlay: characters in a menu, or an object that turns. It
goes wherever an image does, so clips, opacity, tint, round corners and order work the same.

```rust,ignore
let hero = LivePicture::new(200, 300); // keep this

// In every frame that it should move, before the frame itself:
renderer.render_live(&hero, &hero_scene, &hero_camera)?;

overlay.picture(Rect::new(40.0, 40.0, 200.0, 300.0), &hero);
renderer.render_overlay(0x203040, &overlay)?; // or with a scene
```

- The picture is **transparent** where there are no objects. The background of its scene is not used.
- Lights, shadows, environments, fog, exposure and tone mapping work. Bloom, vignette, grain and occlusion are left out. Shadows cost the
  most, so leave `cast_shadow` off for small pictures.
- It shows what was drawn last, so **skip** `render_live` for pictures that stand still or are scrolled out of sight. One that was never drawn
  shows nothing.
- It is sharpest at its own size and on whole pixels. `hero.resize(width, height)` changes that size from the next `render_live` on. Shown at less than half
  its size, it can flicker.
- Give the camera the aspect ratio of the picture.
- Each is one draw call in the overlay, besides those of its scene. Pictures of equal sizes share memory while they are drawn, so use few different sizes:
  with 4 samples, one of 600 x 600 takes 1.4 MB, plus 11.5 MB for each different size.
- **Keep its scene** too, or at least its geometries and textures. New ones are uploaded each time.
- Memory is freed after the last handle is gone, also the one in the overlay. It all survives `detach_window` and `attach_window`.

## Your own window

`rust3d::window::run` needs winit. Programs with their own loop give any window to a renderer:

```rust,ignore
let mut renderer = Renderer::builder(width, height)
    .present_mode(PresentMode::Mailbox)    // from rust3d::render::wgpu; the default waits for the screen
    .build_for_window(window)?;            // anything with raw-window-handle, such as an Arc<winit::window::Window>

renderer.resize(width, height)?;           // when it changes
renderer.detach_window();                  // when it goes; frames are now skipped
renderer.attach_window(window, w, h)?;     // when there is one again; textures and pipelines are still there
```

If a window is lost unexpectedly, drawing returns `RenderError::WindowLost`. Attach it again.

### Android

Wrap the window in `AndroidWindow`, which adds what `ndk`'s own type lacks. In `Cargo.toml`, `ndk` needs its feature
`rwh_06`:

```toml
android-activity = { version = "0.6.2", features = ["game-activity"] }
ndk = { version = "0.9", features = ["rwh_06"] }
```

```rust,ignore
MainEvent::InitWindow { .. } => {
    let window = app.native_window().unwrap();
    let (width, height) = (window.width() as u32, window.height() as u32);
    match &mut renderer {
        Some(renderer) => renderer.attach_window(AndroidWindow(window), width, height)?,
        None => renderer = Some(Renderer::builder(width, height).build_for_window(AndroidWindow(window))?),
    }
}
MainEvent::TerminateWindow { .. } => if let Some(renderer) = &mut renderer { renderer.detach_window() },
```

Build with `cargo ndk`. Leave out rust3d's `window` feature, which is for winit.

### Browsers

`Renderer::builder(w, h).build_for_window_async(rust3d::render::Canvas(canvas)).await` draws to a canvas of the page.

## Pictures of a frame

- `renderer.read_image()` reads what a renderer without a window drew.
- `renderer.capture(|r| r.render_with_overlay(&scene, &camera, &overlay))` draws one more frame into memory and reads it. That works with
  a window too, or while there is none.
- `read_image_async` and `capture_async` do the same in browsers, which do not let programs wait. The frame is drawn
  at once; only its pixels come later.
