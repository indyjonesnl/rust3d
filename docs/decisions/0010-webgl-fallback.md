# 10. WebGL 2 where browsers lack WebGPU

Status: accepted, 2026-12-26. Replaces "WebGPU only" in [ADR 9](0009-browsers-through-winit.md).

## Context

The first phone that opened the published scenes page had no WebGPU. People open shared links on phones.

## Alternatives

- **WebGPU only**, with a message that explains it: nothing to maintain, but the page is useless to those visitors.
- **Two downloads**, and a script that picks one: smaller for browsers with WebGPU, more to build and test.
- **wgpu's WebGL backend in the same program**, used if there is no WebGPU adapter.

## Decision

The last one. Shaders and renderer stay the same.

## Reasons

- It took no changes to the shaders, and only lower limits in the renderer.
- Chrome can run WebGL on the CPU and show it in screenshots, so CI can compare what a browser draws with the approved pictures. It could not with WebGPU.

## Consequences

- The download grew from about 0.9 to 1.6 MB compressed, because WebGL needs wgpu's own validation and shader translation. `scripts/web.sh` now builds for size.
- What the renderer uses must exist in WebGL 2: no storage buffers and no compute shaders, unless there is another way for WebGL.
