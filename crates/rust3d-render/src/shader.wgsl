// One shader for every material: metallic-roughness shading with the same
// formulas and light units as three.js's MeshStandardMaterial, minus
// environment maps.

const PI = 3.14159265358979;
const MAX_LIGHTS = 16u;

// Whether there are textures other than of colour. Skipping those saves time.
override DETAILED = false;

struct Light {
    // xyz: towards the light (w = 0) or its position (w = 1).
    position: vec4f,
    color: vec4f,
}

struct Frame {
    clip_from_world: mat4x4f,
    // xyz: camera position (w = 1), or towards an orthographic camera (w = 0).
    eye: vec4f,
    ambient: vec4f,
    // x: number of lights, y: which of them casts shadows (or -1),
    // z: how far to move along the normal before looking up a shadow.
    counts: vec4f,
    // To the shadow map's clip space.
    shadow_from_world: mat4x4f,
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
    // strength of the normal map; opacity below which to draw nothing, or -1 to blend
    detail: vec4f,
    // how often the other maps repeat: metallic-roughness and normal, occlusion and emissive
    repeats: array<vec4f, 2>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> object: Object;

@group(2) @binding(0) var shadow_map: texture_depth_2d;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;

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

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
}

@vertex
fn vertex(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
) -> Varyings {
    let world = object.world_from_local * vec4f(position, 1.0);
    let normal_matrix = mat3x3f(object.normal_x.xyz, object.normal_y.xyz, object.normal_z.xyz);
    return Varyings(frame.clip_from_world * world, world.xyz, normal_matrix * normal, uv);
}

fn shadow_clip(position: vec3f) -> vec4f {
    return frame.shadow_from_world * object.world_from_local * vec4f(position, 1.0);
}

@vertex
fn vertex_shadow(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return shadow_clip(position);
}

struct CutoutVaryings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vertex_shadow_cutout(@location(0) position: vec3f, @location(2) uv: vec2f) -> CutoutVaryings {
    return CutoutVaryings(shadow_clip(position), uv);
}

@fragment
fn fragment_shadow_cutout(in: CutoutVaryings) {
    if surface_color(in.uv).a < object.detail.y {
        discard;
    }
}

// Where in an image to look. Texture coordinates start at the bottom left,
// images at the top left.
fn map_uv(uv: vec2f, repeat: vec2f) -> vec2f {
    return vec2f(0.0, 1.0) + uv * repeat * vec2f(1.0, -1.0);
}

fn surface_color(uv: vec2f) -> vec4f {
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
    let tilt = (tangent * texel.x + bitangent * texel.y) * object.detail.x / sqrt(longest);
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

@fragment
fn fragment(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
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
        return vec4f(color, alpha);
    }

    n = select(-n, n, front);
    let v = normalize(frame.eye.xyz - in.world * frame.eye.w);
    // Below this roughness, highlights are too small to hit any pixel.
    roughness = clamp(roughness, 0.0525, 1.0);
    let albedo = color * (1.0 - metalness);
    let f0 = mix(vec3f(0.04), color, metalness);

    var radiance = emissive + frame.ambient.rgb * occlusion * albedo / PI;
    for (var i = 0u; i < u32(frame.counts.x); i++) {
        let light = frame.lights[i];
        let to_light = light.position.xyz - in.world * light.position.w;
        let distance_squared = dot(to_light, to_light);
        let falloff = select(1.0, 1.0 / max(distance_squared, 0.01), light.position.w > 0.5);
        let l = to_light / sqrt(max(distance_squared, 1e-12));
        var visible = 1.0;
        if i32(i) == i32(frame.counts.y) {
            visible = shadow(in.world, n);
        }
        radiance += light.color.rgb * falloff * visible * direct_light(n, v, l, albedo, f0, roughness * roughness);
    }
    return vec4f(radiance, alpha);
}
