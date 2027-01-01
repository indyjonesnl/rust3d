// One shader for every material: metallic-roughness shading with the same
// formulas and light units as three.js's MeshStandardMaterial.

const PI = 3.14159265358979;
const MAX_LIGHTS = 16u;
const MAX_LAMP_SHADOWS = 4u;
const MAX_INSTANCES = 64u;

// Whether there are textures other than of colour. Skipping those saves time.
override DETAILED = false;
// How often to look for a soft shadow, or 0 for shadows with the same edge everywhere.
override SHADOW_SAMPLES = 0u;
// Whether there is a height map, and how often to look for where it is hit.
override RELIEF = false;
override RELIEF_SAMPLES = 0u;
// Whether `openness` has been worked out.
override OCCLUSION = false;
// Whether point lights or spotlights cast shadows.
override LAMP_SHADOWS = false;
// Whether there are hemisphere lights.
override HEMISPHERE = false;
// Whether there is fog.
override FOG = false;
// How often to look along the view for fog that lamps light up.
override FOG_SAMPLES = 0u;
// Whether the colour is added to what is there.
override ADDITIVE = false;
// Whether to draw what the camera sees instead of the shadow map.
override SEEN = false;
// For `vertex_extra` and `fragment_extra`: whether joints move the mesh, and whether it has a
// light map.
override POSED = false;
override LIGHT_MAP = false;
// For `vertex_extra` and `fragment_extra`: whether planes cut off parts of the mesh.
override CLIPPED = false;

struct Light {
    // xyz: towards the light (w = 0) or its position (w = 1).
    position: vec4f,
    // rgb, and two things in one number: 1 if light maps contain its light on matte surfaces,
    // plus twice the row of its shadows in `lamp_shadows`, from 1, if it has any.
    color: vec4f,
    // The cone of a spotlight: how bright it is in a direction from the light is the product
    // with xyz, plus w, from 0 to 1 and then smoothed. 0, 0, 0 and 1 for other lights.
    cone: vec4f,
}

struct Frame {
    clip_from_world: mat4x4f,
    // xyz: camera position (w = 1), or towards an orthographic camera (w = 0).
    eye: vec4f,
    ambient: vec4f,
    // x: number of lights, y: which of them casts shadows (or -1),
    // z: how far to move along the normal before looking up a shadow,
    // w: how far soft shadows spread, in widths of the shadow map for all of its depth.
    counts: vec4f,
    // To the shadow map's clip space.
    shadow_from_world: mat4x4f,
    // x: brightness of the environment (0 if there is none), y: its blurriest level,
    // z: tone mapping: 0 for none, 1 for `compress_highlights`, 2 for `film`,
    // w: exposure.
    environment: vec4f,
    // Its light on matte surfaces; see `soft_light`.
    soft_light: array<vec4f, 9>,
    lights: array<Light, MAX_LIGHTS>,
    // Turns depth into distance; see `distance_of`.
    distance: vec4f,
    // For each row of `lamp_shadows`: between which distances from the light it sees things,
    // and the radius of the light.
    lamps: array<vec4f, MAX_LAMP_SHADOWS>,
    // How ambient light changes with the normal, for each of its directions: hemisphere lights.
    hemisphere: array<vec4f, 3>,
    // From clip space back to the world.
    world_from_clip: mat4x4f,
    // rgb
    fog: vec4f,
    // A plane: its distance to a point is 0 where the fog starts and 1 where it hides everything.
    fog_depth: vec4f,
    // rgb, and how far to turn `first_direction`, in turns
    background: vec4f,
}

struct Object {
    world_from_local: mat4x4f,
    normal_x: vec4f,
    normal_y: vec4f,
    normal_z: vec4f,
    // rgb, opacity
    color: vec4f,
    // rgb, 1 if unlit
    emissive: vec4f,
    // roughness, metalness, how often the colour map repeats across and up
    surface: vec4f,
    // strength of the normal map; opacity below which to draw nothing, or -1 to blend;
    // where its joints start in `joint_matrices`
    detail: vec4f,
    // how often the other maps repeat: metallic-roughness and normal, occlusion and emissive
    repeats: array<vec4f, 2>,
    // how often the light map repeats, and the light that its white stands for
    light_map: vec4f,
    // how often the height map repeats, how deep it is, and 1 if there is a normal map too
    height: vec4f,
    // rgb: the colour of marked parts, and where its clip planes start in `joint_matrices`,
    // counted in matrices.
    tint: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
// Those that one call draws. As many as WebGL allows: 16 KiB.
@group(1) @binding(0) var<uniform> objects: array<Object, MAX_INSTANCES>;
// The upper three rows of each matrix, one after another. A texture, because WebGL
// has no storage buffers.
@group(1) @binding(1) var joint_matrices: texture_2d<f32>;

@group(2) @binding(0) var shadow_map: texture_depth_2d;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;
// What mirrors show, in levels of increasing roughness.
@group(2) @binding(2) var reflections: texture_cube<f32>;
@group(2) @binding(3) var reflection_sampler: sampler;
// The same as `shadow_map`, to read distances from.
@group(2) @binding(4) var shadow_distances: texture_2d<f32>;
// How much light from all around reaches each pixel, and the depth of what is there.
@group(2) @binding(5) var openness: texture_2d<f32>;
@group(2) @binding(6) var depths: texture_2d<f32>;
// The shadow maps of point lights and spotlights: a row for each, with six squares for the directions
// x, -x, y, -y, z and -z. The second is the same, to read distances from.
@group(2) @binding(7) var lamp_shadows: texture_depth_2d;
@group(2) @binding(8) var lamp_distances: texture_2d<f32>;
// Takes one pixel of the three that hold distances. WebGL reads depth only through a sampler:
// see `nearest_sampler` in `lib.rs`.
@group(2) @binding(9) var nearest_sampler: sampler;

// In the order of MapSlot::ALL. White if there is no texture.
@group(3) @binding(0) var color_map: texture_2d<f32>;
@group(3) @binding(1) var color_sampler: sampler;
@group(3) @binding(2) var metallic_roughness_map: texture_2d<f32>;
@group(3) @binding(3) var metallic_roughness_sampler: sampler;
@group(3) @binding(4) var normal_map: texture_2d<f32>;
@group(3) @binding(5) var normal_sampler: sampler;
@group(3) @binding(6) var occlusion_map: texture_2d<f32>;
@group(3) @binding(7) var occlusion_sampler: sampler;
@group(3) @binding(8) var emissive_map: texture_2d<f32>;
@group(3) @binding(9) var emissive_sampler: sampler;
@group(3) @binding(10) var light_map: texture_2d<f32>;
@group(3) @binding(11) var light_sampler: sampler;
@group(3) @binding(12) var height_map: texture_2d<f32>;
@group(3) @binding(13) var height_sampler: sampler;

// Which of `objects` is being drawn. Entry points set it first.
var<private> instance: u32;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat, either) instance: u32,
}

