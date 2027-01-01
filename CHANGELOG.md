# Changelog

## Unreleased

First working version: scene graph, primitive and custom geometry, basic and
standard materials, three kinds of light, two cameras, a wgpu renderer for memory
and windows, software rendering through Vulkan drivers, JSON scenes and the
`rust3d` command.

Then: shadows from a directional light, and `rust3d gallery`, which draws a directory of
scenes, compares them with approved pictures and writes a page.

Then: `OrbitControls`, mouse input in windows, and `rust3d view`, which shows a scene file
and follows its changes.

Then: colour textures (`color_map`) from PNG files or pixels, in Rust and JSON. Materials are
no longer `Copy`.

Then: glTF models, in the new `rust3d-assets` crate, in JSON scenes (`model`) and in every
command. For them: roughness, metalness, normal, occlusion and emission maps, alpha cutoff,
mirrored textures, `Scene::add_scene` and `Scene::bounds`. `Image` moved to `rust3d-assets`;
`Image::load` reads PNG and JPEG and replaces `load_png`. `SceneFile::build_with` takes a
`Loader`. In reports, `maps` replaces `color_map`. Fixed: a crash with NVIDIA's driver when
several threads created renderers at once.

Then: `rust3d::snapshot`, which writes a picture and a report of a scene made by a program, and
a guide for AI agents.

Then: browsers. Programs that use `window::run` compile to WebAssembly and draw with WebGPU or WebGL 2, and can be turned by touch;
`scripts/web.sh` builds a page. New: `RendererBuilder::build_for_window_async`.

Then: environments (`Scene::environment`, `environment` in JSON), which metal and other shiny surfaces
reflect, and tone mapping (`Scene::tone_mapping`). Models shown by themselves now stand in a studio.

Then: picking. `Camera::ray`, `Scene::raycast` and `Scene::path`; `Input::pointer` and `Input::click`, also for
taps; `rust3d pick`. The scenes page shows the name of what is tapped.

Then: animation of position, rotation and scale. `Scene::animations`, `Scene::animate` and `Scene::play`, `Curve`,
`animation` and `play` in JSON, animations from glTF, and `--time` for `render`, `inspect`, `pick` and `gallery`.

Then: skeletons. Characters from glTF move; `Mesh::joints`, `BufferGeometry::influences` and
`Scene::joint_matrices`. `Mesh` has a new field, so make meshes with `Mesh::new`.

Then: speed with many objects. Meshes that share a geometry and textures are drawn together, and those out of
view are skipped. Equal shapes in scene files share a geometry. New example: `asteroids`.

Then: quality as a choice. `Quality::FAST`, `STANDARD` and `HIGH`, or a mix, for `RendererBuilder::quality`,
`window::run_with_quality` and `--quality`. Textures can stay sharp at shallow angles, and shadow maps can be smaller or
larger. `RendererBuilder::samples` is now `Quality::samples`. The default draws what it did.

Then: light maps. `StandardMaterial::light_map`, `BufferGeometry::light_uvs`, and `baked` for lights that are in them;
all of it in JSON too. New scene: `room`. New example: `still_life`. Structs for lights have a new field, so make lights with `new`.

Then: soft shadows. With `Quality::shadow_samples`, which `Quality::HIGH` sets, shadows get blurrier with distance.
`DirectionalLight::angular_size`, also in JSON, says how wide the light is. The default draws what it did.

Then: looks. `Scene::look` has exposure, bloom, vignette and grain, `ToneMapping::Film` is new, and so is `emissive_intensity` in JSON.
`Quality::film` can leave out what costs time. Scenes without a look draw what they did. New scene: `neon`.

Then: relief and occlusion. `StandardMaterial::height_map` and `relief` (also in JSON) give surfaces depth that hides, and shades itself
from every light; `Quality::relief_samples`. With `Quality::HIGH`, corners and places where objects touch get less light from all around;
`Quality::occlusion_samples`, and `Scene::occlusion_radius` (`occlusion_radius` in JSON). `SceneFile` and `SceneReport` have a new field for it.
New example scene: `streetlamp`.

