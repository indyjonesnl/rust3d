// Blurs what is out of focus, in a finished picture. For every pixel, looks around for what
// spreads to it: things at its own distance, and nearer ones that cover it.

// How often to look, for each pixel.
override SAMPLES = 32u;

const PI = 3.14159265358979;
const GOLDEN_TURN = mat2x2f(-0.7373688, 0.6754903, -0.6754903, -0.7373688);

struct Settings {
    // Turns depth into distance: see `blur_at`.
    distance: vec4f,
    // x: how many pixels something blurs for each unit between its and the focus's 1 / distance,
    // y: 1 / the distance of the focus, z: how much it blurs at most, w: how many pixels wide
    // those of `tiles` are.
    lens: vec4f,
}

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var depths: texture_2d<f32>;
// The picture as it is shown, and the light behind that, which can be brighter than white.
@group(0) @binding(2) var color: texture_2d<f32>;
@group(0) @binding(3) var light: texture_2d<f32>;
// What `fragment_gather`, `fragment_tiles`, `fragment_blur` and `fragment_rows` made.
@group(0) @binding(4) var gathered: texture_2d<f32>;
@group(0) @binding(5) var tiles: texture_2d<f32>;
@group(0) @binding(6) var rough: texture_2d<f32>;
@group(0) @binding(7) var rows: texture_2d<f32>;
// Takes one pixel. WebGL reads depth only through a sampler: see `nearest_sampler` in `lib.rs`.
@group(0) @binding(8) var nearest: sampler;

// As opacity, `rough` has how many pixels what it shows is blurred, divided by this.
const MOST_ROUGH = 16.0;

// One triangle that covers the whole picture.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32((index << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(index & 2u) * 2.0, 0.0, 1.0);
}

// All that the blur needs to know about a pixel, so that it has to look up only one thing each
// time: its colour, multiplied with how much that counts, and as the fourth number the radius
// over which it spreads, in pixels. That is negative in front of the focus. What is brighter than
// white counts more, so that lamps stay bright when they are blurred. Must match `photo.wgsl`.
@fragment
fn fragment_gather(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let depth = textureSampleLevel(depths, nearest, at.xy / vec2f(textureDimensions(depths)), 0.0).r;
    let d = settings.distance;
    // The background is infinitely far away.
    let nearness = select(-(d.z * depth + d.w) / (d.x * depth + d.y), 0.0, depth >= 1.0);
    let most = settings.lens.z;
    let blur = clamp((settings.lens.y - nearness) * settings.lens.x, -most, most);
    let bright = textureLoad(light, pixel, 0).rgb;
    let weight = clamp(max(bright.r, max(bright.g, bright.b)), 1.0, 32.0);
    return vec4f(textureLoad(color, pixel, 0).rgb * weight, blur);
}

fn weighted(pixel: vec4f) -> vec4f {
    // What counts more than white is about as bright as white.
    return vec4f(pixel.rgb, max(1.0, max(pixel.r, max(pixel.g, pixel.b))));
}

// How much anything in each square blurs at most, and the nearest thing. First for each row of a
// square and then for all of it, because one pixel that looks up thousands is slow.
@fragment
fn fragment_rows(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let width = i32(textureDimensions(gathered).x);
    let side = i32(settings.lens.w);
    let start = i32(at.x) * side;
    var found = vec2f(0.0, settings.lens.z);
    for (var x = start; x < min(start + side, width); x++) {
        let blur = textureLoad(gathered, vec2i(x, i32(at.y)), 0).a;
        found = vec2f(max(found.x, abs(blur)), min(found.y, blur));
    }
    return vec4f(found, 0.0, 1.0);
}

@fragment
fn fragment_tiles(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let height = i32(textureDimensions(rows).y);
    let side = i32(settings.lens.w);
    let start = i32(at.y) * side;
    var found = vec2f(0.0, settings.lens.z);
    for (var y = start; y < min(start + side, height); y++) {
        let row = textureLoad(rows, vec2i(i32(at.x), y), 0).rg;
        found = vec2f(max(found.x, row.x), min(found.y, row.y));
    }
    return vec4f(found, 0.0, 1.0);
}

// How often to look within a radius. Small circles have few pixels.
fn count_for(radius: f32) -> u32 {
    return clamp(u32(ceil(radius * radius)), 4u, max(SAMPLES / 2u, 4u));
}

