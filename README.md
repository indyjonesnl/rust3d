# rust3d

An approachable 3D framework for Rust, inspired by three.js. Make a scene, add
objects and lights, point a camera, get a picture, **with or without a GPU, a
window or a display server**.

It is a library, not a game engine: no ECS, no editor, no application lifecycle.

> **Status: early.** The core works and is tested, but the API will change and
> much is missing. See [what works](#what-works).

![A castle with shadows, drawn on a CPU](examples/expected/castle.png)

This picture is [a JSON file](examples/scenes/castle.json), drawn without a GPU.

## Quick start

rust3d is not on crates.io yet. Clone this repository and depend on it by path:

```toml
[dependencies]
rust3d = { path = "../rust3d/crates/rust3d" }
```

```rust,no_run
use rust3d::prelude::*;

fn main() -> rust3d::Result<()> {
    let mut scene = Scene::new();
    scene.add(Mesh::new(
        BoxGeometry::new(1.0, 1.0, 1.0),
        StandardMaterial::new().color(0x44aa88).roughness(0.5),
    ));
    scene.add(AmbientLight::new(0xffffff, 0.5));
    scene.add(DirectionalLight::new(0xffffff, 3.0).at(2.0, 3.0, 4.0).looking_at(0.0, 0.0, 0.0));

    let camera = PerspectiveCamera::new(50.0, 16.0 / 9.0, 0.1, 100.0)
        .at(1.5, 1.2, 2.5)
        .looking_at(0.0, 0.0, 0.0);

    let mut renderer = Renderer::new(1280, 720)?;
    renderer.render_image(&scene, &camera)?.save_png("cube.png")?;
    Ok(())
}
```

To put an image on a surface:
`StandardMaterial::new().color_map(Image::load("wood.png")?)`.

To use a glTF model, enable the `gltf` feature:
`let duck = scene.add_scene(&Gltf::load("duck.glb")?.scene);`. It returns the id of a
group, so `scene[duck].transform` moves the whole model.

To animate, keep the id that `scene.add` returns and change the object through
it: `scene[cube].transform.rotate_y(0.01)`.

### Requirements

- Rust 1.98 or newer.
- A Vulkan, Metal or Direct3D 12 driver. **Without a GPU**, install a software
  Vulkan driver; on Debian and Ubuntu: `apt install libvulkan1 mesa-vulkan-drivers`.

Linux on x86-64 has been tested most; the tests also pass on macOS with an M1 Pro.

## Examples

| Command | Shows |
| --- | --- |
| `cargo run --example rotating_cube` | A cube turning in a window |
| `cargo run --release --example asteroids` | Ten thousand rocks around a planet, and how long a frame takes |
| `cargo run --release --example still_life -- out/still_life.png` | Fruit in window light, as realistic as it gets; takes a few minutes. Add `--quick` for a draft, `--view` to look around |
| `cargo run --example headless -- out` | The same cube, written to PNGs |
| `cargo run --example lighting` | Materials and lights |
| `cargo run --example scenes -- fair` | A moving scene file to look around in, built into the program |
| `cargo run -p rust3d-examples --features overlay --example overlay -- FONT.ttf` | A menu, a game's screen and a page of text, written to PNGs |
| `cargo run --example snapshot -- out` | A staircase made by code, with a picture and a description of it |
| `cargo run --example procedural_geometry` | Terrain from a function, with transparent water |

The same programs run in browsers, also on phones: **[look around in the example
scenes](https://indyjonesnl.github.io/rust3d/)**. To make that page yourself (needs `rustup target add wasm32-unknown-unknown`; see [browsers](docs/browsers.md)):

```console
$ scripts/web.sh scenes
$ python3 -m http.server --directory out/web/scenes
```

## For AI agents and scripts

Programs can write a picture of any scene together with a JSON description of what is in it and
where it is on screen: `rust3d::snapshot(&mut renderer, &scene, &camera, "out/front")`, with the
`json` feature. The [guide for agents](docs/agents.md) tells how to work with this.

Scenes can also be JSON, and the `rust3d` program closes the loop of making a
scene, looking at it and improving it. It prints JSON and needs no display:

```console
$ cargo run -p rust3d-cli -- validate examples/scenes/table.json
$ cargo run -p rust3d-cli -- render examples/scenes/table.json -o table.png
$ cargo run --release -p rust3d-cli -- render examples/scenes/lens.json -o photo.png --quality high --samples 1 --photo 400
$ cargo run -p rust3d-cli -- inspect examples/scenes/table.json
$ cargo run -p rust3d-cli -- diff before.png after.png --threshold 8
```

To look around in a scene, open it in a window. Drag to turn, drag with the right button to move, scroll to
zoom. The window follows the file: save a change and it appears, while your viewpoint stays.

```console
$ cargo run --release -p rust3d-cli -- view examples/scenes/castle.json
```

If the scene moves, `--time 1.5` shows how it is after that many seconds; `view` plays it.

All of these also accept a glTF model instead of a scene, and choose a camera and lights for it:

```console
$ cargo run --release -p rust3d-cli -- view my-model.glb
```

To see all example scenes on one page, run `gallery` and open `out/gallery/index.html`:

```console
$ cargo run -p rust3d-cli -- gallery examples/scenes -o out/gallery --expected examples/expected
```

It also compares each picture with an approved one and fails if something changed, which
makes it a visual regression test for your own scenes too.

`validate` lists every bad value with its path. `inspect` tells where each
object is in the world *and on screen*, and warns about likely mistakes such as
objects out of view or missing lights. The format is described in
[docs/scene-format.md](docs/scene-format.md).

## Rendering without a GPU

Two different things: rendering **without a window** or display server always works. Rendering **without
a GPU** also needs a software Vulkan driver, which containers usually do not have until you install one.

If a software Vulkan driver is all there is, it is used automatically. Set
`RUST3D_ADAPTER=software` to use one even if there is a GPU. Tested with
Mesa's lavapipe and with [VROOOM](https://github.com/google/vrooom), Google's
new driver written in Rust. Details, measurements and advice for other wgpu
programs are in [docs/rendering-backends.md](docs/rendering-backends.md).

## What works

| | |
| --- | --- |
| **Works, tested** | Scene graph; box, sphere, plane, cylinder, cone, torus, disc, ring, capsule, polyhedra, turned and extruded outlines and custom geometry; unlit and metallic-roughness materials; textures from PNG, JPEG or code for colour, roughness, metalness, normals, occlusion and emission; opacity and alpha cutoff; glTF models; animation of position, rotation and scale, from code, JSON or glTF; characters with skeletons; wireframe; ambient, directional, point and spot lights; shadows from one directional light and four point lights or spotlights, sharp or soft; perspective and orthographic cameras; offscreen rendering; PNG; JSON scenes; scene reports; reflections and soft light from a studio, a sky or a function; tone mapping; bloom, vignette and grain; blur of what is out of focus, live and in photos; fog that lamps light up; light maps; relief from height maps; darkening where objects touch; quality presets for speed or detail; image comparison; gallery page; flat shapes, images and text over a scene or alone, with the `overlay` feature; orbit controls; picking objects by click, tap or pixel |
| **Experimental** | Browsers with WebGPU or WebGL 2 (tested in Chrome and Firefox on Linux); windows and `rust3d view` (tested on Linux only); VROOOM, which is weeks old |
| **Planned, not started** | Morph targets, environments from files. See the [roadmap](docs/ROADMAP.md) |

Known limitations: at most 16 directional lights, point lights and spotlights, of which one directional light and four of the
others can cast shadows, and objects do not reflect each other. Metal needs a
`Scene::environment` to not look dark, and bright areas clip unless `Scene::tone_mapping` is set,
both as in three.js. For glTF, see what is
[not supported](docs/scene-format.md#models).

## Documentation

- [Overlays](docs/overlay.md): menus, labels and icons; your own window, also on Android
- [Browsers](docs/browsers.md)
- [Guide for AI agents](docs/agents.md)
- [Architecture](docs/ARCHITECTURE.md) and [decisions](docs/decisions/)
- [Research](docs/RESEARCH.md): how rust3d relates to three.js, Bevy, three-d, threers, three-rs and others
- [Development](docs/development/README.md) and [contributing](CONTRIBUTING.md)
- [Project status](docs/PROJECT_STATUS.md)
- API: `cargo doc --workspace --all-features --no-deps --open`

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.
Contributions are accepted under the same terms.
