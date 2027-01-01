# Browsers

**Experimental.** Programs that use `rust3d::window::run` also run in browsers, without
changes to the source. They draw with WebGPU where the browser can use it, and otherwise with WebGL 2, which nearly
all phones have.

```console
rustup target add wasm32-unknown-unknown
scripts/web.sh scenes
python3 -m http.server --directory out/web/scenes
```

Then open <http://localhost:8000>: all example scenes, to turn with the mouse. `#castle&quality=high` at the end of the address shows one at its best. `scripts/web.sh rotating_cube` does
the same for that example. The first run builds `wasm-bindgen`, in the version that `Cargo.lock` asks for, inside `target/`.

CI publishes the same page at <https://indyjonesnl.github.io/rust3d/> after every push to `main` that passes.

## What is different

| | |
| --- | --- |
| Where it draws | The page's `<canvas id="rust3d">`, sized by its style; without one, a canvas is added |
| `window::run` | Returns at once. The scene lives on, so the update function must own what it uses (`move`) |
| Starting a renderer | `RendererBuilder::build_for_window_async` only, because browsers do not let programs wait |
| Errors after starting, and panics | In the console and the canvas's `data-error` attribute. An error returned from `main` is not shown anywhere |
| Files | Programs cannot read files. `Image::decode` and `Gltf::parse` take bytes, and a `Loader` gives scene files theirs. `examples/scenes.rs` builds them into the program |
| Pictures | `read_image_async` and `capture_async` instead of `read_image` and `capture`. `render_image` and `snapshot` do not exist there |

On touch screens one finger turns, two fingers move and zoom, and a tap is a click.

## When a browser says WebGL is disabled

Then no page can draw in 3D there, and rust3d cannot change that. In Firefox's source there are three causes:

- the `webgl.disabled` setting. Privacy versions such as IronFox switch WebGL off themselves and have a switch for it;
- its graphics process stopped or kept crashing. Restarting Firefox starts it again;
- the graphics driver is on Firefox's blocklist.

`about:support` tells which, under Graphics. The scenes page shows what the browser reports.

## Tested

**In CI, on every push**: `scripts/web-test.mjs` opens the scenes page in Chrome with WebGL on the CPU and compares
all scenes with the approved pictures. At most 0.2% of pixels differ, along edges; 0.4% in `streetlamp`, where relief has edges everywhere. It compares three of them with `rust3d render --quality high` too. It also turns and zooms with
simulated fingers, and checks that the asteroids, the fair and the park move. After `scripts/web.sh scenes` and `cargo build -p rust3d-cli`, it runs anywhere with Chrome and Node.

**By hand**, on one Linux laptop with an Intel and an NVIDIA GPU:

- Firefox 162 (snap, Wayland), WebGPU: the castle, models and textures scenes. WebGL: castle and models.
- Chrome 158, WebGPU, without a visible window: `rotating_cube` and the castle, models and textures scenes. The pictures were read
  from the texture that the program draws to, because Chrome's own screenshots showed no WebGPU there, not even for a page without rust3d.

**On one Mac** with an M1 Pro, in Firefox without a visible window: a scene with an [overlay](overlay.md), with WebGL 2. `capture_async` gave
exactly the pixels that a native program draws, or up to 1/255 off with live pictures in it, and the canvas looks the same. Firefox's own screenshot of the page showed an empty canvas. WebGPU was asked
for too, but this Firefox did not offer it.

**On one Android 17 phone**, by its owner: the scenes page works in Chrome and in Firefox 162. Firefox first reported WebGL
as disabled, until it was closed completely and started again. What had disabled it is unknown.

**Not tested**: iPhones, Safari, Windows, macOS beyond the above, overlays with WebGPU in a browser.

## Which GPU

In browsers, rust3d does not ask for the fast GPU, unlike elsewhere; the browser chooses. On the laptop above, asking for it
made all of Firefox crash within seconds, also from a page without rust3d. Firefox then draws on one GPU and shows the
page with the other, and sharing frames between them appears to fail.

SwiftShader, which Chrome uses for WebGPU without a GPU if told to, shows colours too dark. It does not convert to
sRGB when it resolves multisampling into an sRGB view of a canvas; a page without rust3d has the same problem.
