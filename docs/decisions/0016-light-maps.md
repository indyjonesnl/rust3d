# 16. Light maps replace soft light, and lights say whether they are baked

2026-12-27. Accepted.

## Context

Soft shadows and light that bounces make scenes look real, and take too long to work out for every frame. Where nothing moves,
it can be done once. The `still_life` example did so, but had to pretend: black materials that glow.

## Alternatives

- **The glow.** Works, but hides a surface's colour from reports and tools, and lights still add theirs.
- **As in three.js**, where a light map is added to all other light. Then everything that is in the map must be removed from the scene,
  also for objects that move and need it.
- **A map that replaces all light.** Simple, but glints of the sun disappear and a lamp that is carried around does nothing.

## Decision

- `StandardMaterial::light_map` is light that arrives. It replaces ambient light and the soft light of the environment. Reflections stay.
- Other lights are added, unless `baked`. Then a surface with a light map gets only shine from them. Others are lit as usual.
- `light_map_intensity` is the light that white stands for, in the units of lights. Its default is π, which shows a surface in its own colour.
- `BufferGeometry::light_uvs` places it, because the faces of a box share their `uvs` but not their light.
- Materials with a light map use their own entry points in the shader. Others get no extra coordinates or lookups.
- rust3d does not make light maps yet.

## Consequences

- On an Apple M1 Pro at 1920 x 1080, eight walls behind each other that fill the view take 0.52 ms with ambient light, 0.53 ms with a light map, and
  1.05 ms with ambient light and a sun with shadows.
- Images have 8 bits, so very bright and very dark light in one map shows steps.
- Relief from a normal map does not change the light of a light map, because that has no direction.
- What moves does not darken a light map, also if its light is live elsewhere.
- glTF has no standard for light maps, so they are not read from it.
