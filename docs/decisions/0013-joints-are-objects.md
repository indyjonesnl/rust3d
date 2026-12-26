# 13. Joints are ordinary objects, and the GPU bends meshes

2026-12-26. Accepted.

## Context

Characters in glTF have a skeleton of nodes, and vertices that follow up to four of them. Picking, reports and
bounds have to agree with what is drawn, and phones have only WebGL 2, which has no storage buffers.

## Alternatives

- **A `Skeleton` type of its own.** Joints would need a hierarchy, transforms, names and animation, which objects have.
- **Bending on the CPU** and uploading all vertices for every frame. One implementation for drawing and picking, but
  models of tens of thousands of vertices would cost milliseconds each, most of all on phones.
- **Matrices in a uniform buffer.** Limits a mesh to about 340 joints, and needs another dynamic offset.

## Decision

- `Mesh::joints` lists objects of the scene and a matrix for each. Animations move them like any object, and attaching a
  hat to a head is `add_child`.
- As in glTF, the mesh's own transform is ignored. Moving a character means moving the group around it and its skeleton.
- The vertex shader reads the matrices of all joints in the frame from one floating point texture.
- The CPU does the same sums for rays, `Scene::bounds` and reports. A test compares rays with the picture.
- Shadows and sorting use a quick box from one box for each joint, which is never too small.

## Consequences

- Meshes without joints use the same shader as before.
- `ObjectId`s inside meshes must be translated when a scene is copied. `Scene::add_scene` does; moving a `Mesh` to another scene by
  hand leaves its joints behind.
- Picking bends every vertex of a character that the ray may hit. That is fine for clicks, not for thousands of rays.
- The mesh loses some volume at strongly bent joints, as everywhere with this method.
