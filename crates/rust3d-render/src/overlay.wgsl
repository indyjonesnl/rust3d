// Draws the items of an overlay. Every item is a rectangle, and the fragment shader works out
// how much of each pixel is covered. Positions are pixels from the top left. Must match
// `Instance` in overlay.rs.

struct View {
    size: vec2f,
    padding: vec2f,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var glyphs: texture_2d_array<f32>;
@group(0) @binding(3) var images: texture_2d_array<f32>;
// An image too large for `images`.
@group(1) @binding(0) var picture: texture_2d<f32>;

const SHAPE: u32 = 0u;
const SHADOW: u32 = 1u;
const GLYPH: u32 = 2u;
const IMAGE: u32 = 3u;
const PICTURE: u32 = 4u;

struct Instance {
    // What to draw to: left, top, right, bottom.
    @location(0) area: vec4f,
    // The item: left, top, right, bottom.
    @location(1) box: vec4f,
    // Top left, top right, bottom right, bottom left.
    @location(2) radii: vec4f,
    // Colours are multiplied by their opacity.
    @location(3) color: vec4f,
    // Shapes: colour of the border. Shadows: standard deviation, spread, and whether to leave
    // out what is under the shape.
    @location(4) border: vec4f,
    // Glyphs and images: left, top, width and height in the texture, in texels. Shadows: the
    // shape, as `box`.
    @location(5) source: vec4f,
    // Left, top, right, bottom.
    @location(6) clip: vec4f,
    // What it is; page of the atlas; shapes: width of the border, glyphs: how light the text
    // is, images: level of detail, or -1 for sharp pixels.
    @location(7) settings: vec4f,
}

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) box: vec4f,
    @location(1) @interpolate(flat) radii: vec4f,
    @location(2) @interpolate(flat) color: vec4f,
    @location(3) @interpolate(flat) border: vec4f,
    @location(4) @interpolate(flat) source: vec4f,
    @location(5) @interpolate(flat) clip: vec4f,
    @location(6) @interpolate(flat) settings: vec4f,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32, in: Instance) -> Varyings {
    // The corners of a strip of two triangles.
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let pixel = mix(in.area.xy, in.area.zw, corner);
    var out: Varyings;
    out.position = vec4f(pixel / view.size * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
    out.box = in.box;
    out.radii = in.radii;
    out.color = in.color;
    out.border = in.border;
    out.source = in.source;
    out.clip = in.clip;
    out.settings = in.settings;
    return out;
}

// How much of the pixel around a point is in a rectangle. Exact.
fn box_coverage(point: vec2f, box: vec4f) -> f32 {
    let sides = clamp(min(point + 0.5, box.zw) - max(point - 0.5, box.xy), vec2f(0.0), vec2f(1.0));
    return sides.x * sides.y;
}

fn radius_at(from_centre: vec2f, radii: vec4f) -> f32 {
    let side = select(radii.xw, radii.yz, from_centre.x > 0.0);
    return select(side.x, side.y, from_centre.y > 0.0);
}

// How much of the pixel around a point is in a rounded rectangle, by the distance to the edge.
fn coverage(point: vec2f, box: vec4f, radii: vec4f) -> f32 {
    let from_centre = point - (box.xy + box.zw) * 0.5;
    let radius = radius_at(from_centre, radii);
    let corner = abs(from_centre) - (box.zw - box.xy) * 0.5 + radius;
    let distance = min(max(corner.x, corner.y), 0.0) + length(max(corner, vec2f(0.0))) - radius;
    // The distance is wrong for what is narrower than a pixel.
    return min(clamp(0.5 - distance, 0.0, 1.0), box_coverage(point, box));
}

fn error_function(x: vec2f) -> vec2f {
    let a = abs(x);
    var sum = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    sum *= sum;
    return sign(x) - sign(x) / (sum * sum);
}

// A rounded rectangle after a Gaussian blur: exact from left to right, and the sum of four
// samples from top to bottom (Evan Wallace, "Fast Rounded Rectangle Shadows").
fn blurred(point: vec2f, box: vec4f, radii: vec4f, deviation: f32) -> f32 {
    let half_size = (box.zw - box.xy) * 0.5;
    let p = point - (box.xy + box.zw) * 0.5;
    let start = clamp(-3.0 * deviation, p.y - half_size.y, p.y + half_size.y);
    let end = clamp(3.0 * deviation, p.y - half_size.y, p.y + half_size.y);
    let step = (end - start) / 4.0;
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let y = start + step * (f32(i) + 0.5);
        let row = p.y - y;
        // How far this row reaches to the left and to the right.
        let radius = select(radii.xy, radii.wz, row > 0.0);
        let beyond = min(half_size.y - radius - abs(row), vec2f(0.0));
        let reach = half_size.x - radius + sqrt(max(radius * radius - beyond * beyond, vec2f(0.0)));
        let ends = error_function((p.x + vec2f(-reach.y, reach.x)) * sqrt(0.5) / deviation);
        let weight = exp(-y * y / (2.0 * deviation * deviation)) / (sqrt(6.2831853) * deviation);
        sum += (ends.y - ends.x) * 0.5 * weight * step;
    }
    return sum;
}

fn decode(c: f32) -> f32 {
    return select(pow((c + 0.055) / 1.055, 2.4), c / 12.92, c <= 0.04045);
}

// Light adds up linearly, which makes dark text look thin and light text heavy. This gives
// dark text on white the weight it has in browsers, and light text some of that.
fn text_coverage(c: f32, lightness: f32) -> f32 {
    return mix(1.0 - decode(1.0 - c), (c + decode(c)) * 0.5, lightness);
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4f {
    let point = in.position.xy;
    let kind = u32(in.settings.x + 0.5);
    let page = i32(in.settings.y + 0.5);
    let detail = in.settings.z;
    var color = in.color;
    if kind == GLYPH {
        let texel = vec2i(floor(point - in.box.xy) + in.source.xy);
        color *= text_coverage(textureLoad(glyphs, texel, page, 0).r, detail);
    } else if kind == SHAPE {
        let outer = coverage(point, in.box, in.radii);
        if detail > 0.0 {
            let inside = vec4f(in.box.xy + detail, in.box.zw - detail);
            let inner = min(coverage(point, inside, max(in.radii - detail, vec4f(0.0))), outer);
            color = in.color * inner + in.border * (outer - inner);
        } else {
            color *= outer;
        }
    } else if kind == SHADOW {
        let deviation = in.border.x;
        if deviation < 0.3 {
            color *= coverage(point, in.box, in.radii);
        } else {
            color *= blurred(point, in.box, in.radii, deviation);
        }
        let radii = max(in.radii - in.border.y, vec4f(0.0));
        color *= 1.0 - in.border.z * coverage(point, in.source, radii);
    } else {
        let part = clamp((point - in.box.xy) / (in.box.zw - in.box.xy), vec2f(0.0), vec2f(1.0));
        var texel = in.source.xy + part * in.source.zw;
        if detail < 0.0 {
            texel = clamp(floor(texel), in.source.xy, in.source.xy + in.source.zw - 1.0) + 0.5;
        }
        let level = max(detail, 0.0);
        if kind == IMAGE {
            let uv = texel / vec2f(textureDimensions(images));
            color *= textureSampleLevel(images, smooth_sampler, uv, page, level);
        } else {
            let uv = texel / vec2f(textureDimensions(picture));
            color *= textureSampleLevel(picture, smooth_sampler, uv, level);
        }
        color *= coverage(point, in.box, in.radii);
    }
    return color * box_coverage(point, in.clip);
}
