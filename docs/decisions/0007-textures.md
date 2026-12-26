# 7. Textures know their pixels, not their colour space

Status: accepted, 2026-12-26

## Context

Materials need images. In three.js, forgetting `texture.colorSpace` is a classic mistake that makes everything look washed out. The scene crate must stay free of files and GPUs, and small textures should be possible without any file.

## Alternatives

- **A colour space per texture**, as in three.js and wgpu: flexible, and easy to get wrong silently.
- **The colour space follows from the material's slot**: a colour map is sRGB, a roughness or normal map is not. glTF specifies the same.
- **Decode images in `rust3d-core`**: convenient, but it would read files and depend on decoders.
- **Mipmaps made on the GPU**: faster; needs a pipeline and passes per texture, and results differ between drivers.

## Decision

- `Texture` is a shared handle to 8-bit RGBA pixels, plus `repeat`, `filter` and `wrap`. The slot decides the colour space. So far `color_map` is the only slot.
- `rust3d-render::Image`, which reads PNG, converts into a `Texture`. `SceneFile::build_with` asks its caller for images by path.
- Mipmaps are always made, on the CPU, by averaging light and weighing by opacity.
- Textures with any transparent pixel are blended. There is nothing to switch on.
- The default wrap is `Repeat`, as in glTF, so that `repeat` works by itself.

## Reasons

- What cannot be set cannot be wrong.
- CPU mipmaps are the same everywhere, which approved pictures need, and are made only once.

## Consequences

- One image can serve two slots with different colour spaces; the renderer must then keep a copy for each.
- Cut-outs such as leaves are blended: they cast no shadow and are sorted by their centres. An alpha cutoff, which glTF also has, would solve this.
- No anisotropic filtering, so textures blur at shallow angles.
- Materials own a handle and are no longer `Copy`.
