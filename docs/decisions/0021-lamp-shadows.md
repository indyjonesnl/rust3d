# 21. Shadows from point lights, in one texture for all directions

2026-12-29. Accepted.

## Context

Only one directional light could cast shadows, so lamps shone through whatever stood around them. Point lights shine in all
directions, which one ordinary shadow map cannot cover.

## Alternatives

- **Cube maps**, as in three.js. The hardware picks the side, but WebGL 2 has no arrays of them, so each lamp would need its own
  binding, twice, and there are only 16. three.js has the same trouble.
- **Two paraboloids** per lamp. A third of the drawing, but straight edges bend unless meshes have many triangles.
- **Rays.** WebGL has none.

## Decision

- One depth texture has a row for each lamp and six squares in it, for x, -x, y, -y, z and -z. The shader picks the square. That works
  everywhere, and needs two bindings however many lamps there are.
- Samples are directions from the lamp, each with its own square, so there are no seams. A border of two texels in each
  square keeps neighbours from mixing.
- As with directional lights: 3 x 3 lookups, or percentage-closer soft shadows with `Quality::shadow_samples` ([ADR 17](0017-soft-shadows.md)).
  Samples follow the plane of the surface. The search for casters is densest near the middle, and ignores those that are not between
  the surface and any part of the bulb.
- `PointLight::cast_shadow` is off by default, so scenes look and cost what they did. `PointLight::radius` is the size of the bulb in metres,
  unlike `DirectionalLight::angular_size`: a lamp looks smaller from afar. What is nearer than that casts no shadow.
- `Mesh::cast_shadow(false)` lets light out of the glass around a bulb. It also helps with very large floors.
- The map is drawn from very slightly beside the lamp (a hundred-thousandth of its reach). A corner exactly level with the lamp is at infinity
  for four of the directions, and SwiftShader, which Chrome uses without a GPU, leaves out such triangles. The centre of a roof above a
  bulb is such a corner.
- At most four lamps. A fifth is an error, not a lamp without shadows. `Quality::lamp_shadow_size` is 256, 512 or 1024.
- Shadows of other objects now follow relief: the lookup is where light on its way to the hit passes the geometry. This holds for
  directional lights too.

## Consequences

- Measured on an Apple M1 Pro at 1920 x 1080 with `streetlamp`, in ms per frame:

  | Lamps with shadows | `FAST` | `STANDARD` | `HIGH` |
  | --- | --- | --- | --- |
  | none | 0.8 | 4.9 | 10.7 |
  | one | 1.8 | 6.1 | 18.7 |
  | four | 4.8 | 13.4 | 50.7 |

  With four, three more lamps shine on the relief, which costs too.
- Soft shadows of several lamps are for pictures more than for games. `shadow_samples: 0` with the rest of `HIGH` avoids most of that.
- Each lamp draws what casts shadows up to six times. Groups of equal meshes that are not in a direction are skipped there.
- A lamp takes 1.5 MB, 6 MB or 25 MB of graphics memory.
- Things right in front of a large bulb should have even blurrier shadows than they get.
