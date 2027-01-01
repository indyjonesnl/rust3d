# 28. Overlays are plain data, drawn with one shader

2026-12-31. Accepted.

## Context

Games need menus, labels and icons. rust3d could only draw scenes, and a menu made of meshes has blurry text, needs a camera and
costs a 3D frame.

## Alternatives

- **egui or another toolkit.** They bring their own widgets, input and look. Games want their own.
- **vello or lyon.** Vello needs compute shaders, which WebGL 2 lacks. Lyon makes triangles for every curve; edges are then only as smooth as
  multisampling.
- **Flat objects in the scene.** They would pass through lights, tone mapping, bloom and multisampling, which text does not survive.

## Decision

- `Overlay` is a list of items in pixels, in a new crate, `rust3d-overlay`, which knows nothing about GPUs. Programs can test their menus
  without a driver. It is not in `rust3d-core`, because fonts are a large dependency that scenes do not need.
- Every item is a rectangle with 128 bytes of its own, drawn by one shader. Shapes and shadows are distances to a rounded
  rectangle, so edges are sharp at any size. Shadows use the formula of Evan Wallace for blurred rounded boxes.
- Clips are part of each item, and not the GPU's scissor. So are images: those up to 512 pixels share a texture with layers. Hundreds of items
  are then one draw call. Only larger images start another.
- The overlay has its own pass, over the finished picture, with one sample per pixel. Alone, that pass is the whole frame.
- Light mixes linearly, as the render target does by itself. The other choice, mixing sRGB values as browsers do, needs another view of the window's
  texture, which WebGL lacks. Text would then be too thin when dark and too bold when light, so the shader corrects its coverage: fully for dark
  text, and halfway for light text.
- Groups fade each item by itself. Fading a group as a whole needs a texture and passes for each.
- Atlases grow by a page when they are full, after forgetting what was not used for 300 frames. When they cannot grow, they
  forget all that this frame does not need. If that is not enough, drawing fails with `OverlayFull`.

- **An option**, the feature `overlay`, off by default as `gltf` and `window` are. Without it, the font libraries are not compiled.
- **Only drawing.** Widgets, input and layout stay out: rust3d is a library, not a game engine, and games want their own.

## Consequences

- On an Apple M1 Pro, 300 cards with shadows, icons and labels take about 0.6 ms of CPU time per frame. The first frame with 300 new icons of
  256 pixels takes about 0.2 s, mostly for making them smaller.
- Images are stored with a margin, so neighbours do not mix, and with four sizes. Icons drawn smaller than an eighth of their size may flicker
  when they move.
- Items of a half-faded group shine through each other.
- Everything translates to WebGL 2, and Firefox draws the same pixels with it as Metal does without a browser.
