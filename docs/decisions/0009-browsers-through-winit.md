# 9. Browsers run the same programs, through winit and WebGPU

Status: accepted, 2026-12-26

## Context

Interactive scenes on a web page need no installation. Browsers do not let programs block, and starting WebGPU takes time.

## Alternatives

- **A separate API for pages**, with its own animation loop and mouse handling: small, but programs would have to be written twice.
- **winit in the browser too**: `window::run` keeps its meaning. More code to download.
- **Make everything asynchronous**: one API everywhere, at the cost of an async runtime in every native program.
- **WebGL as a fallback**: reaches old browsers. wgpu's version lacks features, and is a second path to test.

## Decision

`window::run` works in browsers through winit. The renderer starts asynchronously inside; native programs keep blocking functions, and those do not exist in browsers. WebGPU only.

## Reasons

- An example that runs unchanged in both places is the simplest thing to explain.
- What would hang or panic in a browser does not compile for it.

## Consequences

- `run` has two signatures: in browsers what it is given must be `'static`.
- The scenes page is about 3 MB before compression, of which the scenes themselves are 0.2 MB.
- Reading pictures back needs an asynchronous version before `snapshot` can work there.