@vertex
fn vertex(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
) -> Varyings {
    return place(index, position, normal, uv);
}

fn place(index: u32, position: vec3f, normal: vec3f, uv: vec2f) -> Varyings {
    let object = &objects[index];
    let world = object.world_from_local * vec4f(position, 1.0);
    let normal_matrix = mat3x3f(object.normal_x.xyz, object.normal_y.xyz, object.normal_z.xyz);
    return Varyings(frame.clip_from_world * world, world.xyz, normal_matrix * normal, uv, index);
}

// What is drawn with a light map has another set of texture coordinates. Others do not
// pay for it.
struct LightMapVaryings {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat, either) instance: u32,
    @location(4) light_uv: vec2f,
}

fn with_light_uv(v: Varyings, light_uv: vec2f) -> LightMapVaryings {
    return LightMapVaryings(v.clip, v.world, v.normal, v.uv, v.instance, light_uv);
}

@vertex
fn vertex_light_map(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(5) light_uv: vec2f,
) -> LightMapVaryings {
    return with_light_uv(place(index, position, normal, uv), light_uv);
}

@vertex
fn vertex_posed_light_map(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
    @location(5) light_uv: vec2f,
) -> LightMapVaryings {
    return with_light_uv(place_posed(index, position, normal, uv, joints, weights), light_uv);
}

// What is drawn with things that few meshes have, such as colours of vertices. Again, others
// do not pay for them. What a mesh lacks comes from a buffer that is the same for each vertex.
struct ExtraVaryings {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat, either) instance: u32,
    @location(4) light_uv: vec2f,
    // What the colour of the surface is multiplied with.
    @location(5) tint: vec3f,
    // To each clip plane. Below 0, nothing is drawn.
    @location(6) distances: vec4f,
}

fn clip_distances(index: u32, world: vec3f) -> vec4f {
    let first = u32(objects[index].tint.w) * 3u;
    let width = textureDimensions(joint_matrices).x;
    var distances = vec4f(0.0);
    for (var i = 0u; i < 4u; i++) {
        let at = vec2u((first + i) % width, (first + i) / width);
        distances[i] = dot(textureLoad(joint_matrices, at, 0), vec4f(world, 1.0));
    }
    return distances;
}

@vertex
fn vertex_extra(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
    @location(5) light_uv: vec2f,
    // rgb, and how much of the object's tint it takes.
    @location(6) color: vec4f,
) -> ExtraVaryings {
    var v: Varyings;
    if POSED {
        v = place_posed(index, position, normal, uv, joints, weights);
    } else {
        v = place(index, position, normal, uv);
    }
    var distances = vec4f(1.0);
    if CLIPPED {
        distances = clip_distances(index, v.world);
    }
    let tint = color.rgb * mix(vec3f(1.0), objects[index].tint.rgb, color.a);
    return ExtraVaryings(v.clip, v.world, v.normal, v.uv, v.instance, light_uv, tint, distances);
}

// The average of the matrices of a vertex's joints.
fn posed(joints: vec4u, weights: vec4f) -> mat4x4f {
    let first = u32(objects[instance].detail.z);
    let width = textureDimensions(joint_matrices).x;
    var rows = array<vec4f, 3>();
    for (var i = 0; i < 4; i++) {
        let start = (first + joints[i]) * 3u;
        for (var row = 0u; row < 3u; row++) {
            let at = vec2u((start + row) % width, (start + row) / width);
            rows[row] += textureLoad(joint_matrices, at, 0) * weights[i];
        }
    }
    return transpose(mat4x4f(rows[0], rows[1], rows[2], vec4f(0.0, 0.0, 0.0, 1.0)));
}

@vertex
fn vertex_posed(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
) -> Varyings {
    return place_posed(index, position, normal, uv, joints, weights);
}

fn place_posed(
    index: u32,
    position: vec3f,
    normal: vec3f,
    uv: vec2f,
    joints: vec4u,
    weights: vec4f,
) -> Varyings {
    instance = index;
    let m = posed(joints, weights);
    let world = m * vec4f(position, 1.0);
    // As `normal_matrix` in the renderer.
    let cofactors = mat3x3f(cross(m[1].xyz, m[2].xyz), cross(m[2].xyz, m[0].xyz), cross(m[0].xyz, m[1].xyz));
    let side = select(1.0, -1.0, dot(m[0].xyz, cofactors[0]) < 0.0);
    // Joints can be tiny, and lengths near 0 do not survive.
    let n = normalize(cofactors * normal * side);
    return Varyings(frame.clip_from_world * world, world.xyz, n, uv, index);
}

fn depth_clip(world: vec4f) -> vec4f {
    if SEEN {
        return frame.clip_from_world * world;
    }
    return frame.shadow_from_world * world;
}

fn shadow_clip(position: vec3f) -> vec4f {
    return depth_clip(objects[instance].world_from_local * vec4f(position, 1.0));
}

@vertex
fn vertex_shadow(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
) -> @builtin(position) vec4f {
    instance = index;
    return shadow_clip(position);
}

@vertex
fn vertex_shadow_posed(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
) -> @builtin(position) vec4f {
    instance = index;
    return depth_clip(posed(joints, weights) * vec4f(position, 1.0));
}

struct CutoutVaryings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat, either) instance: u32,
}

@vertex
fn vertex_shadow_cutout(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(2) uv: vec2f,
) -> CutoutVaryings {
    instance = index;
    return CutoutVaryings(shadow_clip(position), uv, index);
}

