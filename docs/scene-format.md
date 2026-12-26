# Scene format, version 1

A scene file is one JSON object. Unknown fields are errors, so typos do not go unnoticed. Only the
fields marked **required** must be given. [examples/scenes/table.json](../examples/scenes/table.json) is a
complete example.

```json
{
  "version": 1,
  "background": "#101418",
  "camera": { "type": "perspective", "position": [2, 2, 4], "look_at": [0, 0, 0] },
  "objects": [
    {
      "name": "cube",
      "rotation": [0, 45, 0],
      "mesh": {
        "geometry": { "type": "box", "size": [1, 1, 1] },
        "material": { "type": "standard", "color": "#44aa88", "roughness": 0.5 }
      }
    },
    { "light": { "type": "ambient", "intensity": 1 } },
    { "position": [3, 5, 4], "look_at": [0, 0, 0], "light": { "type": "directional", "intensity": 3 } }
  ]
}
```

Units are metres and degrees. +Y is up. Colours are `"#rrggbb"` or `"#rgb"`.

## Top level

| Field | Default | |
| --- | --- | --- |
| `version` | **required** | `1` |
| `camera` | **required** | See below |
| `background` | `"#000000"` | |
| `objects` | `[]` | |

## Camera

Both types have `position` (**required**), `look_at` (`[0, 0, 0]`), `near` (0.1) and `far` (1000).
The aspect ratio comes from the output size.

| `type` | Fields |
| --- | --- |
| `perspective` | `fov`: vertical field of view (50) |
| `orthographic` | `height`: visible height in metres (**required**) |

## Objects

An object with `mesh` is a mesh, with `light` a light, and with neither a group.

| Field | Default | |
| --- | --- | --- |
| `name` | `""` | Used in reports |
| `position` | `[0, 0, 0]` | Relative to the parent |
| `rotation` | `[0, 0, 0]` | Euler angles, as in three.js's XYZ order |
| `scale` | `[1, 1, 1]` | |
| `look_at` | none | Aims local -Z at a point in the parent's space; replaces `rotation` |
| `visible` | `true` | Also hides children |
| `mesh` | none | `geometry` (**required**) and `material` |
| `light` | none | |
| `children` | `[]` | Objects that move with this one |

### Geometry

All fields are **required** except `segments` and those marked optional. Shapes are centred on the origin.

| `type` | Fields |
| --- | --- |
| `box` | `size`: [x, y, z] |
| `plane` | `size`: [x, y]. Faces +Z; rotate by [-90, 0, 0] for a floor |
| `sphere` | `radius`, `segments`: [around, up] (`[32, 16]`) |
| `cylinder` | `radius_top`, `radius_bottom`, `height`, `segments` (32) |
| `cone` | `radius`, `height`, `segments` (32) |
| `torus` | `radius`, `tube`, `segments`: [around tube, around ring] (`[16, 48]`) |
| `buffer` | `positions`: [[x, y, z], ...]; optional `indices`, `normals`, `uvs` |

### Material

| Field | Default | `standard` | `basic` |
| --- | --- | --- | --- |
| `color` | `"#ffffff"` | yes | yes |
| `color_map` | none | yes | yes |
| `opacity` | 1 | yes | yes |
| `wireframe` | `false` | yes | yes |
| `double_sided` | `false` | yes | yes |
| `roughness` | 1 | yes | |
| `metalness` | 0 | yes | |
| `emissive` | `"#000000"` | yes | |

`type` (**required**) is `standard` or `basic`; `basic` ignores lights. Without a material, a mesh is matte white.

#### Textures

`color_map` puts an image on the surface, multiplied with `color`. It is either a PNG file or a few pixels written out,
which is handy for checkers and stripes:

```json
{ "image": "textures/bricks.png", "repeat": [4, 1.5] }
{ "pixels": [["#ffffff", "#333333"], ["#333333", "#ffffff"]], "filter": "nearest", "repeat": [8, 8] }
```

| Field | Default | |
| --- | --- | --- |
| `image` | | PNG, relative to the scene file (to the current directory if the scene comes from standard input) |
| `pixels` | | Rows of colours, from the top. Give this or `image` |
| `repeat` | `[1, 1]` | How often the image fits across and up, from the bottom left. Negative mirrors |
| `filter` | `"linear"` | `"nearest"` shows sharp squares up close |
| `wrap` | `"repeat"` | `"clamp"` stretches the edges instead; use it for a picture that should not blend into its opposite edge |

Boxes show the whole image on each face; spheres, cylinders and tori wrap it around. A `buffer` needs `uvs`, with
`[0, 0]` at the bottom left. Images with transparent pixels are blended, and then the mesh casts no shadow.
[examples/scenes/textures.json](../examples/scenes/textures.json) shows all of this.

### Light

`type` is `ambient`, `directional` (shines along local -Z; aim it with `look_at`) or `point`. All have
`intensity` (**required**) and `color` (`"#ffffff"`). As in three.js, an ambient intensity of about 3.14
shows surfaces in their own colour.

A `directional` light can also have `cast_shadow` (`false`). Only one light in a scene can. Opaque meshes then
block it; transparent and wireframe ones do not. The shadow map covers everything opaque, so a very large floor
makes shadows coarser.

## The command

| Command | Prints | Exit status 1 if |
| --- | --- | --- |
| `validate SCENE` | `valid` and every problem with its path, including unreadable images | invalid |
| `render SCENE -o PNG` | driver used and warnings | it failed |
| `inspect SCENE` | the report below | the scene is invalid |
| `diff A B` | how many pixels differ and by how much | they differ more than allowed |
| `view SCENE` | nothing until its window closes; reloads when the file or one of its images changes | it failed to start |
| `gallery DIR -o DIR` | what became of each scene, and writes `index.html` | with `--expected DIR`, a picture is not as approved; always, a scene failed |
| `adapters` | graphics drivers | there are none |

`-` reads the scene from standard input. Use the same `--width` and `--height` for `render` and `inspect`:
they determine the aspect ratio.

### Reports

`inspect` gives totals, world bounds, the camera's direction, and for each object its `path`
(`"table/ball"`; unnamed objects are `#0`, `#1`, ... among their siblings), local and world position, and for
meshes `screen`: the rectangle its bounding box covers, as fractions of the image from the top left, or
`null` if out of view. Other objects may still be in front of it.

| Warning | Meaning |
| --- | --- |
| `nothing-visible` | There are no visible meshes |
| `out-of-view` | A mesh is entirely outside the picture |
| `no-light` | `standard` materials without any light are black |
| `no-uvs` | A textured mesh has no texture coordinates, so it shows a single colour |
| `zero-scale` | An object has no size |
| `not-finite` | A transform contains NaN or infinity (only possible from Rust) |
