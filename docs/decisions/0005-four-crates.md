# 5. Four crates

Status: accepted, 2026-12-25

## Context

The brief suggests nine crates and also says to create one only when needed.

## Alternatives

- One crate with features.
- The nine suggested crates.
- A split where dependencies differ.

## Decision

`rust3d-core`, `rust3d-render`, `rust3d` and `rust3d-cli`. Examples are a fifth, unpublished package.

## Reasons

Each boundary has a use today: core builds with about 10 crates in total and render with about 94, so tools that only make or check scenes stay light; the CLI has dependencies that no library user wants. Geometry, materials and cameras are used together and have the same dependencies.

## Consequences

- Controls, animation and assets begin as modules or crates when they are written, by the same test.
- Moving a module to its own crate later is possible without breaking users of `rust3d`, which re-exports everything.
