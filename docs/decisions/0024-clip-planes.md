# 24. Clip planes belong to objects

2026-12-31. Accepted.

## Context

Things that are built up, or cut open to look inside, need parts of a mesh to disappear along a plane.

## Decision

- **On the mesh, not on the material**, up to four, in the coordinates of the world. three.js has them on materials, but there a material is shared
  by many objects; here each mesh has its own.
- The planes are in the texture with the matrices of joints, because the 256 bytes for each object have no room for sixteen more numbers. So meshes
  with different planes are still drawn together.
- The vertex shader works out the distance to each plane, which is linear and thus right in between, and pixels with one below 0 are left out.
  Graphics APIs can clip by themselves, but WebGL cannot.
- What is cut off casts no shadow, dims no light in corners and cannot be picked. three.js leaves the shadow by default, but a shadow of something
  that is not there looks like a mistake.
- A mesh of which nothing is left is not drawn at all.

## Consequences

- The cut has no multisampling, so its edge has steps.
- The cut is open. Filling it would take a stencil buffer.
