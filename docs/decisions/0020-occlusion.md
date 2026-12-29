# 20. Darkening where objects touch follows from depth, and dims only light from all around

2026-12-29. Accepted.

## Context

Ambient light and environments reach every surface equally, so objects in the shade seem to float, and corners are as bright as
walls. Light maps solve that only for what stands still.

## Alternatives

- **Darken the finished picture**, as many games did. Simple, but it also dims sunlight and lamps, which looks like dirt.
- **Random points around each pixel** (Crytek, 2007). Well known, but needs many of them, and has no right answer to test against.
- **Rays through the scene.** Better, but needs hardware that wgpu does not offer everywhere, or structures that rust3d does not have.

## Decision

- Before the scene, draw its depth once more, without multisampling. For each pixel, find the horizon in a few directions and work out
  how much light arrives between them ("GTAO"; Jimenez et al., 2016). Right in a corner that is half, which a test checks.
- Each of 4 x 4 pixels looks in other directions, and an average that stops at edges hides that.
- The shader for materials multiplies ambient light and the environment by it. Lights and light maps have shadows of their own.
- Reflections of the environment are dimmed less the smoother a surface is, because mirrors look in one direction (Lagarde, 2014).
- At edges, where a pixel shows several surfaces, each takes the value of the neighbour at its own distance. Transparent surfaces take none.
- `Quality::occlusion_samples` is 16 in `HIGH` and 0 otherwise, so default pictures do not change. How far it reaches is about the size
  of the scene, so that is `Scene::occlusion_radius`, 0.5 by default.
- Scenes without light from all around skip it.

## Consequences

- Measured on an Apple M1 Pro at 1920 x 1080 with `HIGH`, in ms per frame:

  | | without | with |
  | --- | --- | --- |
  | castle | 2.37 | 5.24 |
  | city | 1.56 | 3.61 |
  | table | 2.73 | 5.03 |
  | streetlamp | 8.36 | 11.74 |

- It knows only what is in the picture: what is hidden or outside it darkens nothing, so darkening can change at the borders as the camera moves.
- It looks no farther than a quarter of the picture's height, so up close it reaches less far.
- It does not see relief from height maps, which only shade themselves from lights.
- Light that bounces is not added, so corners between bright walls are somewhat too dark.
