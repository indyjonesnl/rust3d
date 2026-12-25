# 6. JSON for scenes and reports

Status: accepted, 2026-12-25

## Context

AI agents should be able to make, check, render and inspect scenes without compiling Rust or reading our source.

## Alternatives

- **glTF as the scene format**: standard; geometry is binary, so it is not something to write by hand.
- **three.js's JSON object format**: existing; verbose, full of UUIDs and matrices, and it would promise compatibility we do not have.
- **RON or a language of our own**: agents and tools know them less well.
- **Serialising `Scene` as it is**: would freeze internal structure and expose ids.
- **A small JSON format of our own.**

## Decision

A versioned format with a tree of objects and human units (degrees, `#rrggbb`, `look_at`). Unknown fields are errors, and value errors are all reported at once with their paths. `inspect` prints a separate report with derived facts, such as where each mesh is on screen.

## Reasons

- A misspelt field that is ignored costs an agent a whole cycle of looking and guessing.
- Screen rectangles and warnings such as "out of view" answer the usual questions about a wrong picture without needing vision.
- The file types are separate from the scene types, so either can change without the other.

## Consequences

- Each new feature must be added to the format and to its documentation.
- glTF is still wanted for importing models; it complements this.