Then: shadows from point lights, up to four. `PointLight::cast_shadow` and `radius`, `Quality::lamp_shadow_size`, and `Mesh::cast_shadow` for what should
not block light, such as the glass of a lamp; all but the quality in JSON too. Shadows of other objects now follow relief. `PointLight` and `Mesh` have new fields,
so make them with `new`. Scenes that do not ask for it draw what they did.

Then: overlays, for menus, labels and icons. `Overlay`, `Text` and `Font` in the new `rust3d-overlay` crate (`rust3d::overlay`),
`Renderer::render_with_overlay` and `render_overlay`. New example: `overlay`.

Then: windows that come and go. `Renderer::attach_window` and `detach_window`, `AndroidWindow`, `Canvas`, `RendererBuilder::present_mode`, and pictures
of any frame with `capture`, `capture_async` and `read_image_async`. A lost window is now `RenderError::WindowLost`.

Then: vertex colours. `BufferGeometry::colors` (`colors` in JSON), `Geometry::merge`, and copies of shapes with `translated`, `rotated`, `scaled`,
`transformed` and `colored`.

Then: tints. `Mesh::tint` colours the parts of a mesh that `BufferGeometry::tint_mask` or `Geometry::tintable` mark, differently for each object (`tint` and
`tint_mask` in JSON). `Mesh` has a new field.

Then: hemisphere lights, soft light from the sky and the ground: `HemisphereLight`, `hemisphere` in JSON.

Then: fog. `Scene::fog` (`fog` in JSON), and `fog(false)` for materials that stay clear. `Scene`, both materials, `SceneFile` and `SceneReport` have a new field.

Then: `AlphaMode::Add` (`"add"` in JSON) for glows, and `depth_write` for materials. `AlphaMode` has a new variant, and both materials have a new field.

Then: clip planes. `Mesh::clip_planes` and `ClipPlane` (`clip_planes` in JSON) cut off parts of a mesh, and of its shadow. `Mesh` has a new field.

Then: several views in one frame. `Renderer::render_views` takes a list of `View`s, each with a camera, a `Viewport`, objects to hide, and its own
background, fog, and lights. They share shadow maps. `render_views_with_overlay` puts an overlay in front of them.

Then: more shapes. `CircleGeometry`, `RingGeometry`, `CapsuleGeometry`, `OctahedronGeometry`, `IcosahedronGeometry`, `LatheGeometry`, and from an
`Outline` with holes `ShapeGeometry` and `ExtrudeGeometry`; all in JSON too.

Then: `DirectionalLight::shadow_area` (`shadow_area` in JSON) keeps shadows sharp in large scenes. `Renderer::draw_calls` tells how well meshes were
grouped. `DirectionalLight` has a new field.

Then: an example scene, `village.json`, with most of the above.

Then: scenes in overlays. `Renderer::render_live` draws a scene into a `LivePicture`, which overlays show like an image, with a transparent background.
`Picture::texture` is now `Picture::source`. Renderers keep every environment that the program still has, so scenes with different ones can take turns.

Then: overlays are an option, the feature `overlay` of `rust3d` and `rust3d-render`. `Renderer::frame_quality` tells when a frame left out occlusion, and a
warning is logged. glTF models keep their vertex colours.

Then: lenses. `Scene::lens` and `Lens` (`lens` in JSON) blur what is out of focus, as well as `Quality::lens_samples` says; not with `Quality::FAST`.
`Renderer::render_photo` and `rust3d render --photo` average many pictures for an exact one. `Scene`, `SceneFile`, `SceneReport` and `Quality` have a new
field. New example scene: `lens`.

Then: a new example scene, `fog`: cars with glass windows on a foggy road. `scripts/make-car.py` makes the cars, and `scripts/make-roadside.py` the trees, grass and asphalt.

Then: spotlights. `SpotLight` and `Light::Spot` (`"type": "spot"` in JSON), also from glTF, with shadows. They count as point lights for
the four that can cast shadows. `LightReport` has new fields.

Then: fog that lamps light up. `Fog::scatter` (`scatter` in JSON) and `Quality::fog_samples`, which are new fields; not with `Quality::FAST`.

Fixed: in browsers without WebGPU, soft shadows and occlusion were wrong, because depth could not be read there. The page with scenes takes
`&quality=high`.
