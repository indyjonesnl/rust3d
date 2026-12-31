# Roadmap

Order matters, dates do not. Nothing below exists yet unless it says so.

## 0.1: a foundation (done)

See [PROJECT_STATUS.md](PROJECT_STATUS.md).

## 0.2: scenes worth looking at (in progress)

Done: shadows for one directional light and four point lights; a gallery with approved pictures; textures for all properties of a standard
material, from PNG and JPEG; alpha cutoff; glTF import (meshes, materials, hierarchy, lights); reflections and soft light from environments; tone mapping, as a choice.

- Environments from `.hdr` files, and as a visible background

## 0.3: interaction (in progress)

Done: orbit controls; raycasting and picking; `rust3d view`, which follows changes to a scene file; browsers with WebGPU or WebGL 2, and touch (experimental).

- Browsers: reading pictures back

## 0.4: motion and scale (in progress)

Done: animation of transforms with blending, from Rust, JSON and glTF; skeletons from glTF.

- Morph targets
- Done: drawing equal meshes together, and skipping what is out of view

## 0.5: for games and tools (in progress)

Done: vertex colours, also from glTF; light from the sky, fog, glows, clip planes; more shapes; several views in one frame; windows that come and go, as on Android; overlays
with shapes, images and text, as an option.

- Running on an Android phone
- Right-to-left text and fallback between fonts, if someone needs them

## Later

Spotlights, compressed glTF, physical material extensions, custom shaders, post-processing, particles,
transform controls. Physics as an example of integration rather than a feature.

## Not planned

An ECS, an editor, widgets and input for menus, audio, networking, a scripting language, or an agent protocol. The CLI and JSON cover agents until
there is evidence that they do not.