@vertex
fn vertex_shadow_cutout_posed(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(2) uv: vec2f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
) -> CutoutVaryings {
    instance = index;
    let clip = depth_clip(posed(joints, weights) * vec4f(position, 1.0));
    return CutoutVaryings(clip, uv, index);
}

@fragment
fn fragment_shadow_cutout(in: CutoutVaryings) {
    instance = in.instance;
    if surface_color(Place(in.uv, vec2f(0.0), vec2f(0.0))).a < objects[instance].detail.y {
        discard;
    }
}

struct ClippedVaryings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat, either) instance: u32,
    @location(2) distances: vec4f,
}

@vertex
fn vertex_shadow_clipped(
    @builtin(instance_index) index: u32,
    @location(0) position: vec3f,
    @location(2) uv: vec2f,
    @location(3) joints: vec4u,
    @location(4) weights: vec4f,
) -> ClippedVaryings {
    instance = index;
    var world = vec4f(position, 1.0);
    if POSED {
        world = posed(joints, weights) * world;
    } else {
        world = objects[index].world_from_local * world;
    }
    return ClippedVaryings(depth_clip(world), uv, index, clip_distances(index, world.xyz));
}

@fragment
fn fragment_shadow_clipped(in: ClippedVaryings) {
    if any(in.distances < vec4f(0.0)) {
        discard;
    }
}

@fragment
fn fragment_shadow_clipped_cutout(in: ClippedVaryings) {
    instance = in.instance;
    let alpha = surface_color(Place(in.uv, vec2f(0.0), vec2f(0.0))).a;
    if any(in.distances < vec4f(0.0)) || alpha < objects[instance].detail.y {
        discard;
    }
}

// Where in an image to look. Texture coordinates start at the bottom left,
// images at the top left.
fn map_uv(uv: vec2f, repeat: vec2f) -> vec2f {
    return vec2f(0.0, 1.0) + uv * repeat * vec2f(1.0, -1.0);
}

// Texture coordinates of the surface that is seen, and how those of the geometry change to
// the next pixel. With relief, the former jump at edges, so they cannot tell how blurry
// textures should be.
struct Place {
    uv: vec2f,
    right: vec2f,
    down: vec2f,
}

fn look_up(map: texture_2d<f32>, map_sampler: sampler, place: Place, repeat: vec2f) -> vec4f {
    let uv = map_uv(place.uv, repeat);
    if RELIEF {
        let scale = repeat * vec2f(1.0, -1.0);
        return textureSampleGrad(map, map_sampler, uv, place.right * scale, place.down * scale);
    }
    return textureSample(map, map_sampler, uv);
}

fn surface_color(place: Place) -> vec4f {
    let object = &objects[instance];
    return object.color * look_up(color_map, color_sampler, place, object.surface.zw);
}

// Tilts a normal by the normal map. The directions in which the image runs
// across the surface follow from how both change between neighbouring pixels, so
// that geometry needs no tangents.
fn bumped(n: vec3f, world: vec3f, place: Place) -> vec3f {
    let repeat = objects[instance].repeats[0].zw;
    let texel = look_up(normal_map, normal_sampler, place, repeat).xyz * 2.0 - 1.0;
    let right = dpdx(world);
    let down = dpdy(world);
    var uv_right = place.right;
    var uv_down = place.down;
    if !RELIEF {
        // Image coordinates run down, but green means up.
        let uv = map_uv(place.uv, repeat);
        uv_right = dpdx(uv) * vec2f(1.0, -1.0);
        uv_down = dpdy(uv) * vec2f(1.0, -1.0);
    }
    let a = cross(down, n);
    let b = cross(n, right);
    let facing = sign(dot(n, cross(right, down)));
    let tangent = (a * uv_right.x + b * uv_down.x) * facing;
    let bitangent = (a * uv_right.y + b * uv_down.y) * facing;
    let longest = max(dot(tangent, tangent), dot(bitangent, bitangent));
    if longest == 0.0 {
        return n;
    }
    let tilt = (tangent * texel.x + bitangent * texel.y) * objects[instance].detail.x / sqrt(longest);
    return normalize(tilt + n * texel.z);
}

// A surface with depth. Its height map is a layer between the geometry and `depth` below it.
struct Relief {
    // The normal of the geometry, on the side that is seen.
    n: vec3f,
    depth: f32,
    // How texture coordinates change along the surface, per unit of the world.
    across: vec3f,
    up: vec3f,
}

fn relief_of(world: vec3f, n: vec3f, place: Place) -> Relief {
    let right = dpdx(world);
    let down = dpdy(world);
    let area = dot(n, cross(right, down));
    let a = cross(down, n);
    let b = cross(n, right);
    // Triangles seen from the side have none.
    let scale = select(0.0, 1.0 / area, abs(area) > 1e-20);
    return Relief(
        n,
        objects[instance].height.z,
        (a * place.right.x + b * place.down.x) * scale,
        (a * place.right.y + b * place.down.y) * scale,
    );
}

// How far below the geometry the surface is.
fn depth_at(relief: Relief, place: Place, uv: vec2f) -> f32 {
    // Only with relief, so always as `look_up` does then. Browsers refuse `textureSample` in
    // the loops that call this, although it would never run.
    let repeat = objects[instance].height.xy;
    let scale = repeat * vec2f(1.0, -1.0);
    let height = textureSampleGrad(height_map, height_sampler, map_uv(uv, repeat), place.right * scale, place.down * scale).r;
    return (1.0 - height) * relief.depth;
}

// How texture coordinates change for each unit of depth, on a way in some direction.
fn drift(relief: Relief, direction: vec3f) -> vec2f {
    let along_n = dot(direction, relief.n);
    let steepness = select(-1.0, 1.0, along_n > 0.0) * max(abs(along_n), 0.08);
    let sideways = (direction - relief.n * along_n) / steepness;
    return -vec2f(dot(relief.across, sideways), dot(relief.up, sideways));
}

