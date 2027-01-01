# 34. Lamps light up fog along the line of sight

2027-01-01. Accepted.

## Context

The beams of headlights in the `fog` scene were cones that add light. They had outlines and stripes, looked solid, and nothing cast a
shadow in them. What makes a beam visible is fog that sends light on to the camera, so the renderer should compute that.

## Alternatives

- **Better cones**, with soft edges. Cheap, but each lamp needs its own shape, they stop at what they meet with a hard edge, and cars
  in them still cast no shadow.
- **A grid of the air in front of the camera**, as large game engines have. Its cost hardly grows with the number of lamps, but it needs
  compute shaders, which WebGL 2 lacks, and it blurs narrow beams.
- **Blurring the light around lamps**, which bloom does already. It knows nothing of beams or shadows.

## Decision

- `Fog::scatter` is the part of light that each metre of fog sends elsewhere. The default is 0, and then nothing changes. It is part of
  the scene; `Quality::fog_samples` says how well it is drawn: 0 in `FAST`, 12 in `STANDARD`, 24 in `HIGH`.
- After the scene, one triangle over the whole picture adds the light. For each pixel and lamp it takes samples up to what the pixel
  shows. They are at equal angles as seen from the lamp (Kulla and Fajardo, 2012), so that most are near it, and only in the part of the line that
  is in the cone of a spotlight. Which places exactly differs per pixel, as for soft shadows.
- Most light goes on roughly in its direction (Henyey and Greenstein, g = 0.5), so lamps that face the camera glow more.
- Shadows come from the maps that lamps have already, looked up once per sample, so they are not softer with distance.
- Distance fog hides this light as it hides things. Fog itself has no start, whatever `near` is.
- Colours on the screen are final and get no brighter than white, so they make room first: `color * (1 - m) + fog`, where `m` is the
  brightest channel of the fog. For bloom and lenses, which work with light, it is simply added.

## Consequences

- It needs to know the depth first, so opaque things are drawn twice, as for occlusion.
- See-through things count as absent: glass does not dim the light of fog behind it.
- The sun and lights from all around do not light up fog this way. `Fog::color` stands for those.
- Frames with several views, and live pictures in overlays, leave it out. `Renderer::frame_quality` tells.
- In `fog` at 1920 by 1080 on an M1 Pro, with four headlights that cast shadows, it takes 6 ms in `STANDARD` and 8 to 13 ms in `HIGH`.
