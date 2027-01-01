// Averages many pictures of one scene.

// The sums so far. The fourth number of `colors` is how much those count together, that of
// `lights` how many there are.
@group(0) @binding(0) var colors: texture_2d<f32>;
@group(0) @binding(1) var lights: texture_2d<f32>;
// The next picture: as it is shown, and the light behind that. Only for `fragment_add`.
@group(0) @binding(2) var color: texture_2d<f32>;
@group(0) @binding(3) var light: texture_2d<f32>;

// Two pictures of the same kind: sums, or their averages.
struct Pair {
    @location(0) color: vec4f,
    @location(1) light: vec4f,
}

// One triangle that covers the whole picture.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32((index << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(index & 2u) * 2.0, 0.0, 1.0);
}

@fragment
fn fragment_add(@builtin(position) at: vec4f) -> Pair {
    let pixel = vec2i(at.xy);
    let bright = textureLoad(light, pixel, 0).rgb;
    // What is brighter than white counts more, so that lamps stay bright when they are blurred.
    // Must match `look_up` in `lens.wgsl`.
    let weight = clamp(max(bright.r, max(bright.g, bright.b)), 1.0, 32.0);
    return Pair(
        textureLoad(colors, pixel, 0) + vec4f(textureLoad(color, pixel, 0).rgb * weight, weight),
        textureLoad(lights, pixel, 0) + vec4f(bright, 1.0),
    );
}

@fragment
fn fragment_average(@builtin(position) at: vec4f) -> Pair {
    let pixel = vec2i(at.xy);
    let color_sum = textureLoad(colors, pixel, 0);
    let light_sum = textureLoad(lights, pixel, 0);
    return Pair(
        vec4f(color_sum.rgb / color_sum.w, 1.0),
        vec4f(light_sum.rgb / light_sum.w, 1.0),
    );
}