// Follows the line of sight down to where it hits (Tatarchuk, 2006). Returns the texture
// coordinates there, and how deep that is.
fn hit_relief(relief: Relief, place: Place, v: vec3f) -> vec3f {
    let way = drift(relief, v);
    // Seen from the front, a few steps do.
    let steps = ceil(f32(RELIEF_SAMPLES) * mix(1.0, 0.35, saturate(dot(v, relief.n))));
    let step = relief.depth / steps;
    var above = depth_at(relief, place, place.uv);
    for (var i = 1.0; i <= steps; i += 1.0) {
        let depth = i * step;
        let rest = depth_at(relief, place, place.uv + way * depth) - depth;
        if rest <= 0.0 {
            // Between this step and the last, as if the surface were straight there.
            let hit = depth - step * rest / min(rest - above, -1e-9);
            return vec3f(place.uv + way * hit, hit);
        }
        above = rest;
    }
    return vec3f(place.uv + way * relief.depth, relief.depth);
}

// The fraction of light from a direction that reaches the relief at `hit`.
fn relief_shadow(relief: Relief, place: Place, hit: vec3f, l: vec3f) -> f32 {
    let facing = dot(relief.n, l);
    if facing <= 0.0 {
        return 0.0;
    }
    let way = drift(relief, l);
    let steps = max(floor(f32(RELIEF_SAMPLES) * 0.5), 1.0);
    // How far above the way to the light something is, as seen from `hit`.
    var highest = -1.0;
    for (var i = 1.0; i <= steps; i += 1.0) {
        let up = hit.z * i / steps;
        let depth = hit.z - up;
        // Heights are not more exact than this. Without it, errors in `hit` cast shadows.
        let error = relief.depth / 255.0;
        let over = depth - error - depth_at(relief, place, hit.xy - way * up);
        highest = max(highest, over * facing / max(up, 1e-9));
    }
    // Lights are not points, so edges are a little soft. A flat surface is at -facing.
    let soft = min(0.05, facing * 0.5);
    return 1.0 - smoothstep(-soft, soft, highest);
}

// The normal that follows from the heights around.
fn relief_normal(relief: Relief, place: Place, uv: vec2f) -> vec3f {
    let texel = 1.0 / (vec2f(textureDimensions(height_map)) * objects[instance].height.xy);
    let x = vec2f(texel.x, 0.0);
    let y = vec2f(0.0, texel.y);
    let slope_x = (depth_at(relief, place, uv + x) - depth_at(relief, place, uv - x)) / (2.0 * texel.x);
    let slope_y = (depth_at(relief, place, uv + y) - depth_at(relief, place, uv - y)) / (2.0 * texel.y);
    return normalize(relief.n + relief.across * slope_x + relief.up * slope_y);
}

// The fraction of the shadow-casting light that arrives, averaged over 3 x 3
// texels for soft edges.
fn shadow(world: vec3f, n: vec3f) -> f32 {
    let p = frame.shadow_from_world * vec4f(world + n * frame.counts.z, 1.0);
    // The map covers everything that casts a shadow.
    if any(abs(p.xy) > vec2f(1.0)) {
        return 1.0;
    }
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    let texel = 1.0 / vec2f(textureDimensions(shadow_map));
    var light = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2f(f32(x), f32(y)) * texel;
            light += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, saturate(p.z));
        }
    }
    return light / 9.0;
}

// Turning by the golden angle spreads samples evenly over a disc.
const GOLDEN_TURN = mat2x2f(-0.7373688, 0.6754903, -0.6754903, -0.7373688);

// Where that starts. Different for each pixel, because grain is less visible than steps
// (Jimenez, 2014).
fn first_direction(pixel: vec2f) -> vec2f {
    let turn = 2.0 * PI * fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715)))) + 2.0 * PI * frame.background.w;
    return vec2f(cos(turn), sin(turn));
}

// As `shadow`, but blurrier the farther away the caster is (Fernando, 2005). Looks around
// for casters first, then averages as wide as the light would spread over their distance.
// `n` is the normal without bumps.
fn soft_shadow(world: vec3f, n: vec3f, pixel: vec2f) -> f32 {
    let p = frame.shadow_from_world * vec4f(world + n * frame.counts.z, 1.0);
    let size = vec2f(textureDimensions(shadow_map));
    // As wide as `shadow` at least, to hide the texels.
    let narrowest = 1.5 / size.x;
    let widest = max(p.z * frame.counts.w, narrowest);
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    // Nothing is in front, or the map is out of reach.
    if p.z <= 0.0 || any(abs(uv - 0.5) > vec2f(0.5 + widest)) {
        return 1.0;
    }

    // How the distance to the light changes along the surface, or slopes would shadow
    // themselves. The rows of the matrix are the map's axes.
    let axes = transpose(mat3x3f(
        frame.shadow_from_world[0].xyz,
        frame.shadow_from_world[1].xyz,
        frame.shadow_from_world[2].xyz,
    ));
    let along = vec2f(dot(axes[0], n), dot(axes[1], n)) / vec2f(dot(axes[0], axes[0]), dot(axes[1], axes[1]));
    let depth_scale = length(axes[2]);
    let facing = min(dot(axes[2], n) / depth_scale, -0.05);
    let slope = -along * depth_scale / facing * vec2f(2.0, -2.0);

    let start = first_direction(pixel);
    let golden = GOLDEN_TURN;
    let count = f32(SHADOW_SAMPLES);

    var direction = start;
    var distances = 0.0;
    var casters = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        let offset = direction * sqrt((f32(i) + 0.5) / count) * widest;
        direction = golden * direction;
        // The outermost texels are empty.
        let depth = textureSampleLevel(shadow_distances, nearest_sampler, uv + offset, 0.0).r;
        let distance = p.z + dot(slope, offset) - depth;
        if depth < 1.0 && distance > 0.0 {
            distances += distance;
            casters += 1.0;
        }
    }
    if casters == 0.0 {
        return 1.0;
    }

    let radius = max(distances / casters * frame.counts.w, narrowest);
    direction = start;
    var light = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        let offset = direction * sqrt((f32(i) + 0.5) / count) * radius;
        direction = golden * direction;
        let depth = saturate(p.z + dot(slope, offset));
        light += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, depth);
    }
    return light / count;
}

