//! Repeatable randomness: numbers, and patterns that look natural.

use rust3d::core::math::Vec3;

/// A small, fast generator of numbers from 0 to 1.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d)
    }

    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h = (h ^ (h >> 15)).wrapping_mul(0x27d4_eb2d);
    h ^ (h >> 16)
}

fn hash01(x: i32, y: i32, z: i32) -> f32 {
    (hash(x, y, z) >> 8) as f32 / (1 << 24) as f32
}

/// One random number for every whole number.
pub fn pick(index: i32, salt: i32) -> f32 {
    hash01(index, salt, 77)
}

/// 0 before `from`, 1 after `to`, smooth in between.
pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth random hills, from -1 to 1, about one for every unit.
pub fn noise(p: Vec3) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    let mut sum = 0.0;
    for corner in 0..8 {
        let (i, j, k) = (corner & 1, corner >> 1 & 1, corner >> 2);
        let towards = f - Vec3::new(i as f32, j as f32, k as f32);
        let h = hash(x + i, y + j, z + k);
        // One of twelve directions to the edges of a cube.
        let (a, b) = match h % 3 {
            0 => (towards.x, towards.y),
            1 => (towards.y, towards.z),
            _ => (towards.z, towards.x),
        };
        let slope = if h & 16 == 0 { a } else { -a } + if h & 32 == 0 { b } else { -b };
        let weight = |bit: i32, w: f32| if bit == 1 { w } else { 1.0 - w };
        sum += slope * weight(i, w.x) * weight(j, w.y) * weight(k, w.z);
    }
    sum
}

/// Noise with ever finer detail.
pub fn fbm(mut p: Vec3, octaves: u32) -> f32 {
    let (mut sum, mut size) = (0.0, 0.5);
    for _ in 0..octaves {
        sum += size * noise(p);
        p = p * 2.03 + Vec3::new(17.1, 9.2, 5.7);
        size *= 0.5;
    }
    sum
}

/// Distance to the nearest of randomly scattered points, about one in every
/// unit cube, and a random number that belongs to that point.
pub fn cells(p: Vec3) -> (f32, f32) {
    let cell = p.floor();
    let mut nearest = (9.0, 0.0);
    for i in -1..=1 {
        for j in -1..=1 {
            for k in -1..=1 {
                let c = cell + Vec3::new(i as f32, j as f32, k as f32);
                let (x, y, z) = (c.x as i32, c.y as i32, c.z as i32);
                let at =
                    c + Vec3::new(hash01(x, y, z), hash01(x + 71, y, z), hash01(x, y + 113, z));
                let distance = at.distance_squared(p);
                if distance < nearest.0 {
                    nearest = (distance, hash01(x, y, z + 59));
                }
            }
        }
    }
    (nearest.0.sqrt(), nearest.1)
}
