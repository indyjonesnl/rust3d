# 22. A pipeline of its own for what few meshes have

2026-12-31. Accepted.

## Context

Low-poly scenes colour their vertices, so that a house of many parts is one mesh with one material. The shader had an entry point for
each combination of joints and light maps. One more option would double those, and the next one again.

## Alternatives

- **Entry points for each combination.** Eight for the picture, then sixteen.
- **Colours for every mesh**, white if it has none. One layout, but every mesh pays for memory and for one more value between shaders.
- **A buffer with a stride of 0** for what is missing. WebGPU allows it, but in WebGL 0 means "packed", so it would read past the end.

## Decision

- Meshes that need any of these things use `vertex_extra` and `fragment_extra`, which can do everything; constants leave out joints
  and light maps. All others draw exactly what they did.
- These entry points always have all vertex buffers. What a mesh lacks comes from a small buffer that advances per instance
  instead of per vertex. One draw has at most 64 instances, so 64 entries do.
- Vertex colours are linear, in four floats, and are multiplied with the colour of the material and its texture.
- The fourth float is how much of the object's `Mesh::tint` the vertex takes: colour = vertex colour x mix(white, tint, amount), worked out per
  vertex. The tint is with the other numbers of an object, so meshes with different tints are still one draw.
- `Geometry` stays immutable, so `translated`, `merge` and the like return new ones. They are for making shapes, not for moving objects.

## Consequences

- Vertex colours take 16 bytes per vertex.
- Meshes with and without colours are different geometries anyway, so nothing is drawn in more calls than before.
- glTF import reads vertex colours. Their opacity is left out, with a warning, because the fourth float is the tint.
