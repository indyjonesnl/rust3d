//! How light travels through the room, worked out on the CPU once.
//!
//! rust3d draws hard-edged shadows from one light and nothing that bounces, so this
//! follows light the slow way and keeps the result in textures. Games do the same
//! and call them light maps.

use std::{
    f32::consts::{PI, TAU},
    sync::atomic::{AtomicUsize, Ordering},
};

use rust3d::core::math::{Vec3, Vec3Swizzles as _};

use crate::{
    grid::{Grid, Spot},
    noise::Random,
};

/// Towards the sun.
pub const SUN: Vec3 = Vec3::new(-1.0, 0.36, 0.70);
/// Sunlight on a surface that faces it.
pub const SUNLIGHT: Vec3 = Vec3::new(13.0, 9.6, 6.2);
/// How blurry shadows become with distance: half the sun's width, a bit exaggerated.
const SUN_RADIUS: f32 = 0.0075;

// The room: a box with a window in the wall at the left.
pub const ROOM_MIN: Vec3 = Vec3::new(-1.6, -0.8, -0.44);
const ROOM_MAX: Vec3 = Vec3::new(2.4, 2.0, 2.8);
const ROOM_COLOR: Vec3 = Vec3::new(0.70, 0.68, 0.65);
/// The window's corners, as (Y, Z).
pub const WINDOW: [(f32, f32); 2] = [(0.18, 0.55), (1.38, 1.80)];
/// Half the width of the bars between its panes.
pub const BAR: f32 = 0.016;

/// What light meets on its way.
pub struct Body<'a> {
    pub grid: &'a Grid,
    /// Colours for bounced light, `COLORS` x `COLORS`, from the bottom left.
    pub colors: Vec<Vec3>,
    /// Whether it is part of the room, and hence of what others reflect.
    pub is_room: bool,
}

pub const COLORS: usize = 128;

struct Triangle {
    a: Vec3,
    ab: Vec3,
    ac: Vec3,
    body: u32,
    uvs: [[f32; 2]; 3],
}

struct Node {
    min: Vec3,
    max: Vec3,
    /// First triangle, or the second child; the first child is the next node.
    start: u32,
    /// Number of triangles, or 0 if it has children.
    count: u32,
}

struct Hit<'a> {
    distance: f32,
    triangle: &'a Triangle,
    x: f32,
    y: f32,
}

pub struct World<'a> {
    bodies: Vec<Body<'a>>,
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
    sun: Vec3,
    sun_right: Vec3,
    sun_up: Vec3,
}

/// The light on a spot.
#[derive(Clone, Copy, Default)]
pub struct Light {
    /// Straight from the sun.
    pub sun: Vec3,
    /// From the sky and all surfaces.
    pub soft: Vec3,
    /// Where most comes from, not normalized.
    pub from: Vec3,
    /// How much of the surroundings is not hidden by other objects.
    pub open: f32,
}

impl<'a> World<'a> {
    pub fn new(bodies: Vec<Body<'a>>) -> Self {
        let mut triangles = Vec::new();
        for (index, body) in bodies.iter().enumerate() {
            for corners in body.grid.triangles() {
                let [a, b, c] = corners.map(|i| body.grid.points[i]);
                let uvs = corners.map(|i| body.grid.uv(i));
                triangles.push(Triangle { a, ab: b - a, ac: c - a, body: index as u32, uvs });
            }
        }
        let mut nodes = Vec::new();
        divide(&mut triangles, 0, &mut nodes);
        let sun = SUN.normalize();
        let (sun_right, sun_up) = sun.any_orthonormal_pair();
        Self { bodies, triangles, nodes, sun, sun_right, sun_up }
    }

