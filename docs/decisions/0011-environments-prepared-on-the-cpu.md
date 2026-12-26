# 11. Environments are prepared on the CPU

## Context

Metal only shows what it reflects, so without an environment it is nearly black. Real-time renderers blur an
environment beforehand, once for each of several roughnesses.

## Alternatives

- **Compute shaders.** Fast, but WebGL 2, which phones need ([ADR 10](0010-webgl-fallback.md)), has none.
- **Render passes on the GPU**, as three.js does. More pipelines, and drivers differ in rounding, which the approved
  pictures would show.
- **The CPU.** Slower, but simple, testable without a driver, and the same everywhere.

## Decision

The CPU. An environment is a function of direction, sampled into 512 x 256 pixels. The renderer turns it into a cube
map of 128 pixels wide with six levels of blur, and nine colours for soft light (spherical harmonics). The shader uses
three.js's formulas, including light that bounces between bumps, so white surfaces lose no light at any roughness.

Tone mapping happens in the material shader, as in three.js. It is off unless asked for, because it changes colours that
people chose. The only curve so far is Khronos' PBR Neutral, which changes them least.

## Consequences

- Making an environment for every frame is slow; changing its intensity is free.
- Mirrors are not sharper than about 0.7 degrees.
- Transparent surfaces blend after tone mapping, which is not quite right but needs no extra pass.
