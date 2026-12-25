# 2. Use wgpu, without a renderer trait

Status: accepted, 2026-12-25

## Context

We need one renderer for desktop systems, later browsers, and machines without a GPU. The brief asks for several backends without rewriting scenes.

## Alternatives

- **Vulkan directly**: more control; much more code, `unsafe`, and no Apple or browser support.
- **wgpu behind a `Backend` trait of our own**: allows other renderers in theory.
- **wgpu, used directly.**

## Decision

`rust3d-render` uses wgpu directly. There is no trait. `rust3d-core` does not depend on wgpu, and that is the boundary.

## Reasons

- wgpu *is* the abstraction over graphics APIs. A second one on top would have a single implementation, and its shape would be a guess.
- Applications describe scenes with `rust3d-core` only. A different renderer can read the same `Scene`, so nothing needs rewriting.

## Consequences

- wgpu's frequent breaking releases cost maintenance, contained in one crate. wgpu types do not appear in the API, except for creating a renderer for a window.
- If a second renderer is ever written, a trait can be extracted from two real cases.
