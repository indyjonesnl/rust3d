# Browsers

**Experimental.** Programs that use `rust3d::window::run` also run in browsers that have WebGPU, without
changes to the source. There is no fallback to WebGL.

```console
rustup target add wasm32-unknown-unknown
scripts/web.sh scenes
python3 -m http.server --directory out/web/scenes
```

Then open <http://localhost:8000>: all example scenes, to turn with the mouse. `scripts/web.sh rotating_cube` does
the same for that example. The first run builds `wasm-bindgen`, in the version that `Cargo.lock` asks for, inside `target/`.

## What is different

| | |
| --- | --- |
| Where it draws | The page's `<canvas id="rust3d">`, sized by its style; without one, a canvas is added |
| `window::run` | Returns at once. The scene lives on, so the update function must own what it uses (`move`) |
| Starting a renderer | `RendererBuilder::build_for_window_async` only, because browsers do not let programs wait |
| Errors after starting | In the console and the canvas's `data-error` attribute. An error returned from `main` is not shown anywhere |
| Files | Programs cannot read files. `Image::decode` and `Gltf::parse` take bytes, and a `Loader` gives scene files theirs. `examples/scenes.rs` builds them into the program |
| Pictures | `render_image`, `read_image` and `snapshot` do not exist there yet |

## Tested

Chrome 158 on Linux with an NVIDIA GPU, without a visible window: `rotating_cube` and the castle, models and textures
scenes, with a simulated mouse and a resized page. The pictures were read from the texture that the program draws to,
because Chrome could not show WebGPU in its own screenshots on that machine, not even for a page without rust3d.
**Not tested**: seeing it on a real screen, other browsers, other systems, phones.

SwiftShader, which Chrome uses for WebGPU without a GPU if told to, shows colours too dark. It does not convert to
sRGB when it resolves multisampling into an sRGB view of a canvas; a page without rust3d has the same problem.