    /// The nearest triangle in a direction. With `ANY`, whichever is found first.
    fn hit<const ANY: bool>(&self, from: Vec3, towards: Vec3, mut limit: f32) -> Option<Hit<'_>> {
        let inverse = towards.recip();
        let mut nearest = None;
        let mut stack = [0u32; 64];
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let index = stack[depth] as usize;
            let node = &self.nodes[index];
            let (a, b) = ((node.min - from) * inverse, (node.max - from) * inverse);
            let enter = a.min(b).max_element().max(0.0);
            if enter > a.max(b).min_element().min(limit) {
                continue;
            }
            if node.count == 0 {
                stack[depth] = node.start;
                stack[depth + 1] = index as u32 + 1;
                depth += 2;
                continue;
            }
            let range = node.start as usize..(node.start + node.count) as usize;
            for triangle in &self.triangles[range] {
                // Möller and Trumbore's test.
                let p = towards.cross(triangle.ac);
                let scale = triangle.ab.dot(p);
                if scale.abs() < 1e-14 {
                    continue;
                }
                let s = from - triangle.a;
                let x = s.dot(p) / scale;
                let q = s.cross(triangle.ab);
                let y = towards.dot(q) / scale;
                let distance = triangle.ac.dot(q) / scale;
                if x >= 0.0 && y >= 0.0 && x + y <= 1.0 && distance > 0.0 && distance < limit {
                    limit = distance;
                    nearest = Some(Hit { distance, triangle, x, y });
                    if ANY {
                        return nearest;
                    }
                }
            }
        }
        nearest
    }

    fn is_blocked(&self, from: Vec3, towards: Vec3, distance: f32) -> bool {
        self.hit::<true>(from, towards, distance).is_some()
    }

    /// Light that comes straight from the sun and from the window.
    fn direct(&self, at: Vec3, normal: Vec3, random: &mut Random) -> (Vec3, Vec3, Vec3) {
        let mut sun = Vec3::ZERO;
        let (angle, radius) = (random.next() * TAU, random.next().sqrt() * SUN_RADIUS);
        let towards = (self.sun
            + self.sun_right * (angle.cos() * radius)
            + self.sun_up * (angle.sin() * radius))
            .normalize();
        let facing = normal.dot(towards);
        if facing > 0.0 {
            let distance = (ROOM_MIN.x - at.x) / towards.x;
            if is_pane(at + towards * distance) && !self.is_blocked(at, towards, distance) {
                sun = SUNLIGHT * facing;
            }
        }

        let [low, high] = WINDOW;
        let spot = Vec3::new(
            ROOM_MIN.x,
            low.0 + (high.0 - low.0) * random.next(),
            low.1 + (high.1 - low.1) * random.next(),
        );
        let away = spot - at;
        let distance = away.length();
        let direction = away / distance;
        let facing = normal.dot(direction);
        let mut soft = Vec3::ZERO;
        if facing > 0.0 && is_pane(spot) && !self.is_blocked(at, direction, distance) {
            let area = (high.0 - low.0) * (high.1 - low.1);
            let share = facing * -direction.x * area / (distance * distance).max(1e-3);
            soft = sky(direction) * share;
        }
        (sun, soft, direction)
    }

    /// The light that arrives from a direction, and whether an object that is not
    /// part of the room sent it.
    fn arriving(
        &self,
        from: Vec3,
        towards: Vec3,
        bounces: u32,
        random: &mut Random,
    ) -> (Vec3, bool) {
        let (at, normal, color, hidden);
        if let Some(hit) = self.hit::<false>(from, towards, 1e9) {
            let t = hit.triangle;
            let uv = [0, 1].map(|i| {
                t.uvs[0][i] * (1.0 - hit.x - hit.y) + t.uvs[1][i] * hit.x + t.uvs[2][i] * hit.y
            });
            let body = &self.bodies[t.body as usize];
            let [x, y] = uv.map(|c| ((c * COLORS as f32) as usize).min(COLORS - 1));
            color = body.colors[y * COLORS + x];
            let n = t.ab.cross(t.ac).normalize_or(Vec3::Y);
            normal = if n.dot(towards) > 0.0 { -n } else { n };
            at = from + towards * hit.distance;
            hidden = !body.is_room;
        } else {
            let far = Vec3::select(towards.cmpgt(Vec3::ZERO), ROOM_MAX, ROOM_MIN);
            let distances = (far - from) / towards;
            let distance = distances.min_element().max(0.0);
            at = from + towards * distance;
            normal = if distance == distances.x {
                -Vec3::X * towards.x.signum()
            } else if distance == distances.y {
                -Vec3::Y * towards.y.signum()
            } else {
                -Vec3::Z * towards.z.signum()
            };
            if at.x < ROOM_MIN.x + 1e-3 && is_pane(at) {
                // Those who ask for bounced light have counted the window already.
                let light = if bounces == u32::MAX { sky(towards) } else { Vec3::ZERO };
                return (light, false);
            }
            color = ROOM_COLOR;
            hidden = false;
        }
        let bounces = if bounces == u32::MAX { 3 } else { bounces };
        let at = at + normal * 2e-4;
        let (sun, soft, _) = self.direct(at, normal, random);
        let mut light = sun + soft;
        if bounces > 0 {
            light += self.arriving(at, around(normal, random), bounces - 1, random).0 * PI;
        }
        (color / PI * light, hidden)
    }

    /// The light on a surface, averaged over many random paths.
    pub fn light(&self, spot: &Spot, paths: u32, random: &mut Random) -> Light {
        let at = spot.at + spot.normal * 2.5e-4;
        let mut total = Light::default();
        for _ in 0..paths {
            let (sun, sky, window) = self.direct(at, spot.normal, random);
            let towards = around(spot.normal, random);
            let (bounced, hidden) = self.arriving(at, towards, 3, random);
            // Rare paths that are very bright would show as dots.
            let bounced = (bounced * PI).min(Vec3::splat(12.0));
            total.sun += sun;
            total.soft += sky + bounced;
            total.from += self.sun * sun.y + window * sky.y + towards * bounced.y;
            total.open += f32::from(u8::from(!hidden));
        }
        let share = 1.0 / paths as f32;
        Light {
            sun: total.sun * share,
            soft: total.soft * share,
            from: total.from * share,
            open: total.open * share,
        }
    }

    /// What is seen from a point.
    pub fn seen(&self, from: Vec3, towards: Vec3, paths: u32, random: &mut Random) -> Vec3 {
        let sum: Vec3 = (0..paths).map(|_| self.arriving(from, towards, u32::MAX, random).0).sum();
        sum / paths as f32
    }
}

