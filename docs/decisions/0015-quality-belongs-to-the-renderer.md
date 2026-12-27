# 15. Quality belongs to the renderer, with presets to start from

2026-12-27. Accepted.

## Context

Some people show detailed models and want them to look as real as possible. Others make games for phones and want speed.
Both should be able to use rust3d, and more features that take time are coming.

## Alternatives

- **Settings in the scene.** One file then says everything, but the same scene should run on a phone and in a photo.
- **Separate settings only**, as in three.js. Flexible, but everyone has to learn all of them.
- **Presets only.** Simple, but a fast game cannot have one nice thing.

## Decision

- `Quality` is a plain struct with constants `FAST`, `STANDARD` and `HIGH`. Take one and change fields:
  `Quality { anisotropy: 4, ..Quality::FAST }`.
- It goes to `RendererBuilder::quality`, `window::run_with_quality`, and `--quality` on the command line. Scene files do not know it. What belongs
  to a model, such as a light map, does go into the scene.
- What is turned off costs nothing: no pass, and no work in shaders.
- `STANDARD` is the default and draws what rust3d drew before. New features start turned off in it.
- Nothing is lowered silently. `Renderer::quality` returns what the driver does, and `render` warns if that is less.
- `RendererBuilder::samples` is gone; it is a field now.

## Consequences

- Measured on an Apple M1 Pro at 1920 x 1080, in ms per frame:

  | | `FAST` with 1 sample | `FAST` | `STANDARD` | `HIGH` |
  | --- | --- | --- | --- | --- |
  | castle | 0.73 | 0.78 | 0.80 | 0.94 |
  | city | 0.47 | 0.50 | 0.53 | 0.68 |
  | table | 0.52 | 0.54 | 0.58 | 0.72 |
  | textures | 0.69 | 0.74 | 0.77 | 0.90 |

  So smooth edges are worth their price, and `FAST` keeps them. The presets are close together for now; features to come will set them apart.
  No phone has been measured.
- A shadow map takes 4, 16 or 64 MB, once a light casts shadows.
- The quality of a renderer cannot be changed; make another one.
- New fields break programs that list all fields, but not those that end with `..`.
