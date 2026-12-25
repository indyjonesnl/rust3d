# 3. Render without a GPU through software Vulkan drivers

Status: accepted, 2026-12-25

## Context

Rendering must work in containers, CI and servers without a GPU, and GPU performance must not suffer for it.

## Alternatives

- **Our own CPU rasterizer**: no installation; but a second renderer that must match the first in every feature.
- **Link VROOOM as a library**: it is a driver and has no such interface.
- **A software Vulkan driver, chosen at run time.**

## Decision

Software rendering is a choice of *driver*. `AdapterPreference` and `RUST3D_ADAPTER` select one; a software driver is used by itself if there is nothing else. lavapipe is recommended, VROOOM supported.

Drivers that are not certified, such as VROOOM, are only considered when no certified one matches, and cause a warning.

wgpu's OpenGL backend is disabled.

## Reasons

- Every feature works on the CPU the day it works on the GPU, at no cost to the GPU path.
- *Tested*: all tests pass on lavapipe, VROOOM, NVIDIA and Intel, and pictures agree to within 64 of 921,600 pixels.
- OpenGL finds its drivers separately from Vulkan. With `VK_DRIVER_FILES` set to a software driver, wgpu still found the NVIDIA GPU through OpenGL, preferred it, and failed with "device lost". Being told which driver to use and using another is worse than not supporting OpenGL.

## Consequences

- A driver must be installed: one `apt install` on Debian and Ubuntu. The error says so if it is missing.
- Machines that have only OpenGL are not supported. Browsers without WebGPU would need this revisited.
- Pictures from different drivers must be compared with a tolerance.