// Where in `lamp_shadows` to look for something at `v` from the light, and how far that is
// along the nearest axis. Must match `fit_lamp` in the renderer.
fn lamp_place(row: u32, v: vec3f) -> vec3f {
    let size = vec2f(textureDimensions(lamp_shadows));
    let side = size.x / 6.0;
    let a = abs(v);
    var along = v.z;
    var across = v.xy;
    var face = 4.0;
    if a.x >= a.y && a.x >= a.z {
        along = v.x;
        across = v.yz;
        face = 0.0;
    } else if a.y >= a.z {
        along = v.y;
        across = v.zx;
        face = 2.0;
    }
    if along < 0.0 {
        face += 1.0;
    }
    let distance = max(abs(along), 1e-9);
    // From -1 to 1 within the square, less its border.
    let place = across / distance * (side - 4.0) / side;
    let texel = (vec2f(face, f32(row)) + place * vec2f(0.5, -0.5) + 0.5) * side;
    return vec3f(texel / size, distance);
}

// What the map has for a distance along an axis.
fn lamp_depth(lamp: vec4f, distance: f32) -> f32 {
    return saturate((1.0 - lamp.x / distance) * lamp.y / (lamp.y - lamp.x));
}

// How far along the way from the light to `v` the surface at `p` is, as a part of that way.
// Without this, surfaces at a slant would shadow themselves. `above` is `dot(n, p)`.
fn lamp_plane(n: vec3f, above: f32, v: vec3f) -> f32 {
    return min(above / min(dot(n, v), -1e-9), 2.0);
}

fn lamp_light(row: u32, n: vec3f, above: f32, v: vec3f) -> f32 {
    let place = lamp_place(row, v);
    let depth = lamp_depth(frame.lamps[row], place.z * lamp_plane(n, above, v));
    return textureSampleCompareLevel(lamp_shadows, shadow_sampler, place.xy, depth);
}

// The fraction of a point light that arrives. As `shadow` and `soft_shadow`, but samples
// are directions from the light, so that they can be anywhere around it. `n` is the normal
// without bumps.
fn lamp_shadow(row: u32, lamp_at: vec3f, world: vec3f, n: vec3f, pixel: vec2f) -> f32 {
    let lamp = frame.lamps[row];
    let side = f32(textureDimensions(lamp_shadows).x) / 6.0;
    var p = world - lamp_at;
    // The size of a texel at this distance.
    let texel = 2.0 * max(abs(p.x), max(abs(p.y), abs(p.z))) / (side - 4.0);
    p += n * texel * 2.0;
    let above = dot(n, p);
    let distance = length(p);
    if above >= 0.0 || distance <= lamp.x {
        return 1.0;
    }
    let forward = p / distance;
    let right = normalize(select(vec3f(-forward.y, forward.x, 0.0), vec3f(0.0, -forward.z, forward.y), abs(forward.x) < 0.6));
    let up = cross(forward, right);

    if SHADOW_SAMPLES == 0u {
        var light = 0.0;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                light += lamp_light(row, n, above, p + (right * f32(x) + up * f32(y)) * texel);
            }
        }
        return light / 9.0;
    }

    let count = f32(SHADOW_SAMPLES);
    let start = first_direction(pixel);
    let narrowest = 1.5 * texel;
    // How far the light spreads for something right in front of it, within reason.
    let widest = clamp(lamp.z * (distance / lamp.x - 1.0), narrowest, 0.4 * distance);
    var direction = start;
    var parts = 0.0;
    var casters = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        // Denser near the middle, because little of the light spreads far: only what passes
        // things right in front of it.
        let part = (f32(i) + 0.5) / count;
        let away = part * part * widest;
        let v = p + (right * direction.x + up * direction.y) * away;
        direction = GOLDEN_TURN * direction;
        let place = lamp_place(row, v);
        let depth = textureSampleLevel(lamp_distances, nearest_sampler, place.xy, 0.0).r;
        // How far along the way from the light the caster is.
        let found = lamp.x / (1.0 - depth * (lamp.y - lamp.x) / lamp.y) / place.z;
        // Only what is between the surface and some of the light counts.
        if depth < 1.0 && found < lamp_plane(n, above, v)
            && away <= max(lamp.z * (1.0 / found - 1.0), narrowest) {
            parts += found;
            casters += 1.0;
        }
    }
    if casters == 0.0 {
        return 1.0;
    }

    let radius = clamp(lamp.z * (casters / parts - 1.0), narrowest, widest);
    direction = start;
    var light = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        let offset = direction * sqrt((f32(i) + 0.5) / count) * radius;
        direction = GOLDEN_TURN * direction;
        light += lamp_light(row, n, above, p + right * offset.x + up * offset.y);
    }
    return light / count;
}

fn direct_light(n: vec3f, v: vec3f, l: vec3f, albedo: vec3f, f0: vec3f, alpha: f32) -> vec3f {
    let n_l = saturate(dot(n, l));
    let n_v = saturate(dot(n, v));
    let h = normalize(l + v);
    let n_h = saturate(dot(n, h));
    let v_h = saturate(dot(v, h));

    let a2 = alpha * alpha;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    let distribution = a2 / (PI * d * d);
    let shadowing_l = n_l * sqrt(a2 + (1.0 - a2) * n_v * n_v);
    let shadowing_v = n_v * sqrt(a2 + (1.0 - a2) * n_l * n_l);
    let visibility = 0.5 / max(shadowing_l + shadowing_v, 1e-6);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - v_h, 5.0);

    return n_l * (albedo / PI + fresnel * visibility * distribution);
}

// The environment's light on a white matte surface.
fn soft_light(n: vec3f) -> vec3f {
    let c = &frame.soft_light;
    let light = (*c)[0] + (*c)[1] * n.x + (*c)[2] * n.y + (*c)[3] * n.z
        + (*c)[4] * n.x * n.y + (*c)[5] * n.y * n.z + (*c)[6] * n.x * n.z
        + (*c)[7] * (3.0 * n.z * n.z - 1.0) + (*c)[8] * (n.x * n.x - n.y * n.y);
    return max(light.rgb, vec3f(0.0));
}