/// A random direction, more often close to the normal.
fn around(normal: Vec3, random: &mut Random) -> Vec3 {
    let (angle, height) = (random.next() * TAU, random.next() * 2.0 - 1.0);
    let radius = (1.0 - height * height).sqrt();
    let on_sphere = Vec3::new(radius * angle.cos(), radius * angle.sin(), height);
    (normal + on_sphere * 0.9999).normalize()
}

fn is_pane(at: Vec3) -> bool {
    let p = at.yz();
    let [low, high] = WINDOW;
    let across = (p.y - low.1) / (high.1 - low.1);
    let up = (p.x - low.0) / (high.0 - low.0);
    let is_bar = |t: f32, bars: f32, size: f32| {
        let nearest = (t * bars).round() / bars;
        (t - nearest).abs() * size < BAR
    };
    (0.0..1.0).contains(&across)
        && (0.0..1.0).contains(&up)
        && !is_bar(across, 2.0, high.1 - low.1)
        && !is_bar(up, 3.0, high.0 - low.0)
}

/// What is outside: a bright sky, and trees below the horizon.
fn sky(towards: Vec3) -> Vec3 {
    let height = crate::noise::smooth(-0.1, 0.35, towards.y);
    Vec3::new(1.3, 1.45, 1.2).lerp(Vec3::new(4.0, 4.9, 6.2), height)
}

/// Sorts triangles into a tree of boxes.
fn divide(triangles: &mut [Triangle], start: u32, nodes: &mut Vec<Node>) {
    let middle = |t: &Triangle| t.a + (t.ab + t.ac) / 3.0;
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let (mut low, mut high) = (min, max);
    for t in triangles.iter() {
        for p in [t.a, t.a + t.ab, t.a + t.ac] {
            (min, max) = (min.min(p), max.max(p));
        }
        (low, high) = (low.min(middle(t)), high.max(middle(t)));
    }
    // Flat boxes would be missed because of rounding.
    let (min, max) = (min - 1e-6, max + 1e-6);
    let index = nodes.len();
    let count = triangles.len();
    nodes.push(Node { min, max, start, count: count as u32 });
    if count <= 4 {
        return;
    }
    let size = high - low;
    let axis = if size.x >= size.max_element() { 0 } else { 1 + usize::from(size.z > size.y) };
    let half = count / 2;
    triangles.select_nth_unstable_by(half, |a, b| middle(a)[axis].total_cmp(&middle(b)[axis]));
    let (left, right) = triangles.split_at_mut(half);
    divide(left, start, nodes);
    nodes[index].start = nodes.len() as u32;
    nodes[index].count = 0;
    divide(right, start + half as u32, nodes);
}

/// Fills a list on all processor cores.
pub fn parallel<T: Send>(count: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let chunk = (count / 2000).clamp(1, 512);
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let work = || {
        let mut done = Vec::new();
        loop {
            let start = next.fetch_add(chunk, Ordering::Relaxed);
            if start >= count {
                return done;
            }
            let part: Vec<T> = (start..(start + chunk).min(count)).map(&make).collect();
            done.push((start, part));
        }
    };
    let mut chunks: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().expect("a thread panicked")).collect()
    });
    chunks.sort_unstable_by_key(|(start, _)| *start);
    chunks.into_iter().flat_map(|(_, chunk)| chunk).collect()
}
