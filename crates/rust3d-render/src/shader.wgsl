// One shader for every material: metallic-roughness shading with the same
// formulas and light units as three.js's MeshStandardMaterial.

const PI = 3.14159265358979;
const MAX_LIGHTS = 16u;
const MAX_INSTANCES = 64u;

// Whether there are textures other than of colour. Skipping those saves time.
override DETAILED = false;
// How often to look for a soft shadow, or 0 for shadows with the same edge everywhere.
override SHADOW_SAMPLES = 0u;

struct Light {
    // xyz: towards the light (w = 0) or its position (w = 1).
    position: vec4f,
    // rgb, 1 if light maps contain its light on matte surfaces.
    color: vec4f,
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
    // Fills up to 256 bytes.
    padding: array<vec4f, 2>,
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

fn shadow_clip(position: vec3f) -> vec4f {
    return frame.shadow_from_world * objects[instance].world_from_local * vec4f(position, 1.0);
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
    return frame.shadow_from_world * posed(joints, weights) * vec4f(position, 1.0);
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
    let clip = frame.shadow_from_world * posed(joints, weights) * vec4f(position, 1.0);
    return CutoutVaryings(clip, uv, index);
}

@fragment
fn fragment_shadow_cutout(in: CutoutVaryings) {
    instance = in.instance;
    if surface_color(in.uv).a < objects[instance].detail.y {
        discard;
    }
}

// Where in an image to look. Texture coordinates start at the bottom left,
// images at the top left.
fn map_uv(uv: vec2f, repeat: vec2f) -> vec2f {
    return vec2f(0.0, 1.0) + uv * repeat * vec2f(1.0, -1.0);
}

fn surface_color(uv: vec2f) -> vec4f {
    let object = &objects[instance];
    return object.color * textureSample(color_map, color_sampler, map_uv(uv, object.surface.zw));
}

// Tilts a normal by the normal map. The directions in which the image runs
// across the surface follow from how both change between neighbouring pixels, so
// that geometry needs no tangents.
fn bumped(n: vec3f, world: vec3f, uv: vec2f) -> vec3f {
    let texel = textureSample(normal_map, normal_sampler, uv).xyz * 2.0 - 1.0;
    let right = dpdx(world);
    let down = dpdy(world);
    // Image coordinates run down, but green means up.
    let uv_right = dpdx(uv) * vec2f(1.0, -1.0);
    let uv_down = dpdy(uv) * vec2f(1.0, -1.0);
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

    // Spreads samples evenly over a disc, turned differently for each pixel: grain is
    // less visible than steps (Jimenez, 2014).
    let turn = 2.0 * PI * fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
    let start = vec2f(cos(turn), sin(turn));
    // The golden angle.
    let golden = mat2x2f(-0.7373688, 0.6754903, -0.6754903, -0.7373688);
    let count = f32(SHADOW_SAMPLES);

    var direction = start;
    var distances = 0.0;
    var casters = 0.0;
    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        let offset = direction * sqrt((f32(i) + 0.5) / count) * widest;
        direction = golden * direction;
        // The outermost texels are empty.
        let texel = clamp((uv + offset) * size, vec2f(0.0), size - 1.0);
        let depth = textureLoad(shadow_distances, vec2i(texel), 0).r;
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
fn environment_light(n: vec3f, v: vec3f, albedo: vec3f, f0: vec3f, roughness: f32) -> vec3f {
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
    let light = reflected * single + soft * (multiple + albedo * (1.0 - single - multiple));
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
    return shade(in, front, false, vec3f(0.0)).color;
}

@fragment
fn fragment_with_light(in: Varyings, @builtin(front_facing) front: bool) -> Shaded {
    return shade(in, front, false, vec3f(0.0));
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
    return shade(rest, front, true, baked).color;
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
    return shade(rest, front, true, baked);
}

// `baked` is the light from a light map, if there is one.
fn shade(in: Varyings, front: bool, has_light_map: bool, baked: vec3f) -> Shaded {
    instance = in.instance;
    let object = &objects[instance];
    let surface = surface_color(in.uv);
    var n = normalize(in.normal);
    var roughness = object.surface.x;
    var metalness = object.surface.y;
    var emissive = object.emissive.rgb;
    var occlusion = 1.0;
    if DETAILED {
        let metallic_roughness = textureSample(
            metallic_roughness_map,
            metallic_roughness_sampler,
            map_uv(in.uv, object.repeats[0].xy),
        );
        roughness *= metallic_roughness.g;
        metalness *= metallic_roughness.b;
        n = bumped(n, in.world, map_uv(in.uv, object.repeats[0].zw));
        let occlusion_uv = map_uv(in.uv, object.repeats[1].xy);
        occlusion = textureSample(occlusion_map, occlusion_sampler, occlusion_uv).r;
        let emissive_uv = map_uv(in.uv, object.repeats[1].zw);
        emissive *= textureSample(emissive_map, emissive_sampler, emissive_uv).rgb;
    }

    var alpha = surface.a;
    if object.detail.y >= 0.0 {
        if alpha < object.detail.y {
            discard;
        }
        alpha = 1.0;
    }
    let color = surface.rgb;
    if object.emissive.w > 0.5 {
        return Shaded(vec4f(color, alpha), vec4f(color, alpha));
    }

    n = select(-n, n, front);
    let v = normalize(frame.eye.xyz - in.world * frame.eye.w);
    roughness = saturate(roughness);
    // Below this, highlights of lights are too small to hit any pixel.
    let highlight = max(roughness, 0.0525);
    let albedo = color * (1.0 - metalness);
    let f0 = mix(vec3f(0.04), color, metalness);

    // A light map knows better than ambient light how much arrives, also in corners.
    let even = select(frame.ambient.rgb * occlusion, baked, has_light_map);
    // What is left for light that is in the map already: shine.
    let shine = select(albedo, vec3f(0.0), has_light_map);
    var radiance = emissive + even * albedo / PI;
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = frame.lights[i];
        let to_light = light.position.xyz - in.world * light.position.w;
        let distance_squared = dot(to_light, to_light);
        let falloff = select(1.0, 1.0 / max(distance_squared, 0.01), light.position.w > 0.5);
        let l = to_light / sqrt(max(distance_squared, 1e-12));
        var visible = 1.0;
        if i32(i) == i32(frame.counts.y) {
            if SHADOW_SAMPLES == 0u {
                visible = shadow(in.world, n);
            } else if dot(n, l) > 0.0 {
                let smooth_n = normalize(in.normal);
                visible = soft_shadow(in.world, select(-smooth_n, smooth_n, front), in.clip.xy);
            }
        }
        let matte = select(albedo, shine, light.color.w > 0.5);
        radiance += light.color.rgb * falloff * visible * direct_light(n, v, l, matte, f0, highlight * highlight);
    }
    if frame.environment.x > 0.0 {
        radiance += occlusion * environment_light(n, v, shine, f0, roughness);
    }
    radiance *= frame.environment.w;
    // Glints can be brighter than half floats go, and would then spread everywhere.
    let light = vec4f(clamp(radiance, vec3f(0.0), vec3f(100.0)), alpha);
    if frame.environment.z > 1.5 {
        radiance = film(radiance);
    } else if frame.environment.z > 0.5 {
        radiance = compress_highlights(radiance);
    }
    return Shaded(vec4f(radiance, alpha), light);
}
