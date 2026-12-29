// What a lens and film do to a finished picture: bloom, vignette and grain.

struct Settings {
    // How strong they are. Bloom is divided by the number of levels.
    bloom: f32,
    vignette: f32,
    grain: f32,
    padding: f32,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var source: texture_2d<f32>;
// Only for `fragment_film`.
@group(0) @binding(3) var glow: texture_2d<f32>;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

// One triangle that covers the whole picture.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Varyings {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Varyings(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn look_up(uv: vec2f, x: f32, y: f32, texel: vec2f) -> vec3f {
    return textureSampleLevel(source, smooth_sampler, uv + vec2f(x, y) * texel, 0.0).rgb;
}

// Half as large. Looks farther than the four pixels that become one, or small lights would
// flicker when they move (Jimenez, 2014).
@fragment
fn fragment_shrink(in: Varyings) -> @location(0) vec4f {
    let t = 1.0 / vec2f(textureDimensions(source));
    let uv = in.uv;
    var sum = look_up(uv, 0.0, 0.0, t) * 0.125;
    sum += (look_up(uv, -1.0, -1.0, t) + look_up(uv, 1.0, -1.0, t)
        + look_up(uv, -1.0, 1.0, t) + look_up(uv, 1.0, 1.0, t)) * 0.125;
    sum += (look_up(uv, 0.0, -2.0, t) + look_up(uv, -2.0, 0.0, t)
        + look_up(uv, 2.0, 0.0, t) + look_up(uv, 0.0, 2.0, t)) * 0.0625;
    sum += (look_up(uv, -2.0, -2.0, t) + look_up(uv, 2.0, -2.0, t)
        + look_up(uv, -2.0, 2.0, t) + look_up(uv, 2.0, 2.0, t)) * 0.03125;
    return vec4f(sum, 1.0);
}

// Twice as large and smooth, to add to the next level.
@fragment
fn fragment_grow(in: Varyings) -> @location(0) vec4f {
    let t = 1.0 / vec2f(textureDimensions(source));
    let uv = in.uv;
    var sum = look_up(uv, 0.0, 0.0, t) * 0.25;
    sum += (look_up(uv, 0.0, -1.0, t) + look_up(uv, -1.0, 0.0, t)
        + look_up(uv, 1.0, 0.0, t) + look_up(uv, 0.0, 1.0, t)) * 0.125;
    sum += (look_up(uv, -1.0, -1.0, t) + look_up(uv, 1.0, -1.0, t)
        + look_up(uv, -1.0, 1.0, t) + look_up(uv, 1.0, 1.0, t)) * 0.0625;
    return vec4f(sum, 1.0);
}

// Mixes the bits of a number (PCG). In integers, so that all drivers agree.
fn scramble(x: u32) -> u32 {
    let state = x * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn encode(c: vec3f) -> vec3f {
    return select(1.055 * pow(max(c, vec3f(1e-6)), vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

fn decode(c: vec3f) -> vec3f {
    return select(pow((max(c, vec3f(0.0)) + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

@fragment
fn fragment_film(in: Varyings) -> @location(0) vec4f {
    let pixel = vec2i(in.clip.xy);
    var color = textureLoad(source, pixel, 0).rgb;
    if settings.bloom > 0.0 {
        // Light that is added gets ever closer to white, but never beyond it.
        let light = textureSampleLevel(glow, smooth_sampler, in.uv, 0.0).rgb * settings.bloom;
        color = 1.0 - (1.0 - color) * exp(-light);
    }
    let from_centre = in.uv - 0.5;
    color *= 1.0 - settings.vignette * 2.0 * dot(from_centre, from_centre);
    if settings.grain > 0.0 {
        // The sum of two is most often near the middle.
        let first = scramble(u32(pixel.x) + scramble(u32(pixel.y)));
        let numbers = f32(first >> 16u) + f32(scramble(first) >> 16u);
        color = decode(encode(color) + (numbers / 65535.0 - 1.0) * settings.grain);
    }
    return vec4f(color, 1.0);
}
