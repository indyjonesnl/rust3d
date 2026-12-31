# 23. Light from the sky, and fog

2026-12-31. Accepted.

## Hemisphere light

- It means what three.js's does: a surface gets `mix(ground, sky, 0.5 * dot(n, up) + 0.5)`, where ambient light reaches it.
- That is linear in the normal, so all hemisphere lights together are one ambient colour and three more colours, for x, y and z. Any number of
  them cost the same, and none counts towards the sixteen lights.
- **Up is the object's +Y**, so turning the object turns the light. three.js uses the object's *position*, which by default is (0, 1, 0). Here
  objects start at the origin, and a position that means a direction surprises.
- It is an option of the pipeline. An `if` would have done, but even an unused one made Metal round 6 pixels of the approved pictures differently.
