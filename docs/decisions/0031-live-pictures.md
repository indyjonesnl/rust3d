# 31. Scenes in the pictures of overlays

2026-12-31. Accepted.

## Context

Menus show characters that move: up to a dozen, between other items of an overlay, and in lists that scroll. Views of the output
([ADR 25](0025-several-views.md)) cannot do this. They share one scene, are opaque, lie below the whole overlay and end at whole pixels.

## Alternatives

- **Reading pixels back** and making a `Texture` of them. Slow everywhere, and in browsers it comes frames later.
- **Drawing scenes in the middle of the overlay's pass.** It would need a depth buffer and multisampling for the whole overlay, and could not
  fade a scene as a whole.
- **A handle that only a renderer can make.** Then code that lays out a menu needs a GPU, which overlays avoid.

## Decision

- `LivePicture` is a handle with a size and nothing else, in `rust3d-overlay`. `Picture` takes it in place of a `Texture`.
- `Renderer::render_live` draws a scene into its texture with the same code and pipelines as a frame. Only the target differs:
  its own size, and transparent instead of a background. The texture has the format of the output, or every pipeline would be needed twice.
- Blending over nothing gives colours that are multiplied with their opacity, and averaging samples keeps that. The overlay already
  expects such colours, so edges have no rim.
- Each call submits its own work, so scenes can share the buffers and shadow maps of the renderer one after the other. Geometries and textures were
  already kept for as long as the program has them. Environments are now too: with one place for them, a menu with a sky of its own would have prepared
  both again in each frame.
- Film effects and occlusion need textures of the size of the output, and are left out.

## Consequences

- Twelve pictures of 300 x 300, each with twelve lit spheres and drawn again in every frame, take 0.9 ms of CPU time on an Apple M1 Pro, and 1.5 ms if each
  has a shadow map.
- `Picture::texture` is now `Picture::source`.
- `Renderer::draw_calls` does not count these scenes.
- Pictures have one level of detail. Shown much smaller than they are, they flicker.
- Depth and samples are shared by pictures of equal size only, since WebGPU wants all of a pass to have one size.
