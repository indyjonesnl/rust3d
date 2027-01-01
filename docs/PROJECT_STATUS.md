# Project status

Last updated: 2027-01-01. Milestone 0.1 of the [roadmap](ROADMAP.md) is complete, 0.2 is in
progress. Public on GitHub; no crates published.

## Implemented

- **Scene**: graph with groups, meshes and lights; transforms; perspective and orthographic cameras
- **Geometry**: box, sphere, plane, cylinder, cone, torus, disc, ring, capsule, octahedron, icosahedron, turned profiles, outlines with holes that are flat or
  have thickness and rounded edges, custom buffers with computed normals
- **Vertex colours**: blended between vertices; shapes that are moved, coloured and merged into one; and parts that take a colour of each object
- **Materials**: basic and standard (metallic-roughness), opacity, wireframe, double-sided
- **Textures**: colour, roughness and metalness, normals, occlusion and emission, from PNG, JPEG or pixels, with mipmaps;
  repeated, clamped or mirrored; blended, cut out or opaque
- **glTF**: hierarchy, meshes, vertex colours, materials, lights; from Rust, in JSON scenes, and directly in every command. Limits are in
  [scene-format.md](scene-format.md#models)
- **Lights**: ambient, hemisphere, directional, point, spot; at most 16 of the last three together
- **Shadows**: from one directional light, fitted to the scene or to a place you choose, and up to four point lights and spotlights; with `Quality::HIGH` softer with distance, as wide as the light
- **Glows**: materials that add their colour to what is behind them, and a choice of what hides what
- **Clip planes**: up to four per mesh, in the world, that cut off parts of it and of its shadow
- **Fog**: by distance along the view, as in three.js; materials can opt out; point lights and spotlights can light it up, with beams and shadows in them (`Fog::scatter`)
- **Environments**: reflections and soft light from a studio, a sky, or a function; prepared on the CPU, so all drivers
  show the same
- **Tone mapping**: none, Khronos' PBR Neutral, or film (ACES)
- **Looks**: exposure, bloom from light beyond white, vignette and grain
- **Lenses**: what is out of focus is blurred, quickly in live scenes, and exactly in photos that average many pictures (`render_photo`, `render --photo`)
- **Relief**: height maps, for surfaces with depth that shade themselves from every light
- **Occlusion**: with `Quality::HIGH`, less light from all around in corners and where objects touch
- **Light maps**: light worked out beforehand, with its own texture coordinates, for soft shadows and bounced light at hardly any cost
- **Quality**: `Quality::FAST`, `STANDARD` and `HIGH`, or your own mix: samples, sharpness of textures at an angle, size of the shadow map, soft shadows, relief, occlusion, bloom and the like
- **Rendering**: offscreen and in windows, 4x multisampling, choice of driver, PNG, image comparison
- **Several views**: up to 32 cameras in one frame, each with its own part of the output, background, fog and lights; from Rust
- **For agents**: JSON scenes, validation, reports, the `rust3d` command
- **Snapshots**: `rust3d::snapshot` gives Rust programs what `render` and `inspect` give scene files; see [agents.md](agents.md)
- **Gallery**: `rust3d gallery` draws all scenes, compares them with approved pictures and writes a page; fifteen example scenes
- **Picking**: `Camera::ray` and `Scene::raycast`, clicks and taps in windows and browsers, and `rust3d pick` for a pixel
- **Animation**: position, rotation and scale over time, blended by weight; from Rust, JSON and glTF. `--time` shows any moment
- **Many objects**: equal meshes are drawn together, and what is out of view is skipped; `examples/asteroids` has 10,000
- **Skeletons**: glTF characters move, on the GPU; picking, bounds and shadows follow
- **Overlays** (feature `overlay`): shapes, images and text over a scene or alone; measured text for tests; see [overlay.md](overlay.md)
- **Live pictures**: small scenes in the middle of an overlay, on a transparent background, without leaving the GPU
- **Your own window**: anything with raw-window-handle, also Android's; windows can go and come back; choice of present mode; frames captured to pixels
- **Looking around**: `OrbitControls`, mouse input, and `rust3d view`, which follows changes to a scene file, its images and its models

Experimental: windows, Android, [browsers](browsers.md), and rendering on VROOOM.

## Verified, and how

| What | Where |
| --- | --- |
| All tests, with all features | lavapipe, VROOOM `cf2c4ab`, NVIDIA RTX 5070, Intel integrated; Linux x86-64. Apple M1 Pro; macOS 14 |
| Picking | Rays through every pixel of two pictures hit the mesh that was drawn there, but for at most 8 pixels on edges |
| Animation | Curves against polynomials and hand-computed positions. Khronos' InterpolationTest, BoxAnimated and CesiumMilkTruck looked at by eye at several times |
| Skeletons | Rays against a picture of 150 bent tubes, light and shadow of a bent one; Khronos' Fox, CesiumMan and BrainStem looked at by eye at several times |
| Many objects | 256 squares with their own colours, some out of view; a shadow from out of view; the asteroids before and after: 11 of 921,600 pixels differ |
| Relief | Where a step shades what is below it, for a directional and a point light; how far depth moves what is seen at an angle; the light on a slope; all against geometry. `streetlamp` looked at by eye. CI draws `streetlamp` in Chrome |
| Occlusion | Half of the light in a corner, all of it away from it, none taken from lights and light maps; `table`, `castle` and `streetlamp` looked at by eye. CI draws it in Chrome |
| Looks | Exposure, film curve, bloom, vignette and grain against hand-computed values; glow of lamps 20 times as strong, half transparent, and with a light map; `neon` and `still_life` looked at by eye. CI draws `neon` in Chrome |
| Depth in WebGL | Soft shadows, occlusion and lenses read depth, which was 0 everywhere in browsers without WebGPU until 2027-01-01. `web-test.mjs` compares `table`, `lens` and `fog` at high quality; not `streetlamp`, because lavapipe has no anisotropic filtering |
| Lenses | The width and shape of an edge at two distances, in live scenes and photos, against geometry; what is in focus stays sharp; lamps keep their light; the 13 older scenes are bit for bit the same at `FAST` and `STANDARD`, and at most 2/255 off in 0.01% of pixels at `HIGH`. `lens` and `still_life` looked at by eye |
| Shadows of lamps | Five boxes around a lamp: every pixel of the wall against rays, in five of the six directions; no surface shadows itself at three qualities, four heights and three angles; the width of an edge against geometry. `streetlamp` looked at by eye. CI draws `streetlamp` in Chrome, and soft ones in `fog` |
| Spotlights | Every pixel of a wall in, at the edge of and outside a slanted cone against a point light; its shadows are the same as a point light's at two qualities and three angles; the 14 older scenes are bit for bit the same. `fog` looked at by eye, also from above |
| Soft shadows | The width and shape of an edge at two distances against geometry; surfaces up to 85 degrees from a wide light do not shadow themselves; `table`, `castle` and `still_life` looked at by eye. CI draws `table` in Chrome |
| Light maps and quality | Hand-computed colours; on an M1 Pro, all nine older scenes are bit for bit the same as before. The shader translates to WebGL 2's language, but has not run in a browser since |
| Overlays | Edges, corners, borders, shadows, clips, fading, images and text against values worked out by hand or numerically; the pictures of the `overlay` example looked at by eye, and text in six fonts. Firefox with WebGL 2 gives exactly the pixels that Metal does |
| Live pictures | Transparency, colours, edges over light and dark, order, clips, opacity, new content and new sizes against values worked out by hand; the main scene is bit for bit the same with and without them. `overlay-people` looked at by eye. Firefox with WebGL 2 differs from Metal by at most 1/255; shown after a window was replaced on macOS |
| Windows that come and go | On macOS: opened, resized, removed, drawn without, and replaced by another; four present modes; captured in between, looked at by eye |
| Android | Compiles for `aarch64-linux-android`, also with `android-activity`. **Not run on a phone** |
| Vertex colours | Hand-computed colours, lit and unlit; white ones change nothing with textures, light maps, relief, bloom, joints and shadows. Tints per object, in one draw. From glTF as bytes, 16-bit numbers and floats |
| Hemisphere light | Hand-computed colours at five angles, turned, and several together |
| Fog | Hand-computed colours at four distances seen at an angle, lit with tone mapping and unlit; glass in front of a solid, halfway and at the end of the fog. `fog`, with cars whose windows fade with them, looked at by eye |
| Lit fog | The glow around a point light and in the cone of a spotlight at five places against an integral, with and without something behind it and bloom; a wall leaves the fog behind it dark; the 14 older scenes are bit for bit the same. `fog` looked at by eye |
| Additive materials | Hand-computed sums in any order, with bloom, behind opaque things and in fog; what depth hides, opaque and transparent |
| Clip planes | Every pixel of three cut squares; shadows of cut meshes, also with a skeleton and with holes; picking |
| Several views | Every pixel of two views; an inset over something nearer; lights changed and shadows shared; one view is the same as none, bit for bit; split pictures looked at by eye |
| Shapes | Volume or area, winding, orientation; outlines that are concave, have several holes, or cannot be filled; looked at by eye |
| Shadow areas | Every pixel near two shadows, one outside the area, at two qualities; the map moves in whole texels |
| Draw calls | 1,500 meshes of 80 geometries take 160, half of them for shadows |
| WebGL 2 | `tests/webgl.rs` translates every shader to its language, with all options off and on. Not run in a browser since |
| Pictures looked at by eye | All scenes in `examples/scenes`; `lighting`, `procedural_geometry`, `headless`, `still_life` |
| glTF | 35 of Khronos' sample models, looked at by eye; all of their test cards pass for what is supported. They are not in this repository. 60,000 randomly damaged ones, some animated or with a skeleton, caused no panic |
| `rotating_cube` | X11 (through Xwayland): two screenshots show it turning. Wayland: ran without errors, picture not captured |
| `rust3d view` | Virtual X11 display with a simulated mouse: turning, zooming, reloading, and surviving a broken file. CI opens a window for 5 frames |
| GitHub Actions | The pictures drawn there match the approved ones, but for 2 pixels of `room` |
| Browsers | Firefox (page screenshots) and Chrome (texture drawn to), with a simulated mouse; see [browsers.md](browsers.md#tested). CI compares all scenes in Chrome with WebGL |
| No GPU at all | `scripts/ci.sh` in a clean Ubuntu 24.04 container without `/dev/dri` |
| That CI notices mistakes | Mirroring shadow lookups in the shader made `scripts/ci.sh` fail on all five scenes |
| Minimum Rust version | `cargo +1.98 check` |

**Not tested**: Windows, windows on macOS beyond opening and drawing a few frames, browsers other than Chrome and Firefox, Linux on aarch64, overlays on anything but an M1 Pro, resizing a window by hand.

## Known issues

- Overlays have no right-to-left text, coloured emoji or fallback between fonts, and fade groups item by item.
- Live pictures have no bloom, vignette, grain, occlusion or lens, and flicker when shown much smaller than they are.
- Overlays are not in JSON scenes, and `inspect` does not see them.
- The first frame with hundreds of new icons takes long, about 0.2 s for 300 of 256 pixels on an M1 Pro.
- Relief does not change outlines, and its shadows fall only on itself.
- Soft shadows of several lamps are slow, about 8 ms each on an M1 Pro ([ADR 21](decisions/0021-lamp-shadows.md)). Shadow maps of lamps are drawn again in every frame, also when nothing moves.
- Occlusion is left out when a frame has several views; `Renderer::frame_quality` tells.
- Occlusion knows only what is in the picture, so it can change at the borders when the camera moves.
- The blur of a lens goes by what is solid, so transparent things blur as much as what is behind them. It is left out when a frame has several views.
- Grain stands still when things move.
- Soft shadows of thin objects under very wide lights show grain, and highlights ignore how wide a light is.
- Bright areas clip to white unless a scene sets `tone_mapping`, and metals look dark unless it has an `environment`.
- Environments cannot be loaded from files yet, are not visible as a background, and reflect no objects.
- Preparing a new environment takes a moment, so do not make one for every frame. Changing `intensity` is free.
- Transparent objects are sorted by their centres, so intersecting ones can blend wrongly.
- Blended meshes cast no shadow; use an alpha cutoff for leaves and fences.
- Textures blur at shallow angles, unless `Quality::anisotropy` is more than 1.
- Light maps have 8 bits and no direction, so relief does not catch their light. rust3d cannot make them, or read them from glTF.
- `Quality::FAST` has not been measured on a phone.
- Unless a light has a `shadow_area`, the shadow map covers all opaque meshes, so shadows are coarse in scenes with a very large floor.
- Every object costs the CPU some time in every frame, also out of view: about 3 ms for 10,000 of them. [ADR 14](decisions/0014-equal-meshes-are-drawn-together.md) says where it goes.
- Raycasting looks at every triangle of each mesh whose box the ray touches, which is slow for very detailed models.
- Shadows are fitted to the scene in every frame, so their edges can shimmer when something moves at its border.
- glTF files with `KHR_animation_pointer` channels without a node are refused, because the `gltf` crate cannot read them.
- Wireframe lines are one pixel wide.
- `out-of-view` uses bounding boxes, so an object just outside a corner may go unreported.

## Failed experiments

- **OpenGL as a fallback.** It ignored the choice of a software Vulkan driver, picked the GPU and lost the device. Removed; see
  [ADR 3](decisions/0003-software-rendering-through-vulkan-drivers.md).
- **VROOOM with wgpu's defaults.** wgpu hides it, for lack of a conformance version. rust3d now opts in as a second attempt.

## Discoveries

- NVIDIA's Vulkan driver (580.196.11, with loader 1.3.275) crashes if two threads open it at once. `adapter.rs` holds a lock; `tests/threads.rs` checks it.
- The `gltf` crate panics on some invalid files even though it validates. `check` in `rust3d-assets/src/gltf.rs` finds those first.
- Asking for the high-performance GPU crashes Firefox on a laptop with two GPUs, so in browsers rust3d leaves the choice to the browser.
- SwiftShader does not encode sRGB when it resolves multisampling into an sRGB view of a canvas, so browsers without a GPU show dark colours.
- swash 0.2.11 draws a font with the axes of the variable font before it, unless they are set each time. A test in `rust3d-overlay` checks it.
- winit counts simulated wheel clicks (`xdotool click 4`) twice on X11. Its source treats real wheels differently.
- Drivers agree closely, but not exactly. A tolerance of 8/255 on 0.2% of pixels is ample.

## Next tasks

Towards pictures that look real, each as a choice in `Quality`:
reflections of nearby objects, glass that bends light, and light that shines through fruit and leaves. `still_life` shows what they should replace.

1. **Morph targets**, the most common thing that glTF import still leaves out.
2. **Environments from `.hdr` files**, and showing them as the background.
3. **Browsers, continued**: iPhones, Safari, other systems.

Before publishing crates: test Windows, and windows on macOS.