// Light from all around. As in three.js, light that bounces between the bumps of
// rough surfaces is not lost (Fdez-Aguera, 2019).
// `open` is how much of it things nearby let through.
fn environment_light(n: vec3f, v: vec3f, albedo: vec3f, f0: vec3f, roughness: f32, open: f32) -> vec3f {
    let level = roughness * frame.environment.y;
    let reflected = textureSampleLevel(reflections, reflection_sampler, reflect(-v, n), level).rgb;
    let soft = soft_light(n);

    // How much is reflected at all, approximated by Karis (2014).
    let r = roughness * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * saturate(dot(n, v)))) * r.x + r.y;
    let ab = vec2f(-1.04, 1.04) * a + r.zw;
    let single = f0 * ab.x + ab.y;
    let missing = 1.0 - (ab.x + ab.y);
    let average = f0 + (1.0 - f0) / 21.0;
    let multiple = single * average / (1.0 - missing * average) * missing;
    var light = reflected * single + soft * (multiple + albedo * (1.0 - single - multiple));
    if OCCLUSION {
        // Smooth surfaces look in one direction, so what is elsewhere matters less (Lagarde, 2014).
        let sharpness = exp2(-16.0 * roughness - 1.0);
        let clear = saturate(pow(saturate(dot(n, v)) + open, sharpness) - 1.0 + open);
        light = reflected * single * clear + soft * (multiple + albedo * (1.0 - single - multiple)) * open;
    }
    return light * frame.environment.x;
}

// Khronos' PBR Neutral tone mapping.
fn compress_highlights(light: vec3f) -> vec3f {
    let start = 0.76;
    let darkest = min(light.r, min(light.g, light.b));
    let offset = select(0.04, darkest - 6.25 * darkest * darkest, darkest < 0.08);
    let color = light - offset;
    let peak = max(color.r, max(color.g, color.b));
    if peak < start {
        return color;
    }
    let range = 1.0 - start;
    let new_peak = 1.0 - range * range / (peak + range - start);
    let whiteness = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(color * new_peak / peak, vec3f(new_peak), whiteness);
}

// Stephen Hill's fit of the ACES film curve.
fn film(light: vec3f) -> vec3f {
    let c = vec3f(
        dot(light, vec3f(0.59719, 0.35458, 0.04823)),
        dot(light, vec3f(0.07600, 0.90834, 0.01566)),
        dot(light, vec3f(0.02840, 0.13383, 0.83777)),
    );
    let d = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.4329510) + 0.238081);
    return saturate(vec3f(
        dot(d, vec3f(1.60475, -0.53108, -0.07367)),
        dot(d, vec3f(-0.10208, 1.10813, -0.00605)),
        dot(d, vec3f(-0.00327, -0.07276, 1.07602)),
    ));
}

// What a pixel shows, and the light behind that.
struct Shaded {
    @location(0) color: vec4f,
    // Not limited to white. For bloom; see `film.wgsl`.
    @location(1) light: vec4f,
}

@fragment
fn fragment(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return shade(in, front, false, vec3f(0.0), vec3f(1.0)).color;
}

@fragment
fn fragment_with_light(in: Varyings, @builtin(front_facing) front: bool) -> Shaded {
    return shade(in, front, false, vec3f(0.0), vec3f(1.0));
}

@fragment
fn fragment_light_map(
    in: LightMapVaryings,
    @builtin(front_facing) front: bool,
) -> @location(0) vec4f {
    let object = &objects[in.instance];
    let uv = map_uv(in.light_uv, object.light_map.xy);
    let baked = textureSample(light_map, light_sampler, uv).rgb * object.light_map.z;
    let rest = Varyings(in.clip, in.world, in.normal, in.uv, in.instance);
    return shade(rest, front, true, baked, vec3f(1.0)).color;
}

@fragment
fn fragment_light_map_with_light(
    in: LightMapVaryings,
    @builtin(front_facing) front: bool,
) -> Shaded {
    let object = &objects[in.instance];
    let uv = map_uv(in.light_uv, object.light_map.xy);
    let baked = textureSample(light_map, light_sampler, uv).rgb * object.light_map.z;
    let rest = Varyings(in.clip, in.world, in.normal, in.uv, in.instance);
    return shade(rest, front, true, baked, vec3f(1.0));
}

fn shade_extra(in: ExtraVaryings, front: bool) -> Shaded {
    let object = &objects[in.instance];
    var baked = vec3f(0.0);
    if LIGHT_MAP {
        let uv = map_uv(in.light_uv, object.light_map.xy);
        baked = textureSample(light_map, light_sampler, uv).rgb * object.light_map.z;
    }
    let rest = Varyings(in.clip, in.world, in.normal, in.uv, in.instance);
    let shaded = shade(rest, front, LIGHT_MAP, baked, in.tint);
    // Last, because textures need the neighbours of a pixel to be drawn.
    if CLIPPED && any(in.distances < vec4f(0.0)) {
        discard;
    }
    return shaded;
}

@fragment
fn fragment_extra(in: ExtraVaryings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return shade_extra(in, front).color;
}

@fragment
fn fragment_extra_with_light(in: ExtraVaryings, @builtin(front_facing) front: bool) -> Shaded {
    return shade_extra(in, front);
}

// Clears one of several views: a triangle that covers it, at the far end.
@vertex
fn vertex_background(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 1.0, 1.0);
}

@fragment
fn fragment_background() -> @location(0) vec4f {
    return vec4f(frame.background.rgb, 1.0);
}

@fragment
fn fragment_background_with_light() -> Shaded {
    let color = vec4f(frame.background.rgb, 1.0);
    return Shaded(color, color);
}

fn distance_of(depth: f32) -> f32 {
    let d = frame.distance;
    return -(d.x * depth + d.y) / (d.z * depth + d.w);
}

fn seen_depth(pixel: vec2i) -> f32 {
    let at = (vec2f(pixel) + 0.5) / vec2f(textureDimensions(depths));
    return textureSampleLevel(depths, nearest_sampler, at, 0.0).r;
}

