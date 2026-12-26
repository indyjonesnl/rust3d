# Project status

Last updated: 2026-12-26. Milestone 0.1 of the [roadmap](ROADMAP.md) is complete, 0.2 is in
progress. Hosted on GitHub; no crates published.

## Implemented

- **Scene**: graph with groups, meshes and lights; transforms; perspective and orthographic cameras
- **Geometry**: box, sphere, plane, cylinder, cone, torus, custom buffers with computed normals
- **Materials**: basic and standard (metallic-roughness), opacity, wireframe, double-sided
- **Textures**: colour maps from PNG or pixels, with mipmaps, repeating, sharp or smooth, transparent pixels
- **Lights**: ambient, directional, point; at most 16 directional and point lights together
- **Shadows**: from one directional light, fitted to the scene
- **Rendering**: offscreen and in windows, 4x multisampling, choice of driver, PNG, image comparison
- **For agents**: JSON scenes, validation, reports, the `rust3d` command
- **Gallery**: `rust3d gallery` draws all scenes, compares them with approved pictures and writes a page; six example scenes
- **Looking around**: `OrbitControls`, mouse input, and `rust3d view`, which follows changes to a scene file and its images

Experimental: windows, and rendering on VROOOM.

## Verified, and how

| What | Where |
| --- | --- |
| All tests, with all features | lavapipe, VROOOM `cf2c4ab`, NVIDIA RTX 5070, Intel integrated; Linux x86-64 |
| Pictures looked at by eye | All scenes in `examples/scenes`; `lighting`, `procedural_geometry`, `headless` |
| `rotating_cube` | X11 (through Xwayland): two screenshots show it turning. Wayland: ran without errors, picture not captured |
| `rust3d view` | Virtual X11 display with a simulated mouse: turning, zooming, reloading, and surviving a broken file. CI opens a window for 5 frames |
| GitHub Actions | Passes; the pictures drawn there match the approved ones exactly |
| No GPU at all | `scripts/ci.sh` in a clean Ubuntu 24.04 container without `/dev/dri` |
| That CI notices mistakes | Mirroring shadow lookups in the shader made `scripts/ci.sh` fail on all five scenes |
| Minimum Rust version | `cargo +1.98 check` |

**Not tested**: Windows, macOS, browsers, aarch64, resizing a window by hand.

## Known issues

- Bright areas clip to white; there is no tone mapping.
- Metals look dark, because there are no environment maps.
- Transparent objects are sorted by their centres, so intersecting ones can blend wrongly.
- Meshes with partly transparent textures cast no shadow, and there is no alpha cutoff.
- Textures blur at shallow angles (no anisotropic filtering).
- The shadow map covers all opaque meshes, so shadows are coarse in scenes with a very large floor.
- Every object is drawn, even out of view, with one draw call each.
- Wireframe lines are one pixel wide.
- `out-of-view` uses bounding boxes, so an object just outside a corner may go unreported.
- The code of conduct has no contact address yet.

## Failed experiments

- **OpenGL as a fallback.** It ignored the choice of a software Vulkan driver, picked the GPU and lost the device. Removed; see
  [ADR 3](decisions/0003-software-rendering-through-vulkan-drivers.md).
- **VROOOM with wgpu's defaults.** wgpu hides it, for lack of a conformance version. rust3d now opts in as a second attempt.

## Discoveries

- winit counts simulated wheel clicks (`xdotool click 4`) twice on X11. Its source treats real wheels differently.
- Drivers agree closely, but not exactly. A tolerance of 8/255 on 0.2% of pixels is ample.

## Next tasks

1. **glTF import**, in a new `rust3d-assets` crate, tested with Khronos' sample models. Brings JPEG and an alpha cutoff.
2. **Roughness, metalness, normal and emission textures**, which those models use. These are linear, except emission.
3. **Browser build**, so that the gallery can be interactive.
4. **Raycasting**: belongs in core and needs no GPU.
5. **Tone mapping**, so that bright areas do not clip.

Before the repository becomes public: turn on private vulnerability reporting and add a contact to the code of
conduct. Before publishing crates: test Windows and macOS.
