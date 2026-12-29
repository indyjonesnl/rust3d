# 19. Relief is found in the shader, and shades itself from every light

2026-12-29. Accepted.

## Context

A normal map tilts light but has no depth: bricks look painted on, hide nothing and cast no shadows on the mortar. The shadow
map cannot help. It knows only the geometry, is too coarse for a few millimetres, and serves one directional light, not a lamp.

## Alternatives

- **Real triangles** from the height map. Right in every way, also at outlines, but a wall takes millions of them.
- **Parallax mapping** with one lookup. Cheap, but it swims at shallow angles and casts no shadows.
- **Shadows worked out beforehand** for each direction. Fast to draw, but needs another tool and more textures.

## Decision

- `StandardMaterial::height_map` and `relief`, its depth in units of the scene. White is at the geometry, black below it, so
  relief never sticks out of the shape that bounds and picking know.
- The shader follows the line of sight down to where it hits (parallax occlusion mapping; Tatarchuk, 2006), and from there the
  way to each light. That works for point lights too.
- How texture coordinates run across the surface follows from neighbouring pixels, as for normal maps, so geometry needs no tangents.
- Without a normal map, the normal follows from the heights.
- `Quality::relief_samples` is 0 in `FAST`, 32 in `STANDARD` and 64 in `HIGH`. `STANDARD` has it on because no scene had a height map before.
- It is a variant of the pipeline, so other materials do not pay.

## Consequences

- Measured on an Apple M1 Pro at 1920 x 1080, with relief on nearly every pixel (`streetlamp`), in ms per frame: `STANDARD` 5.1, and 1.4
  without relief; `HIGH` 11.7, and 4.8 without. The time grows with the number of lights.
- Outlines stay straight, and other objects meet the geometry, not the relief.
- Shadows of other objects fall on relief as if it were flat.
- glTF has no height maps, so models from files do not have them.
