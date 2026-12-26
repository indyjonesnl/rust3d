# 8. glTF models, in a crate for files

Status: accepted, 2026-12-26. Replaces what [ADR 7](0007-textures.md) says about `Image` and about blending.

## Context

People have models, mostly as glTF. Loading them needs JPEG, more material maps and a parser. ADR 5 says to add a crate when dependencies differ.

## Alternatives

- **The `gltf` crate with its importer**: least code, but it brings the `image` crate with all its formats, and its reader of vertices panics or misreads damaged and quantized files.
- **The `gltf` crate for the structure only**, with our own reader of vertices.
- **Our own parser**: no dependency, and several hundred lines of definitions to maintain.
- **Tangents**: compute them as MikkTSpace does, store them per vertex, or derive them in the shader.

## Decision

- `rust3d-assets` reads files: `Image` (moved from `rust3d-render`), and `Gltf` behind a feature.
- The `gltf` crate provides the structure. Everything that reads binary data is ours and checks bounds. Three mistakes in files that make the library panic are looked for first.
- A model becomes an ordinary `Scene`, which `Scene::add_scene` copies into another. There is no second kind of scene graph and no asset manager.
- What is not supported is listed in `warnings` instead of being dropped silently, and required extensions that are missing are errors.
- Placement of textures is applied to texture coordinates while loading. A mesh has one set of these.
- Tangents are derived in the shader.
- `AlphaMode` chooses between blending (still the default), a cutoff and opaque.

## Reasons

- Untrusted files must not crash a program. A test damages a file in 20,000 ways.
- A loaded model can be inspected and changed like anything else.
- Deriving tangents costs no memory and no preparation, and works for our own shapes too.

## Consequences

- Normal maps can differ slightly from tools that use MikkTSpace tangents, at the seams of a model.
- Materials whose maps use different texture coordinates look wrong, with a warning. This is rare outside test files.
- Animation needs more than a `Scene`; `Gltf` can grow a field for it.
