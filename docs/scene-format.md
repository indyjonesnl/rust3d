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
| `environment` | none | Light from all around; see below |
| `fog` | none | Hides what is far away; see below |
| `tone_mapping` | `"none"` | `"neutral"` compresses highlights instead of cutting them off at white. `"film"` has more contrast and turns bright colours white. `basic` materials and the background do not change |
| `look` | none | What a camera does to the picture; see below |
| `lens` | none | Blurs what is out of focus; see below |
| `occlusion_radius` | 0.5 | How near things must be to keep light from all around away from each other, as in corners. Only with `--quality high`; 0 turns it off |
| `objects` | `[]` | |

## Fog

`{ "color": "#a8e0f7", "near": 20, "far": 80 }`; all three are **required**. Up to `near` metres in front of the camera there is none, from `far` on
there is nothing else, and in between it sets in and ends smoothly, as three.js's `Fog` does. It does not cover the background, so give both the same colour.
Materials with `"fog": false` stay clear. Leave it on for glass: in front of things that fade away, windows that stay clear look like dark panes.

With `"scatter": 0.05`, `point` and `spot` lights light up the fog itself: lamps glow, headlights get beams, and what blocks a light with `cast_shadow` leaves
a dark shaft. It is the part of the light that each metre of fog sends elsewhere, 0 by default; 0.01 is a haze and 0.1 is thick. This fog is equally thick everywhere, whatever
`near` is. `--quality fast` leaves it out. Example: [examples/scenes/fog.json](../examples/scenes/fog.json).

## Look

| Field | Default | |
| --- | --- | --- |
| `exposure` | 1 | Multiplies light, before tone mapping. `basic` materials and the background do not change |
| `bloom` | 0 | How much bright things glow; try 0.05. Lamps need an `emissive_intensity` of 5 or more to stand out |
| `vignette` | 0 | How much darker the corners are, up to 1 |
| `grain` | 0 | How much pixels differ at random, up to 1; film has about 0.01 |

`--quality fast` leaves out all but `exposure`. [examples/scenes/neon.json](../examples/scenes/neon.json) uses all of them.

## Lens

`{ "focus": 3, "aperture": 0.02 }`; both are **required**. What is `focus` metres in front of the camera is sharp, and things blur more the
farther they are from that. `aperture` is how wide the opening is that light comes in through, in metres: about 0.003 for a phone, 0.03 to 0.06 for a
portrait lens, and more for a strong effect in large scenes. Only `perspective` cameras have one, and `--quality fast` leaves it out.

`render` is quick about it and blurs at most 5% of the picture's height. `render --photo 200` averages 200 pictures instead, each through another point
of the lens. That is slow but right, and smooths the grain of soft shadows too; add `--samples 1` to make it faster. Example:
[examples/scenes/lens.json](../examples/scenes/lens.json).

## Environment

What shiny surfaces reflect, and soft light for all others. **Metal looks nearly black without one.** It is not
visible behind the objects, and casts no shadows. It can replace an `ambient` light.

| `type` | Fields |
| --- | --- |
| `studio` | None: a grey room with lamps above, at the front left and at the right. For single objects |
| `sky` | `sky`, `horizon` and `ground`: colours (**required**). For scenes outdoors |

Both have `intensity` (1). Objects do not reflect each other. From Rust, `Environment::from_fn` makes any other.

## Camera

Both types have `position` (**required**), `look_at` (`[0, 0, 0]`), `near` (0.1) and `far` (1000).
The aspect ratio comes from the output size.

| `type` | Fields |
| --- | --- |
| `perspective` | `fov`: vertical field of view (50) |
| `orthographic` | `height`: visible height in metres (**required**) |

## Objects

An object with `mesh` is a mesh, with `light` a light, with `model` a glTF model, and with none of these a group.