@fragment
fn fragment_blur(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let size = vec2i(textureDimensions(gathered));
    let sharp = textureLoad(color, pixel, 0);
    let last_tile = vec2i(textureDimensions(tiles)) - 1;
    let tile = pixel / i32(settings.lens.w);
    var widest = 0.0;
    var closest = settings.lens.z;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let other = clamp(tile + vec2i(x, y), vec2i(0), last_tile);
            let found = textureLoad(tiles, other, 0);
            widest = max(widest, found.r);
            closest = min(closest, found.g);
        }
    }
    if widest < 0.5 {
        return vec4f(sharp.rgb, 0.0);
    }

    let here = textureLoad(gathered, pixel, 0);
    let blur = here.a;
    // Each of 4 x 4 pixels looks elsewhere. `fragment_smooth` averages them.
    let turn = 2.0 * PI * f32((((pixel.x + pixel.y) & 3) << 2u) + (pixel.x & 3)) / 16.0;
    let shift = (f32((pixel.y - pixel.x) & 3) + 0.5) / 4.0;
    let first = vec2f(cos(turn), sin(turn));

    // What is as far away as this, or farther. The latter is hidden by this, so nobody knows
    // what is really behind, but it looks as if the edge lets it through.
    let count = count_for(abs(blur));
    // The pixel itself is only a small part of a large circle.
    var seen = min(1.0, f32(count) / (PI * max(blur * blur, 1e-6)));
    var own = weighted(here) * seen;
    if abs(blur) >= 0.5 {
        var direction = first;
        for (var i = 0u; i < count; i++) {
            let to = at.xy + direction * sqrt((f32(i) + shift) / f32(count)) * abs(blur);
            direction = GOLDEN_TURN * direction;
            let other = textureLoad(gathered, clamp(vec2i(to), vec2i(0), size - 1), 0);
            let share = 1.0 - saturate(blur - other.a - 1.0);
            own += weighted(other) * share;
            seen += share;
        }
    }

    // What is nearer, and blurred far enough to reach this pixel. Each time, this looks at a
    // part of a ring; it covers as much as that is of the area that it spreads over.
    var near = vec4f(0.0);
    var covered = 0.0;
    var near_spread = 0.0;
    var direction = GOLDEN_TURN * first;
    let near_count = select(0u, count_for(widest), blur - closest > 1.0);
    for (var i = 0u; i < near_count; i++) {
        let radius = (f32(i) + shift) / f32(near_count) * widest;
        let to = at.xy + direction * radius;
        direction = GOLDEN_TURN * direction;
        let other = textureLoad(gathered, clamp(vec2i(to), vec2i(0), size - 1), 0);
        // What is sharp does not spread.
        let nearer = saturate(blur - other.a - 1.0) * saturate(abs(other.a) * 2.0 - 1.0);
        let spread = max(abs(other.a), 0.5);
        let reaches = saturate(spread - radius + 0.5);
        let share = nearer * reaches * 2.0 * radius * widest / f32(near_count) / (spread * spread);
        near += weighted(other) * share;
        covered += share;
        near_spread += spread * share;
    }
    var mixed = own / seen;
    var rough_width = abs(blur);
    if covered > 0.0 {
        mixed = mix(mixed, near / covered, saturate(covered));
        rough_width = mix(rough_width, near_spread / covered, saturate(covered));
    }

    // Next to something nearer and sharp, a pixel may show some of that too. Keeps such smooth
    // edges as they are.
    var edge = 0.0;
    for (var i = 0; i < 4; i++) {
        let side = vec2i(select(0, 1 - i, i % 2 == 0), select(0, 2 - i, i % 2 == 1));
        let other_blur = textureLoad(gathered, clamp(pixel + side, vec2i(0), size - 1), 0).a;
        edge = max(edge, saturate(blur - other_blur - 1.0) * saturate(2.0 - abs(other_blur)));
    }
    let shown = mix(mixed.rgb / mixed.w, sharp.rgb, edge);
    return vec4f(shown, rough_width * (1.0 - edge) / MOST_ROUGH);
}

// Averages what is blurred over 4 x 4 pixels, so that every direction counts once.
@fragment
fn fragment_smooth(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let centre = textureLoad(rough, pixel, 0);
    let strength = saturate(centre.a * MOST_ROUGH / 2.0 - 0.5);
    if strength == 0.0 {
        return vec4f(centre.rgb, 1.0);
    }
    let last = vec2i(textureDimensions(rough)) - 1;
    var sum = vec4f(0.0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let other = textureLoad(rough, clamp(pixel + vec2i(x, y), vec2i(0), last), 0);
            // Half at the ends, which makes four. Nothing from what is sharp.
            let share = select(1.0, 0.5, abs(x) == 2) * select(1.0, 0.5, abs(y) == 2)
                * saturate(other.a * MOST_ROUGH / 2.0 - 0.5);
            sum += vec4f(other.rgb, 1.0) * share;
        }
    }
    return vec4f(mix(centre.rgb, sum.rgb / sum.w, strength), 1.0);
}
