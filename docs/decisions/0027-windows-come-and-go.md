# 27. Windows come and go, and frames can be captured

2026-12-31. Accepted.

## Context

Android takes a program's window away when it goes to the background, and gives another later. A `Renderer` was made for one window and
lived as long. Android's window types also have no display handle, which wgpu asks for. And frames drawn to a window, or in a browser, could not be read.

## Alternatives

- **A new renderer for every window.** Simple, but uploads everything again and compiles all shaders whenever someone switches programs.
- **`create_surface_unsafe`** with raw handles. rust3d forbids `unsafe`, and it would be up to us that the window outlives the surface.
- **Drawing to a texture, and copying it to the window.** Every frame could be read, at the cost of a copy in each, which phones feel.

## Decision

- `attach_window` and `detach_window` replace only the surface. The device, textures and pipelines stay. Without a window, frames are skipped
  without an error, so programs need no special case.
- `AndroidWindow` wraps any type that has a window handle and adds `DisplayHandle::android()`, which is safe. wgpu's own, safe `create_surface`
  takes it, and the surface owns the window. rust3d needs no Android crate for this.
- A lost surface is `RenderError::WindowLost`, because only the program has the window. `window::run` attaches it again.
- `present_mode` takes any of wgpu's modes. If a window lacks it, the automatic mode that is nearest is used.
- `capture` draws one frame to a texture instead of the window. `capture_async` and `read_image_async` give a future that
  borrows nothing. The frame is copied before they return, so drawing can go on.

## Consequences

- A new window must accept the pixel format of the first one, since pipelines depend on it. Otherwise `attach_window` fails, and a new renderer is needed.
- A renderer keeps wgpu's instance and adapter.
- Capturing draws the frame again, and gives what would be shown, not what was.