| Field | Default | |
| --- | --- | --- |
| `name` | `""` | Used in reports |
| `position` | `[0, 0, 0]` | Relative to the parent |
| `rotation` | `[0, 0, 0]` | Euler angles, as in three.js's XYZ order |
| `scale` | `[1, 1, 1]` | |
| `look_at` | none | Aims local -Z at a point in the parent's space; replaces `rotation` |
| `visible` | `true` | Also hides children |
| `mesh` | none | `geometry` (**required**), `material`, `cast_shadow` (`true`): whether it blocks light that casts shadows, and `tint` (`"#ffffff"`): a colour for the parts that a `tint_mask` marks. `clip_planes` cuts parts off; see [below](#clip-planes) |
| `light` | none | |
| `model` | none | Path of a `.glb` or `.gltf` file; see [Models](#models). Not together with `mesh` or `light` |
| `play` | the first | Name of the model's animation to play; see [Models](#models) |
| `animation` | none | How the object moves; see [Animation](#animation) |
| `children` | `[]` | Objects that move with this one |

### Animation

```json
{ "times": [0, 1, 2], "position": [[0, 0, 0], [0, 1, 0], [0, 0, 0]], "interpolation": "smooth" }
{ "times": [0, 10], "rotation": [[0, 0, 0], [0, 360, 0]] }
```

The first moves an object up and down every two seconds, the second turns one around every ten.

| Field | Default | |
| --- | --- | --- |
| `times` | **required** | Seconds, in ascending order |
| `position`, `rotation`, `scale` | none | One value for each time; at least one of these lists. They replace the object's own field, and mean the same |
| `interpolation` | `"linear"` | `"smooth"` slows down at turning points, and at the ends unless the last value equals the first; it never goes beyond the values. `"step"` jumps |
| `start` | 0 | When it starts, in seconds. Negative: it is already on its way |
| `repeat` | `true` | Otherwise it stays as it is at the end |

Rotations may go past 360 degrees, and each object repeats after its own last time. For motion that combines, such as
a gondola that stays upright on a turning wheel, animate parent and child.
[examples/scenes/fair.json](../examples/scenes/fair.json) does all of this.

`view` plays animations. The other commands show one moment: the start, or `--time SECONDS`.

### Geometry

All fields are **required** except `segments` and those marked optional. Shapes are centred on the origin, except the
last ones, whose points say where they are. Sizes, segments and orientation are as in three.js.

| `type` | Fields |
| --- | --- |
| `box` | `size`: [x, y, z] |
| `plane` | `size`: [x, y]. Faces +Z; rotate by [-90, 0, 0] for a floor |
| `sphere` | `radius`, `segments`: [around, up] (`[32, 16]`) |
| `cylinder` | `radius_top`, `radius_bottom`, `height`, `segments` (32) |
| `cone` | `radius`, `height`, `segments` (32) |
| `torus` | `radius`, `tube`, `segments`: [around tube, around ring] (`[16, 48]`) |
| `circle` | `radius`, `segments` (32), optional `arc`: [start, length] in degrees from +X. Flat, faces +Z |
| `ring` | `inner_radius`, `outer_radius`, `segments`: [around, across] (`[32, 1]`), optional `arc`. Flat, faces +Z |
| `capsule` | `radius`, `height` of the straight part, `segments`: [along each end, around] (`[4, 8]`) |
| `octahedron`, `icosahedron` | `radius`, optional `detail` (0): extra corners along each edge, towards a sphere |
| `lathe` | `points`: [[distance from the Y axis, height], ...] from bottom to top, `segments` (12), optional `arc` in degrees from +Z. Give a point twice for a sharp edge |
| `shape` | `points`: [[x, y], ...], optional `holes`: a list of such lists. Flat, faces +Z |
| `extrude` | As `shape`, and `depth` along +Z; optional `steps` (1) and `bevel`: `{ "thickness": 0.1, "size": 0.1, "segments": 3 }`, which is added around the shape |
| `buffer` | `positions`: [[x, y, z], ...]; optional `indices`, `normals`, `uvs`, `light_uvs`, `colors`: a colour for each vertex, multiplied with that of the material, and `tint_mask`: how much of the `tint` of the `mesh` each vertex takes, from 0 to 1 |

### Clip planes

`"clip_planes": [{ "normal": [0, -1, 0], "constant": 1.5 }]` in a `mesh` leaves only what is below a height of 1.5: where
`normal` · point + `constant` is 0 or more. Up to four planes, all in the coordinates of the world, whatever the object's own place. What is cut off casts no
shadow. The cut is open, so the inside shows if the material is `double_sided`.

### Material

| Field | Default | `standard` | `basic` |
| --- | --- | --- | --- |
| `color` | `"#ffffff"` | yes | yes |
| `color_map` | none | yes | yes |
| `opacity` | 1 | yes | yes |
| `alpha_mode` | `"blend"` | yes | yes |
| `wireframe` | `false` | yes | yes |
| `double_sided` | `false` | yes | yes |
| `fog` | `true` | yes | yes |
| `depth_write` | `true` if opaque | yes | yes | Whether it hides what is drawn behind it later |
| `roughness` | 1 | yes | |
| `metalness` | 0, or 1 with `metallic_roughness_map` | yes | |
| `metallic_roughness_map` | none | yes | |
| `normal_map` | none | yes | |
| `normal_scale` | 1 | yes | |
| `occlusion_map` | none | yes | |
| `emissive` | `"#000000"`, or white with `emissive_map` | yes | |
| `emissive_map` | none | yes | |
| `emissive_intensity` | 1 | yes | Multiplies `emissive`, for lamps brighter than white |
| `light_map` | none | yes | |
| `light_map_intensity` | 3.14 | yes | |
| `height_map` | none | yes | |
| `relief` | 0.02 | yes | |

`type` (**required**) is `standard` or `basic`; `basic` ignores lights. Without a material, a mesh is matte white.

`alpha_mode` tells what transparent pixels and `opacity` mean: `"blend"` shows what is behind, `{ "cutoff": 0.5 }`
leaves out pixels that are less opaque than that, `"opaque"` ignores transparency, and `"add"` adds the colour to what is behind it, for
glows and beams of light. Use a cutoff for leaves and
fences: unlike blended ones they cast shadows and never overlap wrongly.

#### Textures

`color_map` puts an image on the surface, multiplied with `color`. It is either an image file or a few pixels written out,
which is handy for checkers and stripes:

```json
{ "image": "textures/bricks.png", "repeat": [4, 1.5] }
{ "pixels": [["#ffffff", "#333333"], ["#333333", "#ffffff"]], "filter": "nearest", "repeat": [8, 8] }
```

| Field | Default | |
| --- | --- | --- |
| `image` | | PNG or JPEG, relative to the scene file (to the current directory if the scene comes from standard input) |
| `pixels` | | Rows of colours, from the top. Give this or `image` |
| `repeat` | `[1, 1]` | How often the image fits across and up, from the bottom left. Negative mirrors |
| `filter` | `"linear"` | `"nearest"` shows sharp squares up close |
| `wrap` | `"repeat"` | `"clamp"` stretches the edges instead; use it for a picture that should not blend into its opposite edge. `"mirror"` flips every other copy |

Boxes show the whole image on each face; spheres, cylinders and tori wrap it around. A `buffer` needs `uvs`, with
`[0, 0]` at the bottom left. Images with transparent pixels are blended unless `alpha_mode` says otherwise, and blended meshes cast no shadow.
[examples/scenes/textures.json](../examples/scenes/textures.json) shows all of this.

The other maps are written the same way, and follow glTF:

| Map | What its pixels mean |
| --- | --- |
| `metallic_roughness_map` | Green is roughness, blue is metalness; multiplied with those fields |
| `normal_map` | Which way the surface faces, for relief: red is right, green is up, blue is outwards. `normal_scale` exaggerates it |
| `occlusion_map` | Red darkens ambient light in corners |
| `emissive_map` | Light the surface gives off, multiplied with `emissive` |
| `light_map` | Light that falls on the surface; see below |
| `height_map` | Red is the height of the surface: white is where the geometry is, black is `relief` below it; see below |

#### Relief

With a `height_map`, near parts of a surface hide others and cast shadows on them, from every light: bricks on the mortar between them,
for example. `relief` is its depth in metres. Add a `normal_map` made from the same heights for fine detail; without one, the light on slopes
follows from the heights. Outlines stay those of the geometry. `--quality fast` draws the surface flat.
[make-bricks.py](../scripts/make-bricks.py) makes such maps, and
[examples/scenes/streetlamp.json](../examples/scenes/streetlamp.json) shows them.

#### Light maps

A `light_map` holds light that another program worked out beforehand, with soft shadows and light that bounces. It costs
hardly any time to draw, also on phones, but is only right as long as lights and objects stay where they are. rust3d does not make
them; Blender can ("bake"), and [make-room.py](../scripts/make-room.py) shows how it works.
[examples/scenes/room.json](../examples/scenes/room.json) has no other light, but for one glint.

- The image shows the light, not the colour of the surface: that stays in `color` and `color_map`. Its white stands for
  `light_map_intensity`, in the units of lights. The default shows a surface in its own colour. Use more for light that is
  brighter than that, and make the image darker by as much.
- It replaces `ambient` light and the soft light of the `environment`, which still gives reflections. Other lights are added.
  Give those that are in the map already `"baked": true`: they then add only shine, and still light objects without a light map.
- Parts of a surface that share a place in `uvs`, such as the faces of a `box`, need a place of their own here.
  Use a `buffer` with `light_uvs`. Without those, `uvs` count.
- Objects that move do not darken a light map.

### Models

`"model": "duck.glb"` places a glTF 2.0 file, relative to the scene file, below the object. Its nodes keep their names,
so `inspect` lists them as `duck/beak`. Repeating a model is cheap, because copies share vertices and images.
[examples/scenes/models.json](../examples/scenes/models.json) shows one model three times, and
[park.json](../examples/scenes/park.json) has figures that walk and wave.

If the model has animations, the first plays, and so do those after it that move other parts. `"play": "Run"` chooses another
by name; `inspect` lists them.

Supported are meshes made of triangles, vertex colours, all material maps above, transparency, directional lights, point lights and spotlights, animated nodes, skeletons, and the
extensions for unlit materials, stronger emission, moved textures and compact vertices.

**Not supported**, with a warning: morph targets (faces keep their original expression), more than four joints for a vertex, the opacity of vertex
colours, points and lines, occlusion strength, maps of one material that are placed differently, and other
extensions. Cameras are skipped silently. Files compressed with Draco, meshopt or KTX2 are refused.

### Light

`type` is `ambient`, `hemisphere` (from the sky and the ground), `directional` (shines along local -Z; aim it with `look_at`), `point` or `spot` (a cone along local -Z). All have
`intensity` (**required**) and `color` (`"#ffffff"`). As in three.js, an ambient intensity of about 3.14
shows surfaces in their own colour.

A `hemisphere` light has `color` for the light from above and `ground_color` (`"#ffffff"`) for the light from below; surfaces get a mix of
these that follows from which way they face. Above is the object's own +Y. Like ambient light, it casts no shadows and does not reach surfaces with a light map.

`directional`, `point` and `spot` lights can have `baked` (`false`): their light is in the [light maps](#light-maps) already.

A `directional` light can also have `cast_shadow` (`false`). Only one of these in a scene can. Opaque meshes then
block it; transparent and wireframe ones do not. The shadow map covers everything opaque, so a very large floor
makes shadows coarser; give it `"cast_shadow": false` in its `mesh`.

For large scenes, `"shadow_area": { "center": [0, 0, 0], "half_size": 20 }` keeps shadows sharp: there are shadows only in that
square, seen from the light, and the shadow map covers no more than that.

Its `angular_size` (`0.53`, like the sun) is how wide the light looks from the scene, in degrees up to 90. With `--quality high`, shadows get
blurrier with distance from what casts them, the more so the wider the light: try 10 for a lamp. Other qualities ignore it.

A `point` light can have `cast_shadow` (`false`) too, and up to four in a scene can. Give the glass or shade around it `"cast_shadow": false` in its `mesh`, or no light
gets out. Its `radius` (`0.05`) is the size of the bulb in metres: with `--quality high`, a larger one makes blurrier shadows. What is nearer to the light than that casts none.

A `spot` light has all that a `point` light has. Its `angle` (`60`) goes from the middle of the cone to its edge, in degrees up to 90, and `penumbra` (`0`) is how much of
the cone fades towards the edge, up to 1. `point` and `spot` lights with shadows count together: four in a scene. Put a lamp just outside of what holds it: a headlight behind a bumper is in its shadow.

## The command

| Command | Prints | Exit status 1 if |
| --- | --- | --- |
| `validate SCENE` | `valid` and every problem with its path, including unreadable images and models | invalid |
| `render SCENE -o PNG` | driver and quality used, and warnings | it failed |
| `inspect SCENE` | the report below | the scene is invalid |
| `pick SCENE X Y` | the meshes at a pixel, nearest first: `object` (its path), `distance`, `point`, `normal` and `uv`. `hits` is empty if there are none | the scene is invalid, or the pixel is outside the picture |
| `diff A B` | how many pixels differ and by how much | they differ more than allowed |
| `view SCENE` | nothing until its window closes; reloads when the file, or an image or model it mentions, changes | it failed to start |
| `gallery DIR -o DIR` | what became of each scene, and writes `index.html` | with `--expected DIR`, a picture is not as approved; always, a scene failed |
| `adapters` | graphics drivers | there are none |

`SCENE` may also be a `.glb` or `.gltf` file, which is then shown by itself, with a camera that fits it and, if it
has no lights, a lamp and the `studio` environment. `-` reads a scene from standard input. Use the same `--width` and `--height` for `render`, `inspect` and `pick`:
they determine the aspect ratio. Use the same `--time` too, if the scene moves.

`render` and `view` take `--quality`: `fast`, `standard` or `high`. Quality is not part of a scene, because it depends on the
machine that draws. `high` keeps textures sharp at shallow angles, and makes shadows finer and softer with distance. `fast` leaves out bloom, vignette, grain and the light of lamps in fog.

### Reports

`inspect` gives totals, world bounds, the camera's direction, and for each object its `path`
(`"table/ball"`; unnamed objects are `#0`, `#1`, ... among their siblings), local and world position, and for
meshes `screen`: the rectangle its bounding box covers, as fractions of the image from the top left, or
`null` if out of view. Other objects may still be in front of it. A mesh with a skeleton has a number of `joints`, and is where
those put it; its own position says nothing. Objects are described as they are at `--time`.
If anything moves, `animations` lists each animation's `name`, `duration`, `start`, whether it is `playing` and whether it
`repeat`s, and the paths of the `objects` it moves.

| Warning | Meaning |
| --- | --- |
| `nothing-visible` | There are no visible meshes |
| `out-of-view` | A mesh is entirely outside the picture |
| `cut-off` | The clip planes of a mesh leave nothing of it |
| `in-fog` | A mesh is so far away that fog hides all of it |
| `no-light` | `standard` materials without any light or environment are black |
| `no-tint-mask` | A mesh has a `tint`, but its geometry marks no parts for it |
| `no-uvs` | A textured mesh has no texture coordinates, so it shows a single colour |
| `model` | A model contains something that is not shown as intended |
| `zero-scale` | An object has no size |
| `quality` | Only from `render`: the driver cannot do all of the `--quality` that was asked for |
| `not-finite` | A transform contains NaN or infinity (only possible from Rust) |
