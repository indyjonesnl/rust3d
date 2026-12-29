# 18. A look belongs to the scene, and bloom uses the light behind the picture

2026-12-29. Accepted.

## Context

Photos have things that scenes lack: lamps glow, corners are darker, film turns bright colours white. The `still_life` example
did that itself, and drew its scene very dark so that light was not cut off at white.

## Alternatives

- **Draw everything in half floats, and do tone mapping last**, as most engines do. Then edges of bright things look jagged, because
  samples are averaged before tone mapping, and the background and basic materials change colour with it.
- **Bloom from the finished picture above a threshold.** Cheap, but a lamp glows no more than white paper.
- **Remember only how bright a pixel is**, next to its colour. Less memory, but a red lamp that turned white would glow white.
- **All of it in `Quality`.** But how a picture should look is not about the machine that draws it.

## Decision

- `Scene::look` has `exposure`, `bloom`, `vignette` and `grain`. `ToneMapping::Film` joins `Neutral`; it is Stephen Hill's fit of ACES.
- Exposure and tone mapping stay in the shader for materials, so they cost nothing extra and work at any quality.
- With bloom, materials also write their light before tone mapping to a second target, in half floats. It is halved again and again
  and added up on the way back (Jimenez, 2014). There is no threshold: brighter things glow more, as in a lens.
- Glow brings a pixel closer to white, never beyond: `1 - (1 - color) * exp(-bloom * light)`.
- `Quality::film` turns bloom, vignette and grain off. `FAST` does. `STANDARD` does not, unlike with other new features, because no scene
  had a look before: nothing changes unless a scene asks for it.
- In JSON, `emissive_intensity` makes lamps brighter than white. In Rust, `Color::linear` could do that already.

## Consequences

- The picture without bloom is the same to the bit, and scenes without a look have no extra pass.
- Measured on an Apple M1 Pro with `STANDARD`, in ms per frame:

  | | no look | vignette and grain | bloom | all |
  | --- | --- | --- | --- | --- |
  | castle, 1920 x 1080 | 0.82 | 0.96 | 1.37 | 1.37 |
  | city, 1920 x 1080 | 0.54 | 0.72 | 1.09 | 1.06 |
  | neon, 1920 x 1080 | 0.82 | 0.96 | 1.17 | 1.28 |
  | castle, 3840 x 2160 | 2.69 | 3.28 | 4.44 | 4.75 |
  | neon, 3840 x 2160 | 2.88 | 3.46 | 4.22 | 4.54 |

- Bloom takes about 100 MB at 1920 x 1080 with 4 samples, once used.
- Light is cut off at 100 times white for bloom, or single glints would light up the picture.
- Grain stands still when things move, because pictures must be repeatable.
- Reading light back, as opposed to colours, is not possible yet. Depth of field will want that.
