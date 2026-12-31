# 27. Shapes from outlines, without another crate

2026-12-31. Accepted.

## Context

Signs, walls with windows and roofs are outlines with thickness. Filling an outline takes splitting it into triangles, for which there are crates.

## Decision

- **Our own ear clipping**, about 150 lines. Outlines here are small and made by hand or by a program, so its quadratic time does not matter, and
  `rust3d-core` stays small. It checks that the triangles cover exactly the area of the outline, and otherwise gives an error.
- Points may run either way around, and curves are up to the caller: an `Outline` is a list of points, not three.js' `Shape` with its commands.
- Sizes, segments and orientation are those of three.js, but angles are in degrees as everywhere here, and an `ExtrudeGeometry` has
  no bevel unless asked for. three.js has one by default, which surprises more often than it helps.
- `LatheGeometry` expects points from bottom to top for a surface that faces outwards, as three.js does.

## Consequences

- Outlines that cross themselves are errors, not filled by some rule.
- Bevels move the sides outwards without looking whether they then meet, so those of narrow shapes and small holes must stay small.
