# 17. Soft shadows from the shadow map, as wide as the light

2026-12-29. Accepted.

## Context

Real shadows are sharp where an object stands and get blurrier with distance, because lights are not points. All shadows in
rust3d had the same narrow edge.

## Alternatives

- **One setting for how blurry shadows are**, as in three.js. Cheap, but shadows then float: they are blurry at the foot too.
- **Blurring the map itself** (variance shadow maps). Fast for wide blur, but light leaks through where objects overlap.
- **Rays.** Exact, but WebGL has none, and neither do many phones.

## Decision

- Percentage-closer soft shadows (Fernando, 2005): look around in the shadow map for what is in front, then average over as wide
  an area as light would spread over that distance.
- `DirectionalLight::angular_size` is how wide the light looks, in degrees. It belongs to the scene. The default is the sun's, 0.53.
- `Quality::shadow_samples` is how often to look, twice per pixel. 0 keeps the shadows as they were, and is what `FAST` and `STANDARD` do.
  `HIGH` has 32.
- Samples follow the slope of the surface, or wide lights would make floors shadow themselves.
- Each pixel turns its samples differently. That gives fine grain where there would be steps. It does not change over time, so pictures
  stay repeatable.

## Consequences

- Measured on an Apple M1 Pro at 1920 x 1080 with a light 5 degrees wide, in ms per frame:

  | | `FAST` | `STANDARD` | `HIGH` without | `HIGH` with 16 | `HIGH` (32) | `HIGH` with 64 |
  | --- | --- | --- | --- | --- | --- | --- |
  | castle | 0.77 | 0.81 | 0.94 | 1.82 | 2.97 | 5.22 |
  | city | 0.50 | 0.53 | 0.68 | 1.32 | 2.17 | 3.81 |
  | table | 0.55 | 0.59 | 0.72 | 1.19 | 1.91 | 3.28 |

- The map only knows what is nearest to the light. Where shadows of near and far objects overlap, the width is a compromise.
- Very wide lights and thin objects show grain. More samples help.
- The map is bound twice, because a texture in WebGL cannot be both compared with and read.
- Highlights of a wide light are still those of a point.