// How much light from all around reaches the surface at a pixel. At edges, a pixel shows
// several surfaces but `openness` knows only one, so the others ask their neighbours.
fn open_at(clip: vec4f) -> f32 {
    let last = vec2i(textureDimensions(depths)) - 1;
    let pixel = clamp(vec2i(clip.xy), vec2i(0), last);
    let distance = distance_of(clip.z);
    if abs(distance_of(seen_depth(pixel)) - distance) < 0.002 * distance {
        return textureLoad(openness, pixel, 0).r;
    }
    var nearest = 0.02 * distance;
    var open = 1.0;
    for (var i = 0; i < 4; i++) {
        let side = vec2i(select(0, 1 - i, i % 2 == 0), select(0, 2 - i, i % 2 == 1));
        let other = clamp(pixel + side, vec2i(0), last);
        let apart = abs(distance_of(seen_depth(other)) - distance);
        if apart < nearest {
            nearest = apart;
            open = textureLoad(openness, other, 0).r;
        }
    }
    return open;
}

// What is left of a surface in the fog.
fn fogged(clear: Shaded, world: vec3f) -> Shaded {
    if !FOG {
        return clear;
    }
    let amount = smoothstep(0.0, 1.0, dot(frame.fog_depth, vec4f(world, 1.0)));
    // What is behind an additive surface has its fog already.
    let fog = select(frame.fog.rgb, vec3f(0.0), ADDITIVE);
    return Shaded(
        vec4f(mix(clear.color.rgb, fog, amount), clear.color.a),
        vec4f(mix(clear.light.rgb, fog, amount), clear.light.a),
    );
}

// `baked` is the light from a light map, if there is one. The surface's colour is multiplied
// with `tint`.
fn shade(in: Varyings, front: bool, has_light_map: bool, baked: vec3f, tint: vec3f) -> Shaded {
    instance = in.instance;
    let object = &objects[instance];
    let v = normalize(frame.eye.xyz - in.world * frame.eye.w);
    var n = normalize(in.normal);
    var place = Place(in.uv, vec2f(0.0), vec2f(0.0));
    var relief: Relief;
    var hit = vec3f(in.uv, 0.0);
    var world = in.world;
    if RELIEF {
        place.right = dpdx(in.uv);
        place.down = dpdy(in.uv);
        relief = relief_of(in.world, select(-n, n, front), place);
        if RELIEF_SAMPLES > 0u {
            hit = hit_relief(relief, place, v);
            place.uv = hit.xy;
            // Lamps are close enough to tell the difference.
            world -= v * hit.z / max(dot(v, relief.n), 0.08);
        }
    }
    let surface = surface_color(place);
    var roughness = object.surface.x;
    var metalness = object.surface.y;
    var emissive = object.emissive.rgb;
    var occlusion = 1.0;
    if DETAILED {
        let metallic_roughness = look_up(
            metallic_roughness_map,
            metallic_roughness_sampler,
            place,
            object.repeats[0].xy,
        );
        roughness *= metallic_roughness.g;
        metalness *= metallic_roughness.b;
        n = bumped(n, in.world, place);
        occlusion = look_up(occlusion_map, occlusion_sampler, place, object.repeats[1].xy).r;
        emissive *= look_up(emissive_map, emissive_sampler, place, object.repeats[1].zw).rgb;
    }

    var open = 1.0;
    if OCCLUSION {
        open = open_at(in.clip);
    }

    var alpha = surface.a;
    if object.detail.y >= 0.0 {
        if alpha < object.detail.y {
            discard;
        }
        alpha = 1.0;
    }
    let color = surface.rgb * tint;
    if object.emissive.w > 0.5 {
        return fogged(Shaded(vec4f(color, alpha), vec4f(color, alpha)), in.world);
    }

    n = select(-n, n, front);
    if RELIEF && object.height.w == 0.0 {
        n = relief_normal(relief, place, place.uv);
    }
    roughness = saturate(roughness);
    // Below this, highlights of lights are too small to hit any pixel.
    let highlight = max(roughness, 0.0525);
    let albedo = color * (1.0 - metalness);
    let f0 = mix(vec3f(0.04), color, metalness);

    // A light map knows better than ambient light how much arrives, also in corners.
    var ambient = frame.ambient.rgb;
    if HEMISPHERE {
        ambient += frame.hemisphere[0].rgb * n.x + frame.hemisphere[1].rgb * n.y + frame.hemisphere[2].rgb * n.z;
    }
    let even = select(ambient * occlusion * open, baked, has_light_map);
    // What is left for light that is in the map already: shine.
    let shine = select(albedo, vec3f(0.0), has_light_map);
    var radiance = emissive + even * albedo / PI;
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = frame.lights[i];
        let to_light = light.position.xyz - world * light.position.w;
        let distance_squared = dot(to_light, to_light);
        let l = to_light / sqrt(max(distance_squared, 1e-12));
        let cone = smoothstep(0.0, 1.0, light.cone.w - dot(light.cone.xyz, l));
        let falloff = cone * select(1.0, 1.0 / max(distance_squared, 0.01), light.position.w > 0.5);
        var visible = 1.0;
        let flags = u32(light.color.w);
        // The geometry without bumps.
        let smooth_n = select(-1.0, 1.0, front) * normalize(in.normal);
        // Shadow maps do not know relief. Where light on its way there passes the geometry, it
        // is just as bright.
        var entry = in.world;
        if RELIEF && RELIEF_SAMPLES > 0u {
            entry = world + l * hit.z / max(dot(l, relief.n), 0.08);
        }
        if i32(i) == i32(frame.counts.y) {
            if SHADOW_SAMPLES == 0u {
                visible = shadow(entry, n);
            } else if dot(n, l) > 0.0 {
                visible = soft_shadow(entry, smooth_n, in.clip.xy);
            }
        }
        if LAMP_SHADOWS && flags >= 2u && dot(n, l) > 0.0 && cone > 0.0 {
            visible = lamp_shadow(flags / 2u - 1u, light.position.xyz, entry, smooth_n, in.clip.xy);
        }
        if RELIEF && RELIEF_SAMPLES > 0u && dot(n, l) > 0.0 {
            visible *= relief_shadow(relief, place, hit, l);
        }
        let matte = select(albedo, shine, flags % 2u == 1u);
        radiance += light.color.rgb * falloff * visible * direct_light(n, v, l, matte, f0, highlight * highlight);
    }
    if frame.environment.x > 0.0 {
        radiance += occlusion * environment_light(n, v, shine, f0, roughness, open);
    }
    radiance *= frame.environment.w;
    // Glints can be brighter than half floats go, and would then spread everywhere.
    let light = vec4f(clamp(radiance, vec3f(0.0), vec3f(100.0)), alpha);
    if frame.environment.z > 1.5 {
        radiance = film(radiance);
    } else if frame.environment.z > 0.5 {
        radiance = compress_highlights(radiance);
    }
    return fogged(Shaded(vec4f(radiance, alpha), light), in.world);
}

