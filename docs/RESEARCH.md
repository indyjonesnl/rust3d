# Research

State of the ecosystem on 25 December 2026. Numbers come from crates.io and GitHub; statements marked
*tested* were tried on the development machine, the others come from the projects' own documentation.

## Conclusion

1. **Build a small core on wgpu.** The Rust ports of three.js are large and aim at completeness or fidelity.
   None offers a small, idiomatic library that treats headless and GPU-less rendering, checkable scene
   files and machine-readable inspection as its main purpose. That is the gap.
2. **Do software rendering through Vulkan drivers**, not with a rasterizer of our own. lavapipe works today.
   VROOOM works too (*tested*) and is a drop-in alternative.

## Existing projects

| Project | Version | License | Stars | What it is | Relation to our goals |
| --- | --- | --- | --- | --- | --- |
| [three.js](https://threejs.org) | | MIT | 122.6k | The reference for approachable 3D | JavaScript; our model for concepts, names and conventions |
| [Bevy](https://bevy.org) | 0.20.1, Oct 2026 | MIT/Apache | 50.8k | Game engine built around an ECS | Excellent engine; ECS and app lifecycle are what we want to avoid requiring |
| [Fyrox](https://fyrox.rs) | 1.0.1, Mar 2026 | MIT | 9.8k | Game engine with editor | Scene graph, but a full engine; OpenGL |
| [three-d](https://github.com/asny/three-d) | 0.19.0, Apr 2026 | MIT | 1.7k | Mid-level renderer on OpenGL | Closest in spirit and active. Objects are drawn from lists; no scene graph. OpenGL (glow) |
| [kiss3d](https://github.com/dimforge/kiss3d) | 0.47.0, Oct 2026 | BSD-3 | 1.8k | Simple visualisation, on wgpu | Easy, but built around a window it owns |
| [rend3](https://github.com/BVE-Reborn/rend3) | 0.3.0, 2022 | MIT/Apache/Zlib | | Renderer library on wgpu | Archived |
| [three](https://github.com/three-rs/three) | 0.4.0, 2019 | MIT/Apache | 558 | First three.js-like Rust crate | Abandoned |
| [renderling](https://github.com/schell/renderling) | 0.4.9, 2024 | MIT/Apache | 256 | GPU-driven renderer with shaders in Rust | Experimental direction of its own |
| [scenix](https://github.com/AarambhDevHub/scenix) | 1.10.0, Oct 2026 | | 8 | Two dozen three.js-like crates | New and broad |

Also seen: myth_scene, Penumbra, fframes_three_d, Snowapril/three.rs, and the software rasterizers euc, drawen and
he3d-renderer. All small, new or dormant.

### The two serious three.js ports

| | [threers](https://github.com/eugenehp/threers) 0.1.8 | [three-rs](https://github.com/oneilltomhq/three-rs) 0.4.0 |
| --- | --- | --- |
| Released | 22 Dec 2026 | 24 Dec 2026 |
| License | MIT **and** Apache-2.0 | MIT |
| Stars | 59 | 16 |
| Aim | Everything: path tracing, CAD, splats, codecs, physics; also for JavaScript, Python and Node | Faithful port, node materials included, graded against three.js's own screenshots (100 of 215 pages) |
| Size | About 760,000 lines of Rust published | Large |
| Style | three.js-like | `f64`, shared nodes with `borrow_mut()`, as in JavaScript |
| Minimum Rust | 1.99 | 1.90 |
| Without a GPU | lavapipe, if it is the only driver (*tested*) | lavapipe, used in its CI (*tested*) |

**Join one of them?** Considered seriously. three-rs is impressive, and the better choice for anyone who wants
three.js itself in Rust. But its purpose is to match three.js, including its shared mutable object model, and ours is to be small
and idiomatic. threers is orders of magnitude larger than what this project wants to maintain or ask others to understand.
Changing the direction of either would be unwelcome. Contributing specific improvements is not.

## Rendering options

| Option | For | Against | Verdict |
| --- | --- | --- | --- |
| **wgpu** 31 | Safe; Vulkan, Metal, D3D12, browsers; MIT/Apache; very active, 31M recent downloads | Breaking release every few months; about 90 crates | **Chosen** |
| Direct Vulkan (ash, vulkano) | Control | `unsafe` or heavy; no Apple or browser path; far more code | No |
| Blade | Lean | Smaller community and coverage | No |
| Own CPU rasterizer | No driver needed; fully deterministic | A second renderer to keep identical, forever; slow without a JIT | No; revisit if a driver cannot be installed somewhere that matters |
| Software Vulkan driver | Same code path and picture as a GPU | Needs a driver installed | **Chosen** |

## VROOOM

[google/vrooom](https://github.com/google/vrooom), examined at `cf2c4ab`.

- **What**: a Vulkan 1.4 driver that runs on the CPU. Rust, with a little C for window systems; compiles shaders to machine
  code with Cranelift. Linux and Android.
- **License**: Apache-2.0.
- **Maturity**: public since 12 December 2026, two or three contributors, many changes a day. Its history shows
  systematic work through Khronos' conformance tests, but it is not certified and says so. No releases, not on crates.io.
- **Limits**: the roadmap lists robustness2, extended_dynamic_state3 and a persistent shader cache as missing.
- **Security**: the default build is meant for trusted shaders; there is a `hardened` feature.
- **Building** (*tested*): under 4 minutes on a busy machine; needs clang and Wayland/X11 development files; gives a 27 MB library.
- **Compatibility with wgpu** (*tested*): works, after opting in to non-conformant drivers. All rust3d tests pass.
- **Speed** (*tested*): similar to lavapipe in our one benchmark.

**Role**: an optional second software driver, and a valuable independent check. Not a dependency: it is loaded by the Vulkan loader and
needs no code here except the opt-in. Details in [rendering-backends.md](rendering-backends.md).

## Dependencies chosen

| Crate | For | License | Remarks |
| --- | --- | --- | --- |
| wgpu 31 | Drawing | MIT/Apache | See above |
| glam 0.34 | Vectors and matrices | MIT/Apache | De facto standard; appears in our public API, so its breaking releases are ours |
| winit 0.30 | Windows | Apache | Optional |
| png 0.18 | Pictures | MIT/Apache | Much smaller than `image` |
| serde, serde_json | JSON | MIT/Apache | Optional |
| thiserror 2 | Errors | MIT/Apache | |
| bytemuck, pollster, log | Glue | Permissive | Tiny |

For later: `gltf` 1.4.1 works but was last released in May 2024.

## Not investigated

Browsers, Windows and macOS were not available. SwiftShader was not run. Compile times and frame rates of the
alternatives were not compared, because the machine was too busy for fair measurements.
