// How much of the light from all around reaches each pixel, going by the depth of what is
// near it (Jimenez et al., "Practical Realtime Strategies for Accurate Indirect Occlusion", 2016).

const PI = 3.14159265358979;
// On either side of a pixel, for each direction.
const STEPS = 4u;

// How often to look, for each pixel.
override SAMPLES = 16u;

struct Settings {
    view_from_clip: mat4x4f,
    // x: how far away things still count, y: how large one unit at distance 1 is, in heights
    // of the picture, z: 1 if things get smaller with distance,
    // w: how much farther to turn the directions, as part of the angle between them.
    reach: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var depths: texture_2d<f32>;
// Only for `fragment_smooth`.
@group(0) @binding(2) var rough: texture_2d<f32>;
// Takes one pixel. WebGL reads depth only through a sampler: see `nearest_sampler` in `lib.rs`.
@group(0) @binding(3) var nearest: sampler;

fn depth_at(pixel: vec2i) -> f32 {
    let at = (vec2f(pixel) + 0.5) / vec2f(textureDimensions(depths));
    return textureSampleLevel(depths, nearest, at, 0.0).r;
}

// One triangle that covers the whole picture.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32((index << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(index & 2u) * 2.0, 0.0, 1.0);
}

fn unproject(at: vec2f, depth: f32) -> vec3f {
    let clip = at / vec2f(textureDimensions(depths)) * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let p = settings.view_from_clip * vec4f(clip, depth, 1.0);
    return p.xyz / p.w;
}

// Where the surface in a pixel is, as seen from the camera.
fn place(pixel: vec2i) -> vec3f {
    return unproject(vec2f(pixel) + 0.5, depth_at(pixel));
}

// How badly the two pixels on one side fit on one surface with this one. Depth changes
// evenly along flat surfaces, however they are seen.
fn misfit(pixel: vec2i, step: vec2i) -> f32 {
    let size = vec2i(textureDimensions(depths));
    let far = pixel + 2 * step;
    if any(far < vec2i(0)) || any(far >= size) {
        let near = pixel + step;
        return select(1.0, 2.0, any(near < vec2i(0)) || any(near >= size));
    }
    let near_depth = depth_at(pixel + step);
    return abs(2.0 * near_depth - depth_at(far) - depth_at(pixel));
}

// The way to the next pixel along the surface.
fn along(pixel: vec2i, centre: vec3f, step: vec2i) -> vec3f {
    if misfit(pixel, -step) < misfit(pixel, step) {
        return centre - place(pixel - step);
    }
    return place(pixel + step) - centre;
}

@fragment
fn fragment_rough(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let depth = depth_at(pixel);
    if depth >= 1.0 {
        return vec4f(1.0);
    }
    let size = vec2i(textureDimensions(depths));
    let centre = unproject(at.xy, depth);
    let n = normalize(cross(along(pixel, centre, vec2i(1, 0)), along(pixel, centre, vec2i(0, -1))));
    let v = normalize(unproject(at.xy, 0.0) - unproject(at.xy, 1.0));
    let reach = settings.reach.x;
    let distance = select(1.0, -centre.z, settings.reach.z > 0.5);
    // Without a limit, what is close to the camera would need more samples.
    let pixels = min(reach * settings.reach.y / distance, 0.25) * f32(size.y);
    if pixels < 1.0 {
        return vec4f(1.0);
    }

    // Each of 4 x 4 pixels looks elsewhere. `fragment_smooth` averages them.
    let turn = f32((((pixel.x + pixel.y) & 3) << 2u) + (pixel.x & 3)) / 16.0;
    let shift = (f32((pixel.y - pixel.x) & 3) + 0.5) / 4.0;
    let slices = max(SAMPLES / (2u * STEPS), 1u);
    var open = 0.0;
    for (var slice = 0u; slice < slices; slice++) {
        let angle = (f32(slice) + turn + settings.reach.w) * PI / f32(slices);
        let direction = vec2f(cos(angle), sin(angle));
        // The normal within the plane through the direction and the camera.
        let across = vec3f(direction, 0.0) - v * dot(vec3f(direction, 0.0), v);
        let axis = normalize(cross(across, v));
        let flat_n = n - axis * dot(n, axis);
        let flat_length = max(length(flat_n), 1e-6);
        let cos_n = clamp(dot(flat_n, v) / flat_length, -1.0, 1.0);
        let tilt = select(-1.0, 1.0, dot(across, flat_n) >= 0.0) * acos(cos_n);
        // The surface itself hides everything below it.
        let lowest = vec2f(cos(tilt - PI / 2.0), cos(tilt + PI / 2.0));
        var horizon = lowest;
        for (var i = 0u; i < STEPS; i++) {
            let t = (f32(i) + shift) / f32(STEPS);
            // Closer together near the pixel, where they matter most.
            let offset = vec2i(round(direction * vec2f(1.0, -1.0) * (1.0 + t * t * pixels)));
            for (var side = 0; side < 2; side++) {
                let other = pixel + offset * (side * 2 - 1);
                if any(other < vec2i(0)) || any(other >= size) {
                    continue;
                }
                let to_other = place(other) - centre;
                let far = length(to_other);
                // Fades out, so that nothing darkens suddenly when it comes near.
                let weight = saturate((reach - far) / (reach * 0.6));
                let height = mix(lowest[side], dot(to_other, v) / max(far, 1e-9), weight);
                horizon[side] = max(horizon[side], height);
            }
        }
        // The light between both horizons, weighted by how directly it arrives.
        let h = vec2f(-acos(clamp(horizon.x, -1.0, 1.0)), acos(clamp(horizon.y, -1.0, 1.0)));
        let arcs = (cos_n + 2.0 * h * sin(tilt) - cos(2.0 * h - tilt)) / 4.0;
        open += flat_length * (arcs.x + arcs.y);
    }
    return vec4f(saturate(open / f32(slices)));
}

// Averages 4 x 4 pixels, but not across edges.
@fragment
fn fragment_smooth(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let last = vec2i(textureDimensions(depths)) - 1;
    let centre = place(pixel);
    let slope = abs(along(pixel, centre, vec2i(1, 0)).z) + abs(along(pixel, centre, vec2i(0, 1)).z);
    let tolerance = 3.0 * slope + 0.005 * abs(centre.z);
    var sum = vec2f(0.0);
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let other = clamp(pixel + vec2i(x, y), vec2i(0), last);
            if abs(place(other).z - centre.z) <= tolerance {
                sum += vec2f(textureLoad(rough, other, 0).r, 1.0);
            }
        }
    }
    return vec4f(sum.x / max(sum.y, 1.0));
}
