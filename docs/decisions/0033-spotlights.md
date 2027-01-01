# 33. Spotlights are lamps with a cone

2027-01-01. Accepted.

## Context

Headlights in the `fog` scene were one point light between the lamps, without shadows: one pool of light for two lamps, which also
shone through the car in front. glTF files have spotlights too, and the importer left them out.

## Alternatives

- **A shadow map of their own**, fitted to the cone, as in three.js. Sharper for narrow cones, but WebGL 2 has no arrays of comparison
  textures to spare, and the shader would need a third way to look up shadows.
- **Textures as the shape of the light**, which three.js also has. Can come later.

## Decision

- `SpotLight` is a point light times a cone. It has `angle`, from the middle to the edge, and `penumbra`, as in three.js, but in degrees like
  everything else here. It shines along local -Z, as directional lights and glTF's do.
- Every light in the shader has a `cone`: a product with the direction gives how bright it is. For other lights that is always 1, so there
  is no branch.
- It casts shadows with a row in the map of point lights ([ADR 21](0021-lamp-shadows.md)), and counts as one of its four. Only
  directions that the cone reaches are drawn, usually one to three of the six.
- From glTF, the inner and outer angles become `angle` and `penumbra`. The edge fades a little differently than the extension suggests.

## Consequences

- The older scenes are bit for bit the same at all three qualities.
- Narrow cones use only part of their square in the shadow map, so their shadows are no sharper than those of a point light.
- Spotlights light up fog too, since [ADR 34](0034-lit-fog.md).
