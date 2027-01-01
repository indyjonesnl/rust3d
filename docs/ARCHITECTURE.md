# Architecture

```text
 your program          rust3d-cli (`rust3d`)
        \                 /
         rust3d                 prelude, one error type, optional window loop
        /       \
 rust3d-assets  rust3d-render   files  |  how a scene becomes pixels
        |      /    |    \
        |     / rust3d-overlay  what is drawn flat: shapes, images, text
        \    /   /  |
       rust3d-core  |           what a scene is
                    |
                  wgpu
                    |
 Vulkan driver (GPU, lavapipe, VROOOM) | Metal | Direct3D 12
```

## Crates

| Crate | Responsibility | Must not |
| --- | --- | --- |
| `rust3d-core` | Scene graph, geometry, materials, lights, cameras, orbit arithmetic, colours. With `json`: scene files and reports | Know about GPUs, windows or files |
| `rust3d-assets` | Images: PNG, JPEG, comparison. With `gltf`: models. With `json`: loading what scene files mention | Draw |
| `rust3d-overlay` | Lists of flat things in pixels; fonts and the layout of text | Know about GPUs |
| `rust3d-render` | Selecting a driver, drawing a `Scene` with a `Camera`, and an `Overlay`, reading pixels | Change the scene |
| `rust3d` | What applications depend on: re-exports, `Error`, `window::run`, `snapshot` | Contain logic of its own beyond combining the others |
| `rust3d-cli` | The `rust3d` command | Do anything the libraries cannot |

Geometry, materials and cameras are modules, not crates: nobody needs one without the
others yet. See [ADR 5](decisions/0005-four-crates.md) and, for assets, [ADR 8](decisions/0008-gltf-and-assets.md).

## The scene

A `Scene` owns its objects in a slot array. `add` returns an `ObjectId` (index and
generation) that is never reused. An `Object3D` is a name, a transform, a visibility
flag and a kind: group, mesh or light. `Scene::traverse` yields every object with its
world matrix; matrices are computed on the way, so nothing can be stale and there is no
`updateMatrixWorld`.

`Geometry` is an immutable, reference-counted handle: cloning shares vertices.
Materials are small values stored in each mesh. `Texture` is a shared handle like `Geometry`; see
[ADR 7](decisions/0007-textures.md).

A mesh with a skeleton lists its `joints`: other objects in the scene. Its vertices follow those, up to four each, and its own
transform is ignored. Copying a scene ties the copies to their own skeletons.

`Scene::animations` holds movements: for each object, curves for position, rotation or scale. `Scene::animate(time)` sets the
transforms to what they are at that time. It depends on nothing else, so any moment can be drawn or tested directly; see
[ADR 12](decisions/0012-animation-as-a-function-of-time.md).

Conventions are those of three.js: right-handed, +Y up, cameras and directional lights
face local -Z, counter-clockwise front faces, XYZ Euler angles. Colours are written in
sRGB and stored linear. Light intensities have three.js's meaning.

## A frame

`Renderer::render(&scene, &camera)`:

1. **Collect.** Walk the scene once. Pack lights and per-object data into float arrays and
   list the draws. Meshes that share geometry, textures and pipeline are drawn together, up to 64 at a time; those out of
   view are skipped, except for their shadows ([ADR 14](decisions/0014-equal-meshes-are-drawn-together.md)). Opaque
   ones come first, then transparent ones from back to front. Bad input
   (non-finite matrices, too many lights) is an error here, before the GPU is involved.
2. **Upload.** Write uniforms, and the matrices of all joints into one texture, which works in WebGL too. The vertex shader blends them. Upload geometries and textures not seen before, the latter with
   mipmaps, and build pipelines for
   new combinations of topology, blending, culling and winding.
3. **Shadows**, if a light casts them: draw the distance from the light to opaque meshes into a
   shadow map, whose size `Quality` sets, fitted to their bounds. Meshes with an alpha cutoff also look at their colour map there. There is nothing else to configure, unlike in three.js. Lookups are moved a
   little along the surface normal, and depths are biased by slope, so that surfaces do not shadow themselves. Soft shadows are a variant of the pipeline ([ADR 17](decisions/0017-soft-shadows.md)).
   Point lights and spotlights share another texture, with a row of six squares for each ([ADR 21](decisions/0021-lamp-shadows.md), [ADR 33](decisions/0033-spotlights.md)). Lamps can also light up fog, in a pass right after the scene
   ([ADR 34](decisions/0034-lit-fog.md)).
4. **Occlusion**, if `Quality` asks for it and there is light from all around: draw the depth of what the camera sees, and work out from
   that how much of such light reaches each pixel, in `occlusion.rs` and `occlusion.wgsl` ([ADR 20](decisions/0020-occlusion.md)).
5. **Draw** in one render pass with 4x multisampling and a depth buffer. There is one
   shader for all materials; without a texture it samples a white pixel. Materials with more than a colour map use a
   variant of the pipeline that also samples the other maps, so simple ones do not pay for them. Those with a light map have their own entry points and one more vertex buffer ([ADR 16](decisions/0016-light-maps.md)). Normal maps need no
   tangents: the shader derives them from how texture coordinates change between pixels. Height maps are another variant ([ADR 19](decisions/0019-relief.md)). An sRGB target format encodes the output.
6. **Film**, if the scene has a look that needs it: bloom, vignette and grain, in `film.rs` and `film.wgsl`. The scene is then drawn to a
   texture first and, for bloom, its light before tone mapping to a second one ([ADR 18](decisions/0018-looks.md)). If the scene has a lens, what is out of
   focus is blurred before that, in `lens.rs` and `lens.wgsl`, which needs the same depth as occlusion. `render_photo` repeats steps 1 to 5 and averages the
   pictures, in `photo.rs` and `photo.wgsl` ([ADR 32](decisions/0032-lenses.md)).
7. **Overlay**, with `render_with_overlay`: shapes, images and text, over the finished picture. `render_overlay` does only this, after filling the
   picture with a colour. Every item is one instance for one shader, in `overlay.rs` and `overlay.wgsl`; `atlas.rs` keeps letters and small images together
   in textures ([ADR 28](decisions/0028-overlays.md), [ADR 29](decisions/0029-swash-for-text.md)). Pictures in it can show other scenes, which `render_live`
   draws beforehand with steps 1 to 5, to textures of their own ([ADR 31](decisions/0031-live-pictures.md)).
8. **Finish.** Present if there is a window. Free geometries and textures the program has dropped.
   Return any error wgpu reported; it never panics.

GPU copies of geometries and textures are found by the address of the shared allocation. Each entry holds
a `Weak`, which keeps that address from being reused while the entry exists.

Windows can go and come back while a renderer lives, as on Android; see [ADR 30](decisions/0030-windows-come-and-go.md).

`Quality` decides what a renderer spends on all this; see [ADR 15](decisions/0015-quality-belongs-to-the-renderer.md).

## Several backends

There is no `Renderer` trait. The boundary is `rust3d-core`: a scene is plain data, so a
different renderer is a different crate that reads it, and applications keep their scenes.
wgpu already covers the graphics APIs, and software rendering is a driver, not a renderer.
See [ADR 2](decisions/0002-wgpu-without-a-renderer-trait.md) and
[ADR 3](decisions/0003-software-rendering-through-vulkan-drivers.md).
