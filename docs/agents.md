# Making scenes with an AI agent

The idea is a loop: make a scene, look at it, read what is in it, improve it. Nothing here needs a
window, a display server or a GPU; without a GPU, a [software driver](rendering-backends.md#without-a-gpu)
must be installed.

There are two ways to make a scene. Both give the same picture and the same report.

| | JSON | Rust |
| --- | --- | --- |
| Good for | Scenes that are a list of things | Repetition, calculated shapes, simulations, everything else |
| Check first | `rust3d validate scene.json` | `cargo check` |
| Look | `rust3d render scene.json -o out.png` | `rust3d::snapshot(..)` writes `PATH.png` |
| Read | `rust3d inspect scene.json` | and `PATH.json` |
| Ask what is at a pixel | `rust3d pick scene.json 640 360` | `scene.raycast(&camera.ray(0.5, 0.5))` |
| See motion | `--time 1.5` with `render`, `inspect` or `pick` | `scene.animate(1.5)` before `snapshot` |
| Compare | `rust3d diff before.png after.png` | the same |

The JSON format is in [scene-format.md](scene-format.md), and so is the
[meaning of the report](scene-format.md#reports).

## From Rust

Enable the `json` feature, and call `snapshot` wherever the program has something to show:

```rust,no_run
use rust3d::prelude::*;

fn main() -> rust3d::Result<()> {
    let mut scene = Scene::new();
    scene.add(AmbientLight::new(0xffffff, 1.0));
    scene.add(DirectionalLight::new(0xffffff, 3.0).at(2.0, 3.0, 4.0).looking_at(0.0, 0.0, 0.0));
    let ball = Mesh::new(SphereGeometry::new(0.5), StandardMaterial::new().color(0xd1495b));
    let ball = scene.add(ball.named("ball"));

    let camera = PerspectiveCamera::new(50.0, 16.0 / 9.0, 0.1, 100.0)
        .at(0.0, 1.0, 4.0)
        .looking_at(0.0, 0.0, 0.0);
    let mut renderer = Renderer::new(1280, 720)?;

    // A simulation can show several moments. Reuse the renderer: starting it is slow.
    for step in 0..3u8 {
        scene[ball].transform.position.x = f32::from(step) - 1.0;
        let report = rust3d::snapshot(&mut renderer, &scene, &camera, format!("out/step-{step}"))?;
        for warning in &report.warnings {
            eprintln!("step {step}: {}: {}", warning.code, warning.message);
        }
    }
    Ok(())
}
```

`cargo run --example snapshot -- out/stairs` is a larger example.

## Advice

- **Name objects.** Reports use names: `step 3/tread` says more than `#4/#0`.
- **Read `warnings` before looking.** They explain most empty or black pictures.
- **Use `screen` to aim.** It tells which part of the picture each mesh covers, or `null` if it is out of view.
- **Pick what looks odd.** `rust3d pick` names the object at a pixel, and everything behind it.
- **Look at several moments** of a scene that moves. The same time always gives the same picture, so nothing has to be played.
- **Look from several sides.** One picture hides what is behind and how far away things are.
- **Give the camera the picture's proportions**: `width / height` of the renderer. Otherwise everything is stretched.
- **Compare after a change** with `rust3d diff`, to see that nothing else moved.
- For pictures that should be identical on every machine, set `RUST3D_ADAPTER=software`.
