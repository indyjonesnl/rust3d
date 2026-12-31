# 26. A shadow map around a chosen place

2026-12-31. Accepted.

## Context

The shadow map of the directional light is fitted around everything that casts shadows. On a map with places far apart, a texel is then larger than a door.

## Decision

- `DirectionalLight::shadow_area(center, half_size)`: a square seen from the light, around a point of the world. three.js has the same as
  the shadow's camera, with six numbers. Without it, everything stays as it was.
- **Its depth is still fitted**, to all that reaches into the square as seen from the light. So a tower outside still throws its shadow in.
- **The middle is rounded to whole texels**, so edges do not shimmer when the area follows a player.
- **Beyond it, everything is lit.** The outermost texels of the map are never drawn to, which does this for sharp and soft shadows without a change
  to the shader.
- No cascades. They need several maps or lookups for each pixel, which phones pay for everywhere.

The limit of 64 meshes in a draw stays. 1,500 meshes of 80 geometries are about 19 of each, so more would not make fewer draws. It would take larger
uniform buffers than WebGL 2 promises.

## Consequences

- There is a visible end to shadows if the area is smaller than what is in view.
- With point lights that cast shadows, meshes outside the area are still uploaded, because those lights may need them.
