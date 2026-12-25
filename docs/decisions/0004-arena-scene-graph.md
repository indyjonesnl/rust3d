# 4. The scene owns its objects; ids refer to them

Status: accepted, 2026-12-25

## Context

three.js objects refer to each other freely. Rust needs an answer to who owns an object and who may change it.

## Alternatives

- **`Rc<RefCell<Object>>`**: closest to three.js; borrow errors at run time, leaks through cycles, not `Send`.
- **An ECS**: excluded by the brief as a requirement for users.
- **Nested ownership**: simple, but there is no way to keep hold of a child.
- **An arena with generational ids.**

## Decision

`Scene` owns all objects. `add` returns a small, copyable `ObjectId`. `scene[id]` gives access, and panics for removed objects as indexing does; `get` returns an `Option`. Geometry is immutable and shared by reference counting; materials are plain values.

## Reasons

- One owner, ordinary borrowing, no run-time borrow errors. `Scene` is `Send`.
- Ids of removed objects are recognised instead of silently meaning another object.
- World matrices are computed during traversal, so they cannot be out of date. This costs a multiplication per object per frame, which is cheap next to a draw call.

## Consequences

- `scene[cube].transform` instead of `cube.position`.
- Changing vertices means making a new `Geometry`. A dynamic kind can be added when needed.
- Changing one material for many meshes means changing each mesh.
