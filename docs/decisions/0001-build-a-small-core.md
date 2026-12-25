# 1. Build a small core instead of joining a port

Status: accepted, 2026-12-25

## Context

Two active Rust projects already port three.js (threers and three-rs), and several engines and renderers exist. See [RESEARCH.md](../RESEARCH.md).

## Alternatives

- **Contribute to three-rs**: faithful, well tested; but fidelity to three.js, including shared mutable nodes, is its purpose.
- **Contribute to threers**: covers nearly everything; its size is the opposite of what we want.
- **Extend three-d**: mature; built on OpenGL and without a scene graph, so we would replace its foundation.
- **Start a new project.**

## Decision

Start a new, deliberately small project. Send improvements that are useful to others upstream instead of keeping them here.

## Reasons

The gap is not features. It is a library that one person can understand, with ordinary Rust ownership, for which rendering on a machine without GPU or display, checking a scene and inspecting it are main purposes.

## Consequences

- We will have fewer features than the ports for a long time, and should say so and recommend them where they fit.
- If the ports gain what is described here, this project should be reconsidered.
