# Changelog

## Unreleased

First working version: scene graph, primitive and custom geometry, basic and
standard materials, three kinds of light, two cameras, a wgpu renderer for memory
and windows, software rendering through Vulkan drivers, JSON scenes and the
`rust3d` command.

Then: shadows from a directional light, and `rust3d gallery`, which draws a directory of
scenes, compares them with approved pictures and writes a page.

Then: `OrbitControls`, mouse input in windows, and `rust3d view`, which shows a scene file
and follows its changes.

Then: colour textures (`color_map`) from PNG files or pixels, in Rust and JSON. Materials are
no longer `Copy`. `Image::load_png` also reads grey images.