// The place behind a pixel, from -1 to 1 and y up, at a depth.
fn unproject(pixel: vec2f, depth: f32) -> vec3f {
    let world = frame.world_from_clip * vec4f(pixel, depth, 1.0);
    return world.xyz / world.w;
}

// Whether light of a lamp gets to a place in the air.
fn lamp_reaches(row: u32, v: vec3f) -> f32 {
    let place = lamp_place(row, v);
    let depth = lamp_depth(frame.lamps[row], place.z);
    return textureSampleCompareLevel(lamp_shadows, shadow_sampler, place.xy, depth);
}

// The part of a line that is in the cone of a spotlight, as its start and end: a quadratic
// equation. `o` is where the line starts, from the light.
fn part_in_cone(cone: vec4f, o: vec3f, v: vec3f, end: f32) -> vec2f {
    let steepness = length(cone.xyz);
    if steepness == 0.0 {
        return vec2f(0.0, end);
    }
    let forward = cone.xyz / steepness;
    let edge = -cone.w / steepness;
    let along = dot(v, forward);
    let ahead = dot(o, forward);
    let a = along * along - edge * edge;
    let b = ahead * along - edge * edge * dot(o, v);
    let c = ahead * ahead - edge * edge * dot(o, o);
    let root = b * b - a * c;
    if abs(a) < 1e-5 {
        return vec2f(0.0, end);
    }
    if root <= 0.0 {
        // It passes by, or there is no more than a point.
        return select(vec2f(0.0), vec2f(0.0, end), a > 0.0 && ahead > 0.0);
    }
    let one = (-b - sqrt(root)) / a;
    let other = (-b + sqrt(root)) / a;
    let near = min(one, other);
    let far = max(one, other);
    var part = vec2f(near, far);
    if a > 0.0 {
        // It stays inside on one side. On the other, it is in the cone behind the light.
        part = select(vec2f(0.0, near), vec2f(far, end), along > 0.0);
    } else if ahead + along * (near + far) * 0.5 < 0.0 {
        return vec2f(0.0);
    }
    return clamp(part, vec2f(0.0), vec2f(end));
}

// The light that fog sends to the camera from lamps, on the way to what a pixel shows.
fn light_in_fog(clip: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(depths));
    let pixel = (clip / size * 2.0 - 1.0) * vec2f(1.0, -1.0);
    let depth = textureSampleLevel(depths, nearest_sampler, clip / size, 0.0).r;
    let start = unproject(pixel, 0.0);
    let way = unproject(pixel, depth) - start;
    let end = length(way);
    let v = way / max(end, 1e-9);
    let scatter = frame.fog.w;
    // Neighbours look at other places, which turns steps into grain.
    let turn = first_direction(clip);
    let offset = fract(atan2(turn.y, turn.x) / (2.0 * PI) + 1.0);

    var sum = vec3f(0.0);
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = frame.lights[i];
        if light.position.w < 0.5 {
            continue;
        }
        let to_light = light.position.xyz - start;
        let within = part_in_cone(light.cone, -to_light, v, end);
        if within.y <= within.x {
            continue;
        }
        // The nearest that the line of sight gets to the lamp, and how far along it that is.
        let nearest = dot(to_light, v);
        // As on surfaces, light gets no brighter within 0.1.
        let aside = sqrt(max(dot(to_light, to_light) - nearest * nearest, 0.01));
        // Equal angles as seen from the lamp get equal light (Kulla and Fajardo, 2012).
        let first = atan((within.x - nearest) / aside);
        let all = atan((within.y - nearest) / aside) - first;
        let row = u32(light.color.w) / 2u;
        var part = 0.0;
        for (var j = 0u; j < FOG_SAMPLES; j++) {
            let angle = first + all * (f32(j) + offset) / f32(FOG_SAMPLES);
            let along = clamp(nearest + aside * tan(angle), 0.0, end);
            let place = start + v * along;
            let from_light = place - light.position.xyz;
            let distance = length(from_light);
            let l = from_light / max(distance, 1e-6);
            let cone = smoothstep(0.0, 1.0, light.cone.w + dot(light.cone.xyz, l));
            if cone <= 0.0 {
                continue;
            }
            // Henyey and Greenstein's formula for where light goes, with g = 0.5.
            let phase = 0.75 / (4.0 * PI * pow(1.25 + dot(l, v), 1.5));
            var arrives = cone * phase * exp(-scatter * distance);
            // The rest of the fog hides this as it does surfaces.
            arrives *= 1.0 - smoothstep(0.0, 1.0, dot(frame.fog_depth, vec4f(place, 1.0)));
            if LAMP_SHADOWS && row > 0u && distance > frame.lamps[row - 1u].x {
                arrives *= lamp_reaches(row - 1u, from_light);
            }
            part += arrives;
        }
        sum += light.color.rgb * part * all / (f32(FOG_SAMPLES) * aside);
    }
    return sum * scatter;
}

fn shade_fog(clip: vec2f) -> Shaded {
    let light = min(light_in_fog(clip) * frame.environment.w, vec3f(100.0));
    var color = light;
    if frame.environment.z > 1.5 {
        color = film(light);
    } else if frame.environment.z > 0.5 {
        color = compress_highlights(light);
    }
    color = saturate(color);
    return Shaded(vec4f(color, max(color.r, max(color.g, color.b))), vec4f(light, 0.0));
}

@fragment
fn fragment_light_in_fog(@builtin(position) clip: vec4f) -> Shaded {
    return shade_fog(clip.xy);
}

@fragment
fn fragment_light_in_fog_without_light(@builtin(position) clip: vec4f) -> @location(0) vec4f {
    return shade_fog(clip.xy).color;
}
