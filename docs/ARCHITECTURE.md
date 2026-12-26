# Architecture

```text
 your program          rust3d-cli (`rust3d`)
        \                 /
         rust3d                 prelude, one error type, optional window loop
        /       \
 rust3d-core   rust3d-render    what a scene is  |  how it becomes pixels
                    |
                  wgpu
                    |
 Vulkan driver (GPU, lavapipe, VROOOM) | Metal | Direct3D 12
```

## Crates

| Crate | Responsibility | Must not |
| --- | --- | --- |
| `rust3d-core` | Scene graph, geometry, materials, lights, cameras, orbit arithmetic, colours. With `json`: scene files and reports | Know about GPUs, windows or files |
| `rust3d-render` | Selecting a driver, drawing a `Scene` with a `Camera`, reading pixels, PNG, image comparison | Change the scene |
| `rust3d` | What applications depend on: re-exports, `Error`, `window::run` | Contain logic of its own beyond the window loop |
| `rust3d-cli` | The `rust3d` command | Do anything the libraries cannot |

Geometry, materials and cameras are modules, not crates: nobody needs one without the
others yet. See [ADR 5](decisions/0005-four-crates.md).

## The scene

A `Scene` owns its objects in a slot array. `add` returns an `ObjectId` (index and
generation) that is never reused. An `Object3D` is a name, a transform, a visibility
flag and a kind: group, mesh or light. `Scene::traverse` yields every object with its
world matrix; matrices are computed on the way, so nothing can be stale and there is no
`updateMatrixWorld`.

`Geometry` is an immutable, reference-counted handle: cloning shares vertices.
Materials are small values stored in each mesh. `Texture` is a shared handle like `Geometry`; see
[ADR 7](decisions/0007-textures.md).

Conventions are those of three.js: right-handed, +Y up, cameras and directional lights
face local -Z, counter-clockwise front faces, XYZ Euler angles. Colours are written in
sRGB and stored linear. Light intensities have three.js's meaning.

## A frame

`Renderer::render(&scene, &camera)`:

1. **Collect.** Walk the scene once. Pack lights and per-object data into float arrays and
   list the draws: opaque in scene order, then transparent from back to front. Bad input
   (non-finite matrices, too many lights) is an error here, before the GPU is involved.
2. **Upload.** Write uniforms. Upload geometries and textures not seen before, the latter with
   mipmaps, and build pipelines for
   new combinations of topology, blending, culling and winding.
3. **Shadows**, if a light casts them: draw the distance from the light to opaque meshes into a 2048 x 2048
   shadow map, fitted to their bounds. There is nothing to configure, unlike in three.js. Lookups are moved a
   little along the surface normal, and depths are biased by slope, so that surfaces do not shadow themselves.
4. **Draw** in one render pass with 4x multisampling and a depth buffer. There is one
   shader for all materials; without a texture it samples a white pixel. An sRGB target format encodes the output.
5. **Finish.** Present if there is a window. Free geometries and textures the program has dropped.
   Return any error wgpu reported; it never panics.

GPU copies of geometries and textures are found by the address of the shared allocation. Each entry holds
a `Weak`, which keeps that address from being reused while the entry exists.

## Several backends

There is no `Renderer` trait. The boundary is `rust3d-core`: a scene is plain data, so a
different renderer is a different crate that reads it, and applications keep their scenes.
wgpu already covers the graphics APIs, and software rendering is a driver, not a renderer.
See [ADR 2](decisions/0002-wgpu-without-a-renderer-trait.md) and
[ADR 3](decisions/0003-software-rendering-through-vulkan-drivers.md).
