//! What is on the table: shapes, colours and wear, all made from numbers.

use std::f32::consts::{PI, TAU};

use rust3d::core::math::{Quat, Vec3};

use crate::{
    bake::{Surface, Thing},
    grid::Grid,
    light::ROOM_MIN,
    noise::{cells, fbm, noise, pick, smooth},
};

fn rgb(hex: u32) -> Vec3 {
    let c = rust3d::core::Color::hex(hex);
    Vec3::new(c.r, c.g, c.b)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn all() -> Vec<Thing> {
    let mut things = vec![table(), wall(), cloth(), vase(), bowl(), cup()];
    things.extend(fruit());
    things.extend(eucalyptus());
    things
}

/// Old oak boards.
fn table() -> Thing {
    let (width, depth) = (1.7, 1.32);
    let back = -0.42;
    let grid =
        Grid::new(17, 13, |u, v| Vec3::new((u - 0.5) * width, 0.0, back + depth * (1.0 - v)));
    let mut thing = Thing::new("table", grid, [4096, 3180], [900, 700], move |spot| {
        const BOARD: f32 = 0.155;
        let (x, across) = (spot.at.x, (spot.at.z + 0.047) / BOARD);
        let board = across.floor();
        let seed = pick(board as i32, 3) * 50.0;
        // From the middle of this board, in metres.
        let z = (across - board - 0.5) * BOARD;
        let edge = BOARD * 0.5 - z.abs();

        // A board is a slice of a trunk, whose rings are never quite round.
        let sway = fbm(Vec3::new(x * 1.7, z * 5.0, seed), 3) * 0.05;
        let heart = (pick(board as i32, 9) - 0.5) * 0.12;
        let deep =
            0.028 + 0.035 * pick(board as i32, 5) + 0.03 * noise(Vec3::new(x * 0.9, seed, 3.0));
        let ring = ((z - heart + sway).hypot(deep)
            + 0.002 * fbm(Vec3::new(x * 9.0, z * 60.0, seed), 3))
            * 210.0;
        let year = ring.fract();
        let late = smooth(0.35, 0.93, year) * (1.0 - smooth(0.93, 1.0, year));
        let late = late * mix(0.55, 1.0, pick(ring.floor() as i32, 12));
        // Pores are short dark dashes along the grain.
        let fibre = noise(Vec3::new(x * 22.0, z * 1500.0, seed));
        let pore = smooth(0.22, 0.55, noise(Vec3::new(x * 45.0, z * 1050.0, seed + 8.0)))
            * mix(1.0, 0.45, late);
        let stain = fbm(Vec3::new(x * 3.5, z * 9.0, seed + 30.0), 4);
        let wear = fbm(Vec3::new(x * 7.0, spot.at.z * 7.0, 4.0), 4);

        let mut color = rgb(0xa98760).lerp(rgb(0x5f3f27), late * 0.9);
        color *= 1.0 + 0.22 * fibre + 0.70 * stain + 0.25 * (pick(board as i32, 7) - 0.5);
        color *= 1.0 - 0.6 * pore;
        // Dirt gathers where boards meet.
        let gap = 0.0011 + 0.0006 * noise(Vec3::new(x * 12.0, board, 0.0));
        let ragged = edge + 0.0004 * noise(Vec3::new(x * 160.0, board, 2.0));
        let open = 1.0 - smooth(gap * 0.6, gap * 1.3, ragged);
        color *= mix(1.0, 0.75, 1.0 - smooth(0.0, 0.012, edge));
        color *= mix(1.0, 0.06, open);
        // Scratches, each its own way.
        let bend = noise(Vec3::new(x * 3.0, spot.at.z * 3.0, 9.0)) * 0.05;
        let scratch = |angle: f32, salt: f32| {
            let (along, side) = (
                x * angle.cos() + spot.at.z * angle.sin(),
                spot.at.z * angle.cos() - x * angle.sin() + bend,
            );
            let line = noise(Vec3::new(along * 9.0, side * 420.0, salt));
            smooth(0.62, 0.75, line)
        };
        let scratched = scratch(0.5, 1.0).max(scratch(-0.8, 5.0)).max(scratch(1.3, 7.0));
        color *= 1.0 + 0.22 * scratched;
        // The ring a wet glass left behind.
        let glass = (spot.at.x + 0.02).hypot(spot.at.z - 0.26);
        let mark = (1.0 - smooth(0.0, 0.0022, (glass - 0.034).abs()))
            * smooth(-0.35, 0.2, noise(spot.at * 38.0));
        color *= 1.0 - 0.28 * mark;

        Surface {
            color: color.clamp(Vec3::ZERO, Vec3::splat(0.9)),
            roughness: (0.47 + 0.5 * wear + 0.16 * pore + 0.4 * open - 0.05 * late
                + 0.1 * scratched)
                .clamp(0.27, 1.0),
            height: 0.00005 * late - 0.00009 * pore + 0.00003 * fibre
                - 0.0018 * open
                - 0.0006 * (1.0 - smooth(0.0, 0.004, edge))
                - 0.00004 * scratched
                + 0.0009 * noise(Vec3::new(x * 9.0, z * 28.0, seed)),
        }
    });
    thing.is_room = true;
    thing
}

/// Lime plaster, put on with a trowel.
fn wall() -> Thing {
    let grid = Grid::new(16, 8, |u, v| {
        Vec3::new(mix(-1.3, 1.3, u), mix(-0.02, 1.0, v), ROOM_MIN.z + 0.02)
    });
    let mut thing = Thing::new("wall", grid, [2048, 804], [900, 352], |spot| {
        let p = spot.at;
        let cloud = fbm(p * 4.0, 5);
        let sweep = fbm(Vec3::new(p.x * 9.0 + p.y * 5.0, p.y * 26.0, 1.0), 4);
        let color = rgb(0xb3a899) * (1.0 + 0.28 * cloud + 0.10 * sweep);
        Surface { color, roughness: 0.93, height: 0.0011 * sweep + 0.0007 * fbm(p * 60.0, 3) }
    });
    thing.is_room = true;
    thing
}

const BOWL: Vec3 = Vec3::new(0.115, 0.0035, -0.035);

/// A linen napkin with two woven stripes, and creases where it was folded.
fn cloth() -> Thing {
    let (width, depth) = (0.40, 0.30);
    let turn = Quat::from_rotation_y(0.24);
    let centre = Vec3::new(0.115, 0.0, 0.035);
    let folds = |p: Vec3| {
        // Where it starts, its direction, its length, width and height.
        const FOLDS: [(f32, f32, f32, f32, f32, f32); 6] = [
            (-0.200, 0.085, 0.32, 0.19, 0.013, 0.009),
            (-0.120, 0.150, 0.75, 0.16, 0.012, 0.010),
            (0.020, 0.150, 1.95, 0.17, 0.014, 0.010),
            (0.150, 0.150, 2.45, 0.20, 0.011, 0.007),
            (0.200, 0.020, 2.95, 0.15, 0.012, 0.009),
            (-0.200, -0.060, 0.05, 0.13, 0.012, 0.008),
        ];
        let mut height = 0.0;
        for (x, z, angle, length, width, tall) in FOLDS {
            let (dx, dz) = (p.x - x, z - p.z);
            let along = dx * angle.cos() + dz * angle.sin();
            let side =
                dz * angle.cos() - dx * angle.sin() + 0.010 * (along * 26.0 + x * 90.0).sin();
            let fade = smooth(length, 0.0, along) * smooth(-0.08, 0.02, along);
            // One flank is steeper, as cloth leans over.
            let width =
                width * if side > 0.0 { 0.75 } else { 1.5 } * (1.0 + 2.0 * along.max(0.0) / length);
            height += tall * fade * (-(side / width).powi(2)).exp();
        }
        // It was ironed and folded in three and in two, which still shows.
        let crease = |distance: f32| (-distance.abs() / 0.007).exp();
        height += 0.0022 * (crease(p.x - width / 6.0) + crease(p.x + width / 6.0) + crease(p.z));
        height + 0.0022 * (0.5 + noise(p * 15.0))
    };
    let grid = Grid::new(420, 320, move |u, v| {
        let edge = u.min(1.0 - u).min((v.min(1.0 - v)) * depth / width) * width;
        let p = Vec3::new((u - 0.5) * width, 0.0, (0.5 - v) * depth);
        // Hems are never straight.
        let wave = Vec3::new(noise(p * 14.0), 0.0, noise(p * 14.0 + 40.0)) * 0.009;
        let at = turn * (p + wave) + centre;
        // The bowl and the lemon press it flat.
        let pressed = smooth(0.058, 0.115, (at - BOWL).with_y(0.0).length())
            * smooth(0.012, 0.05, (at - LEMON).with_y(0.0).length());
        let hem = 0.0007 * smooth(0.010, 0.008, edge);
        let height = (0.0021 + hem + folds(p) * pressed) * smooth(0.0, 0.0012, edge);
        Vec3::new(at.x, height + 0.0002, at.z)
    });
    Thing::new("cloth", grid, [2800, 2100], [800, 600], move |spot| {
        const THREAD: f32 = 0.00078;
        let (x, y) = (spot.u * width, spot.v * depth);
        let wobble = 0.35 * noise(Vec3::new(x * 55.0, y * 55.0, 0.0));
        let (a, b) = (x / THREAD + wobble, y / THREAD + wobble);
        // Threads differ in thickness and pass over and under each other.
        let (i, j) = (a.floor() as i32, b.floor() as i32);
        let over = (i + j) & 1 == 0;
        let round = |t: f32| (1.0 - (2.0 * t.rem_euclid(1.0) - 1.0).powi(2)).max(0.0).sqrt();
        let height = if over {
            round(a) * (0.55 + 0.45 * round(b))
        } else {
            round(b) * (0.55 + 0.45 * round(a))
        };
        let slub = if over {
            pick(i, 1) + 0.9 * noise(Vec3::new(i as f32 * 0.7, y * 70.0, 2.0))
        } else {
            pick(j, 2) + 0.9 * noise(Vec3::new(x * 70.0, j as f32 * 0.7, 4.0))
        };
        let from_side = x.min(width - x);
        let stripe = |at: f32, wide: f32| (from_side - at).abs() < wide;
        let blue = stripe(0.034, 0.0045) || stripe(0.045, 0.0014);
        // Only the threads that run along the stripe are dyed.
        let dyed = if blue { if over { 0.95 } else { 0.42 } } else { 0.0 };
        let color =
            rgb(0xd9cdb6).lerp(rgb(0x2f4763), dyed) * (0.84 + 0.2 * slub) * (0.62 + 0.38 * height);
        let edge = from_side.min(y).min(depth - y);
        let seam = 1.0 - smooth(0.0, 0.0006, (edge - 0.0085).abs());
        Surface {
            color: color * (1.0 - 0.25 * seam),
            roughness: 0.96,
            height: 0.00016 * height * (0.8 + 0.4 * slub) - 0.0002 * seam,
        }
    })
}

/// Stoneware dipped in a glaze that ran.
fn vase() -> Thing {
    let line = [
        (0.0, 0.0),
        (0.034, 0.0),
        (0.040, 0.002),
        (0.044, 0.012),
        (0.056, 0.045),
        (0.063, 0.085),
        (0.059, 0.120),
        (0.043, 0.150),
        (0.025, 0.170),
        (0.0185, 0.190),
        (0.019, 0.207),
        (0.0245, 0.219),
        (0.0250, 0.2212),
        (0.0232, 0.2215),
        (0.0165, 0.207),
        (0.0155, 0.190),
        (0.022, 0.165),
        (0.0, 0.140),
    ];
    let grid = Grid::lathe(256, 320, &line)
        .bent(|p| p + p.with_y(0.0) * 0.022 * noise(p * 14.0))
        .moved(VASE);
    Thing::new("vase", grid, [2048, 2048], [384, 512], |spot| {
        let p = spot.local;
        let around = Vec3::new(p.x, 0.0, p.z).normalize_or(Vec3::X);
        let drip =
            0.040 + 0.010 * noise(around * 2.3) + 0.013 * noise(around * 5.5 + 9.0).max(0.0) * -1.6;
        let rings = (p.y * 1150.0 + 2.5 * noise(p * 30.0)).sin();
        let glaze = smooth(drip - 0.0004, drip + 0.0006, p.y + 0.0008 * noise(p * 300.0));
        // Thick at its lower edge, thin on the lip and the ridges.
        let bead = glaze * (1.0 - smooth(drip, drip + 0.007, p.y));
        let lip = smooth(0.2165, 0.2212, p.y);
        let cloud = fbm(p * Vec3::new(26.0, 9.0, 26.0), 5);
        let streak = fbm(around * 14.0 + Vec3::Y * p.y * 9.0, 4);
        let mut color = rgb(0x2f6468)
            .lerp(rgb(0x86a89a), smooth(-0.30, 0.42, cloud + 0.6 * streak + (p.y - 0.12) * 1.6));
        color = color.lerp(rgb(0x17393f), 0.8 * bead);
        color = color.lerp(rgb(0x8a5a35), (0.85 * lip + 0.10 * smooth(0.6, 1.0, rings)).min(1.0));
        let (distance, size) = cells(p * 210.0);
        let speck = smooth(0.30, 0.18, distance) * smooth(0.55, 0.75, size);
        color = color.lerp(rgb(0x2b1c12), 0.75 * speck);
        let clay = rgb(0x9c6b47) * (1.0 + 0.35 * fbm(p * 90.0, 4)) * (1.0 - 0.45 * speck);
        Surface {
            color: clay.lerp(color, glaze),
            roughness: mix(0.88, 0.13 + 0.10 * cloud.abs() + 0.12 * speck, glaze),
            height: glaze * (0.00055 + 0.0004 * bead)
                + 0.00007 * rings * mix(1.0, 0.45, glaze)
                + 0.00012 * fbm(p * 420.0, 2) * (1.0 - glaze)
                + 0.0005 * noise(p * 45.0) * glaze,
        }
    })
}

const VASE: Vec3 = Vec3::new(-0.175, 0.0, -0.135);

/// The inside of the bowl: its height at a distance from its axis.
fn bowl_inside(radius: f32) -> f32 {
    0.0115 + 0.056 * (radius / 0.112).powf(2.4)
}

/// A cream bowl with iron specks and a bare rim.
fn bowl() -> Thing {
    let mut line = vec![
        (0.0, 0.003),
        (0.036, 0.003),
        (0.0385, 0.0),
        (0.043, 0.0),
        (0.0445, 0.003),
        (0.047, 0.009),
        (0.080, 0.026),
        (0.104, 0.049),
        (0.1145, 0.0675),
        (0.1155, 0.0692),
        (0.1140, 0.0700),
    ];
    line.extend([0.111, 0.100, 0.085, 0.065, 0.045, 0.022, 0.0].map(|r| (r, bowl_inside(r))));
    let grid = Grid::lathe(320, 320, &line)
        .bent(|p| p * (1.0 + 0.012 * noise(p.with_y(0.0) * 12.0)))
        .moved(BOWL);
    Thing::new("bowl", grid, [2048, 1536], [512, 512], |spot| {
        let p = spot.local;
        let radius = p.x.hypot(p.z);
        let (distance, size) = cells(p * 170.0);
        let speck = smooth(0.34, 0.10, distance) * smooth(0.62, 0.9, size);
        let (fine, _) = cells(p * 520.0);
        let speck = speck.max(0.5 * smooth(0.22, 0.10, fine));
        let rim = smooth(0.0668, 0.0688, p.y + 0.0010 * noise(p * 80.0));
        let foot = smooth(0.0045, 0.0030, p.y) * smooth(0.034, 0.036, radius);
        let bare = rim.max(foot);
        let cloud = fbm(p * 24.0, 4);
        let glaze = rgb(0xe3d9c6) * (1.0 + 0.12 * cloud);
        let color =
            glaze.lerp(rgb(0x5d3b22), 0.8 * speck).lerp(rgb(0x7e5535) * (1.0 + 0.4 * cloud), bare);
        Surface {
            color,
            roughness: mix(0.20 + 0.14 * cloud.abs() + 0.2 * speck, 0.8, bare),
            height: 0.00045 * noise(p * 38.0)
                + 0.00006 * (p.y * 1300.0 + 2.0 * noise(p * 20.0)).sin()
                - 0.0002 * bare,
        }
    })
}

/// Brass beaten with a round hammer, a little tarnished.
fn cup() -> Thing {
    let line = [
        (0.0, 0.0),
        (0.026, 0.0),
        (0.0295, 0.0015),
        (0.0315, 0.006),
        (0.0345, 0.030),
        (0.0375, 0.060),
        (0.0395, 0.0855),
        (0.0407, 0.0878),
        (0.0398, 0.0890),
        (0.0384, 0.0872),
        (0.0362, 0.060),
        (0.0332, 0.030),
        (0.0295, 0.008),
        (0.0, 0.005),
    ];
    let grid = Grid::lathe(256, 256, &line).moved(Vec3::new(0.300, 0.0, -0.095));
    let mut thing = Thing::new("cup", grid, [2048, 1536], [256, 256], |spot| {
        let p = spot.local;
        let side = Vec3::new(p.x, 0.0, p.z).normalize_or(Vec3::X) * 0.037 + Vec3::Y * p.y;
        let (distance, _) = cells(side * 125.0 + noise(p * 60.0) * 0.1);
        let plain = smooth(0.0800, 0.0815, p.y).max(smooth(0.007, 0.005, p.y));
        let dent = (distance * distance).min(0.55) * (1.0 - plain);
        let tarnish = smooth(-0.18, 0.35, fbm(p * 32.0, 5));
        let color = rgb(0xf0dcae).lerp(rgb(0xb4925c), 0.6 * tarnish)
            * (1.0 - 0.18 * smooth(0.35, 0.6, dent));
        Surface {
            color,
            roughness: 0.15 + 0.17 * tarnish + 0.05 * noise(p * 400.0),
            height: 0.0016 * dent,
        }
    });
    thing.is_metal = true;
    thing
}

const LEMON: Vec3 = Vec3::new(0.215, 0.0, 0.125);

fn lemon(name: &str, seed: f32, turn: Quat, place: impl Fn(Grid) -> Grid) -> Thing {
    let line = [
        (0.0, -0.0425),
        (0.0035, -0.0420),
        (0.0060, -0.0395),
        (0.0100, -0.0350),
        (0.0205, -0.0250),
        (0.0275, -0.0110),
        (0.0290, 0.002),
        (0.0265, 0.0150),
        (0.0190, 0.0270),
        (0.0105, 0.0345),
        (0.0068, 0.0385),
        (0.0050, 0.0420),
        (0.0, 0.0432),
    ];
    let grid = Grid::lathe(192, 192, &line)
        .bent(|p| p * (1.0 + 0.07 * noise(p * 32.0 + seed) + 0.02 * noise(p * 75.0 + seed)))
        .turned(turn);
    Thing::new(name, place(grid), [1024, 1024], [256, 256], move |spot| {
        let p = spot.local;
        let q = p + seed;
        let (pore, _) = cells(q * 620.0);
        let pit = smooth(0.52, 0.12, pore);
        let tips = smooth(0.031, 0.043, p.y.abs());
        let cloud = fbm(q * 34.0, 4);
        let mut color = rgb(0xf2b705).lerp(rgb(0xe79c08), smooth(-0.1, 0.5, cloud));
        color = color.lerp(rgb(0xa9a526), 0.65 * tips * smooth(-0.3, 0.3, noise(q * 60.0) + 0.2));
        let scar = smooth(0.30, 0.42, fbm(q * 70.0, 3));
        color = color.lerp(rgb(0x9a6b30), 0.55 * scar);
        let stalk = smooth(0.0045, 0.0025, p.x.hypot(p.z)) * smooth(-0.036, -0.040, p.y);
        color = color.lerp(rgb(0x5b4a26), stalk) * (1.0 - 0.13 * pit);
        Surface {
            color,
            roughness: 0.36 + 0.12 * pit + 0.25 * scar + 0.3 * stalk,
            height: -0.00016 * pit + 0.0006 * noise(q * 130.0),
        }
    })
}

fn pear(name: &str, seed: f32, turn: Quat, at: Vec3) -> [Thing; 2] {
    let line = [
        (0.0, 0.0050),
        (0.0040, 0.0035),
        (0.0110, 0.0000),
        (0.0225, 0.0030),
        (0.0335, 0.0150),
        (0.0372, 0.0310),
        (0.0345, 0.0475),
        (0.0265, 0.0630),
        (0.0190, 0.0755),
        (0.0150, 0.0870),
        (0.0115, 0.0945),
        (0.0050, 0.0975),
        (0.0, 0.0955),
    ];
    let bend = move |p: Vec3| {
        let lean = 0.010 * (p.y / 0.095).max(0.0).powi(2);
        let lump = 1.0 + 0.075 * noise(p * 22.0 + seed);
        Vec3::new(p.x * lump + lean, p.y, p.z * lump + lean * 0.4)
    };
    let body = Grid::lathe(192, 224, &line).bent(bend).turned(turn);
    let lowest = body.points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let to = at - Vec3::Y * lowest;
    let skin = Thing::new(name, body.moved(to), [1536, 1536], [256, 320], move |spot| {
        let p = spot.local;
        let q = p + seed;
        let (distance, size) = cells(q * 420.0);
        let dot = smooth(0.36, 0.16, distance) * smooth(0.25, 0.6, size);
        let cloud = fbm(q * 26.0, 5);
        let mut color = rgb(0xa9a838).lerp(rgb(0xc7ae45), smooth(-0.25, 0.35, cloud));
        // The side that hung in the sun is redder.
        let cheek = smooth(-0.004, 0.036, p.x * 0.75 + p.z * 0.75 + 0.02 * cloud);
        color = color.lerp(rgb(0xa5502b), 0.42 * cheek);
        let ends = smooth(0.074, 0.096, p.y + 0.016 * cloud).max(smooth(
            0.010,
            0.002,
            p.y + 0.004 * cloud,
        ));
        let russet = (ends + smooth(0.13, 0.38, fbm(q * 60.0, 5)) * 0.55).min(1.0);
        color = color.lerp(rgb(0x85592c), 0.75 * russet).lerp(rgb(0x6f4c22), 0.62 * dot);
        Surface {
            color,
            roughness: 0.40 + 0.26 * russet + 0.12 * dot,
            height: 0.00005 * dot + 0.00006 * russet * noise(q * 900.0) + 0.0009 * noise(q * 60.0),
        }
    });
    let stem = Grid::new(24, 48, move |u, v| {
        let angle = -u * TAU;
        let end = smooth(1.0, 0.985, v);
        let radius = (0.0014 + 0.0011 * smooth(0.75, 1.0, v) + 0.0008 * smooth(0.25, 0.0, v)) * end;
        let y = 0.092 + 0.030 * v;
        let middle = Vec3::new(0.010 + 0.008 * v * v, y, 0.004 - 0.003 * v);
        middle + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius
    });
    let stem = Thing::new(
        format!("{name} stem"),
        stem.turned(turn).moved(to),
        [128, 256],
        [32, 64],
        move |spot| {
            let q = spot.local + seed;
            let bark = fbm(q * Vec3::new(900.0, 160.0, 900.0), 4);
            Surface {
                color: rgb(0x5a3f25) * (1.0 + 0.9 * bark),
                roughness: 0.8,
                height: 0.0002 * bark,
            }
        },
    );
    [skin, stem]
}

fn fruit() -> Vec<Thing> {
    // Lying down, and pointing somewhere.
    let lying = |around: f32, tilt: f32| {
        Quat::from_rotation_y(around) * Quat::from_rotation_z(PI / 2.0 + tilt)
    };
    let mut things =
        vec![lemon("lemon", 3.0, lying(0.62, 0.0), |grid| grid.moved(LEMON).resting_at(0.0024))];
    for (i, (angle, turn)) in [(0.5f32, 0.9), (2.55, 2.3), (4.6, 0.1)].into_iter().enumerate() {
        let offset = Vec3::new(angle.cos(), 0.0, angle.sin()) * 0.0365;
        let tilt = [0.22, -0.18, 0.12][i];
        things.push(lemon(
            &format!("lemon in bowl {}", i + 1),
            11.0 * (i + 1) as f32,
            lying(turn, tilt),
            |grid| {
                let grid = grid.moved(offset);
                // As low as it goes without passing through the bowl.
                let gap = grid.points.iter().map(|p| p.y - bowl_inside(p.x.hypot(p.z)));
                let gap = gap.fold(f32::INFINITY, f32::min);
                grid.moved(BOWL - Vec3::Y * (gap - 0.0004))
            },
        ));
    }
    things.push(lemon("lemon on top", 51.0, lying(2.75, -0.24), |grid| {
        grid.moved(BOWL + Vec3::new(0.004, 0.0905, 0.002))
    }));
    things.extend(pear("pear", 5.0, Quat::from_rotation_y(2.4), Vec3::new(-0.105, 0.0, 0.085)));
    let fallen =
        Quat::from_rotation_y(-2.55) * Quat::from_rotation_z(-1.38) * Quat::from_rotation_y(1.9);
    things.extend(pear("fallen pear", 23.0, fallen, Vec3::new(-0.170, 0.0, 0.150)));
    things
}

/// Three twigs with round, dusty leaves.
fn eucalyptus() -> Vec<Thing> {
    let mut things = Vec::new();
    // Direction, how far it leans, length, and droop.
    let twigs = [
        (0.35, 0.40, 0.235, 0.075),
        (2.75, 0.55, 0.215, 0.085),
        (4.9, 0.14, 0.190, 0.03),
        (5.75, 0.80, 0.185, 0.10),
    ];
    for (twig, (direction, lean, length, droop)) in twigs.into_iter().enumerate() {
        let out = Vec3::new(f32::cos(direction), 0.0, -f32::sin(direction));
        let start = VASE + Vec3::Y * 0.150 - out * 0.004;
        let path = move |t: f32| {
            let s = t * (length + 0.05);
            let sideways = 0.006 * (t * 9.0 + twig as f32 * 2.0).sin() * t;
            // Straight in the neck, then outwards.
            let spread = lean * (s - 0.055).max(0.0) + 0.03 * smooth(0.02, 0.07, s) * lean.min(0.5);
            start
                + out * spread
                + out.cross(Vec3::Y) * sideways
                + Vec3::Y * (s * (1.0 - 0.25 * lean) - droop * t.powi(3))
        };
        let ahead = move |t: f32| (path(t + 0.01) - path(t - 0.01)).normalize();
        let bark = Grid::new(12, 100, move |u, v| {
            let (forward, angle) = (ahead(v), -u * TAU);
            let right = forward.cross(Vec3::Z).normalize();
            let radius = mix(0.0017, 0.0006, v) * smooth(1.0, 0.99, v);
            path(v) + (right * angle.cos() + right.cross(forward) * -angle.sin()) * radius
        });
        things.push(Thing::new(format!("twig {}", twig + 1), bark, [64, 512], [16, 128], |spot| {
            let rough = fbm(spot.local * 500.0, 3);
            Surface {
                color: rgb(0x7a5a44) * (1.0 + 0.6 * rough),
                roughness: 0.7,
                height: 0.0001 * rough,
            }
        }));

        let pairs = 8 + twig % 2;
        for pair in 0..pairs {
            let t = mix(0.34, 0.985, pair as f32 / (pairs - 1) as f32);
            for side in 0..2 {
                let id = (twig * 100 + pair * 2 + side) as i32;
                let chance = |salt: i32| pick(id, salt);
                if chance(1) < 0.06 {
                    continue;
                }
                let forward = ahead(t);
                let around = pair as f32 * 1.75 + side as f32 * PI + 0.5 * chance(2);
                let right = forward.cross(Vec3::Z).normalize();
                let away = right * around.cos() + right.cross(forward) * around.sin();
                // Young leaves at the end are smaller and still point forwards.
                let open = mix(0.95, 0.35, t) + 0.35 * (chance(3) - 0.5);
                let along =
                    (away * open + forward * (1.0 - open * 0.6) - Vec3::Y * 0.18).normalize();
                let face = along.cross(forward.cross(along)).normalize_or(Vec3::Y);
                let face = (forward - along * forward.dot(along)).normalize_or(face);
                let across = face.cross(along).normalize();
                let long = mix(0.040, 0.017, t.powi(2)) * (0.85 + 0.35 * chance(4));
                let wide = long * (0.40 + 0.10 * chance(5));
                let (cup, curl, twist) =
                    (0.25 + 0.5 * chance(6), 0.9 * (chance(7) - 0.45), 0.5 * (chance(8) - 0.5));
                let from = path(t);
                let shape = Grid::new(48, 40, move |u, v| {
                    let angle = -u * TAU;
                    let stalk = 0.14;
                    let w = ((v - stalk) / (1.0 - stalk)).clamp(0.0, 1.0);
                    let blade = (PI * w.powf(0.78)).sin().max(0.0).powf(0.62) * wide;
                    let half = blade.max(0.00045 * smooth(1.0, 0.97, v));
                    let thick = 0.00035 * smooth(1.0, 0.97, v) * if v < stalk { 1.3 } else { 1.0 };
                    let x = angle.cos() * half;
                    let bent = cup * x * x / wide
                        + curl * long * w * w * 0.35
                        + x * twist * w
                        + 0.04 * long * noise(Vec3::new(x * 160.0, v * 5.0, id as f32));
                    let z = -angle.sin() * thick + bent;
                    from + along * (v * long * 1.12) + across * x + face * z
                });
                let hue = chance(9);
                let mut leaf = Thing::new(
                    format!("leaf {}", id + 1),
                    shape,
                    [256, 160],
                    [48, 40],
                    move |spot| {
                        // Texture coordinates run around it, so this is its left to right.
                        let x = (spot.u * TAU).cos();
                        let w = ((spot.v - 0.14) / 0.86).max(0.0);
                        let vein = smooth(0.07, 0.0, x.abs());
                        let slanted = ((w - x.abs() * 0.30) * 9.0).fract();
                        let rib = smooth(0.10, 0.0, slanted.min(1.0 - slanted)) * 0.45;
                        let bloom = fbm(spot.local * 120.0, 4);
                        let mut color =
                            rgb(0x5f7a66).lerp(rgb(0x7d8f74), hue) * (1.0 + 0.45 * bloom);
                        color = color.lerp(rgb(0xa9ad86), 0.55 * vein + 0.22 * rib);
                        let rim = smooth(0.90, 1.0, x.abs()) * 0.55 + smooth(0.10, 0.0, w);
                        color = color.lerp(rgb(0x8a5648), rim.min(1.0) * 0.7);
                        Surface {
                            color,
                            roughness: 0.58 + 0.2 * bloom,
                            height: 0.00012 * vein + 0.00005 * rib,
                        }
                    },
                );
                leaf.is_thin = true;
                things.push(leaf);
            }
        }
    }
    things
}
