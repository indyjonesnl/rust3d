# 14. Equal meshes are drawn together, without asking

2026-12-26. Accepted.

## Context

Every object cost one draw call, also out of view. Ten thousand small rocks took 16 to 27 ms per frame on the GPUs
here.

## Alternatives

- **An `InstancedMesh`**, as in three.js: one object with a list of matrices. Fast, but its parts are no objects: they have no
  name, parent, material or animation, and picking and reports need special cases. People must also know that they need it.
- **Per-object data in a vertex buffer or texture**, for any number per draw. More to maintain, and what is gained over 64 per draw is small.
- **Storage buffers.** WebGL 2 has none.

## Decision

- Meshes with the same `Geometry` (the same allocation, not equal contents), textures and pipeline are drawn together. Colours and
  other numbers may differ.
- The uniform for one object became an array of 64: 16 KiB, the most that WebGL 2 guarantees. Objects are 256 bytes, so
  that a draw can start at any of them.
- Opaque meshes are grouped, in order of first appearance. Transparent ones stay sorted from back to front, and only neighbours in that order are joined.
- Boxes that are entirely outside one side of the view are not drawn. They still cast shadows, so each group has those in view first: the
  picture draws that part of it, and the shadow map all.
- Equal shapes in a scene file share one geometry.

## Consequences

- Measured at 1280 x 720 with `examples/asteroids`, 10,000 rocks, in ms per frame:

  | | Before | All in view | From inside the ring |
  | --- | --- | --- | --- |
  | NVIDIA RTX 5070 Laptop | 16 | 5.7 | 4.2 |
  | Intel, integrated | 27 | 11.5 | 8.9 |
  | lavapipe (CPU) | 215 to 300 | 180 | 85 |

- The example scenes take as long as before on GPUs. On lavapipe, some became about 5% slower and one 8% faster.
- Where two opaque surfaces are in exactly the same place, which one shows may differ from before.
- With all 10,000 out of view a frame still takes 3.3 ms: work for each object on the CPU. By elimination, about 1 ms is
  finding its group in a hash map, 0.7 ms its box in the world, and 0.25 ms walking the scene. Scenes of 100,000 objects would need more than this.
