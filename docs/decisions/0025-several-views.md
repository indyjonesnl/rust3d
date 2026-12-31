# 25. Several views in one render pass

2026-12-31. Accepted.

## Context

A split screen, a map in a corner, or rooms that lie far apart in one scene need several cameras in one frame, and often other fog and light.
Drawing twice would present twice, draw the shadow maps twice, and on phones load and store the picture in between.

## Decision

- `Renderer::render_views(&scene, &[View])`. A `View` belongs to the renderer, not to the scene, so scene files and reports do not know it.
  `render` is the same with one view.
- **One pass.** Each view sets the viewport, and first draws a triangle with its background at the far end, which also resets depth. So
  views may overlap. A single view without a viewport clears as before, and its pictures are bit for bit the same.
- **Objects are hidden by id**, with everything below them. A mask of layers would be another number on each object that means nothing by itself.
- **Shadow maps are shared.** Hidden meshes therefore still cast shadows, and a light that a view replaces keeps its place.
- Each view has its own uniforms and list of draws, so each sees only what is in front of its camera. The first one also lists what only casts shadows.

## Consequences

- The look (bloom, vignette, grain), exposure and tone mapping are those of the whole picture. Bloom crosses borders.
- Occlusion needs the depth of one camera, so it is left out with several views. `Renderer::frame_quality` tells, and a warning is logged.
- Windows opened with `window::run` draw one view. Programs with several use a `Renderer`.
