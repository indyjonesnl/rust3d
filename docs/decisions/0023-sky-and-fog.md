# 23. Light from the sky, and fog

2026-12-31. Accepted.

## Hemisphere light

- It means what three.js's does: a surface gets `mix(ground, sky, 0.5 * dot(n, up) + 0.5)`, where ambient light reaches it.
- That is linear in the normal, so all hemisphere lights together are one ambient colour and three more colours, for x, y and z. Any number of
  them cost the same, and none counts towards the sixteen lights.
- **Up is the object's +Y**, so turning the object turns the light. three.js uses the object's *position*, which by default is (0, 1, 0). Here
  objects start at the origin, and a position that means a direction surprises.
- It is an option of the pipeline. An `if` would have done, but even an unused one made Metal round 6 pixels of the approved pictures differently.

## Fog

- As three.js's `Fog`: `smoothstep(near, far, depth)`, where depth is measured along the view and not to the camera itself. three.js calls it
  linear, but its shader uses `smoothstep`, and scenes that come from there should look the same.
- It is mixed in as light, not as sRGB numbers like in three.js, because everything here is. Halfway, a dark surface in bright fog is
  somewhat lighter than there.
- It comes after exposure and tone mapping. A surface that is hidden entirely then has exactly the colour of a background that is given the same
  colour, because the background is not tone mapped either.
- The camera is a plane in the shader, scaled so that it gives 0 at `near` and 1 at `far`. That works for perspective and orthographic cameras.
- Fog is an option of the pipeline, so scenes without it pay nothing. The first frame with fog builds new pipelines.
- Only the picture has fog. It dims no light, and mirrors do not show it.
