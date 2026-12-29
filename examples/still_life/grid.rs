//! Surfaces made of a bent rectangular grid. Every object in the scene is one, so
//! that any point of a texture is easily found in the world and the other way round.

use rust3d::{
    core::math::{Quat, Vec3},
    prelude::*,
};

/// A bent rectangle. Texture coordinates run evenly along both sides.
pub struct Grid {
    columns: usize,
    rows: usize,
    /// Row by row, starting where the texture coordinates are 0.
    pub points: Vec<Vec3>,
    /// The same points before the object was put in its place.
    pub local: Vec<Vec3>,
    normals: Vec<Vec3>,
}

/// A point on a [`Grid`].
#[derive(Clone, Copy)]
pub struct Spot {
    pub at: Vec3,
    pub local: Vec3,
    pub normal: Vec3,
    pub u: f32,
    pub v: f32,
}

impl Grid {
    pub fn new(columns: usize, rows: usize, shape: impl Fn(f32, f32) -> Vec3) -> Self {
        let points: Vec<_> = (0..=rows)
            .flat_map(|row| (0..=columns).map(move |column| (column, row)))
            .map(|(column, row)| shape(column as f32 / columns as f32, row as f32 / rows as f32))
            .collect();
        let local = points.clone();
        let mut grid = Self { columns, rows, points, local, normals: Vec::new() };
        grid.find_normals();
        grid
    }

    /// Turns a line of (distance from the axis, height) around the Y axis. The line is
    /// rounded off. It has to run up on the outside.
    pub fn lathe(columns: usize, rows: usize, line: &[(f32, f32)]) -> Self {
        let line = Outline::new(line);
        Self::new(columns, rows, |u, v| {
            let (radius, height) = line.at(v);
            let angle = -u * std::f32::consts::TAU;
            Vec3::new(radius * angle.cos(), height, radius * angle.sin())
        })
    }

    /// Changes the shape itself.
    pub fn bent(mut self, bend: impl Fn(Vec3) -> Vec3) -> Self {
        for (point, local) in self.points.iter_mut().zip(&mut self.local) {
            *point = bend(*point);
            *local = *point;
        }
        self.find_normals();
        self
    }

    pub fn turned(mut self, turn: Quat) -> Self {
        self.points.iter_mut().for_each(|p| *p = turn * *p);
        self.find_normals();
        self
    }

    pub fn moved(mut self, by: Vec3) -> Self {
        self.points.iter_mut().for_each(|p| *p += by);
        self
    }

    /// Moves it up or down until its lowest point is at a height.
    pub fn resting_at(self, height: f32) -> Self {
        let lowest = self.points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        self.moved(Vec3::Y * (height - lowest))
    }

    pub fn triangles(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        let across = self.columns + 1;
        (0..self.rows).flat_map(move |row| {
            (0..self.columns).flat_map(move |column| {
                let a = row * across + column;
                [[a, a + 1, a + across + 1], [a, a + across + 1, a + across]]
            })
        })
    }

    pub fn uv(&self, index: usize) -> [f32; 2] {
        let across = self.columns + 1;
        [(index % across) as f32 / self.columns as f32, (index / across) as f32 / self.rows as f32]
    }

    /// Whether the left and right sides meet.
    pub fn is_closed(&self) -> bool {
        let middle = self.rows / 2 * (self.columns + 1);
        self.points[middle].distance(self.points[middle + self.columns]) < 1e-5
    }

    pub fn spot(&self, u: f32, v: f32) -> Spot {
        let x = (u * self.columns as f32).clamp(0.0, self.columns as f32 - 1e-3);
        let y = (v * self.rows as f32).clamp(0.0, self.rows as f32 - 1e-3);
        let (column, row) = (x as usize, y as usize);
        let (x, y) = (x.fract(), y.fract());
        let a = row * (self.columns + 1) + column;
        let above = a + self.columns + 1;
        let mix = |list: &[Vec3]| {
            list[a].lerp(list[a + 1], x).lerp(list[above].lerp(list[above + 1], x), y)
        };
        let normal = mix(&self.normals).normalize_or(Vec3::Y);
        Spot { at: mix(&self.points), local: mix(&self.local), normal, u, v }
    }

    pub fn geometry(&self) -> rust3d::Result<Geometry> {
        let uvs = (0..self.points.len()).map(|i| self.uv(i)).collect();
        let indices = self.triangles().flatten().map(|i| i as u32).collect();
        Ok(BufferGeometry::new(self.points.iter().map(Vec3::to_array).collect())
            .normals(self.normals.iter().map(Vec3::to_array).collect())
            .uvs(uvs)
            .indices(indices)
            .build()?)
    }

    fn find_normals(&mut self) {
        let mut normals = vec![Vec3::ZERO; self.points.len()];
        for [a, b, c] in self.triangles() {
            let [p, q, r] = [a, b, c].map(|i| self.points[i]);
            let normal = (q - p).cross(r - p);
            for i in [a, b, c] {
                normals[i] += normal;
            }
        }
        let across = self.columns + 1;
        if self.is_closed() {
            for row in 0..=self.rows {
                let (a, b) = (row * across, row * across + self.columns);
                let sum = normals[a] + normals[b];
                (normals[a], normals[b]) = (sum, sum);
            }
        }
        // Where a whole row is one point, such as the bottom of a pear.
        for row in [0, self.rows] {
            let range = row * across..(row + 1) * across;
            if self.points[range.start].distance(self.points[range.start + self.columns / 2]) < 1e-6
            {
                let sum: Vec3 = normals[range.clone()].iter().sum();
                normals[range].fill(sum);
            }
        }
        self.normals = normals.into_iter().map(|n| n.normalize_or(Vec3::Y)).collect();
    }
}

/// A smooth line through points, along which one moves at an even pace.
pub struct Outline(Vec<(f32, f32)>);

impl Outline {
    pub fn new(points: &[(f32, f32)]) -> Self {
        const STEPS: usize = 40;
        let get = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
        let mut fine = vec![points[0]];
        for i in 0..points.len() as isize - 1 {
            let [a, b, c, d] = [get(i - 1), get(i), get(i + 1), get(i + 2)];
            for step in 1..=STEPS {
                let t = step as f32 / STEPS as f32;
                // Catmull and Rom's curve, with less swing.
                let curve = |a: f32, b: f32, c: f32, d: f32| {
                    let (start, end) = ((c - a) * 0.42, (d - b) * 0.42);
                    let (t2, t3) = (t * t, t * t * t);
                    b * (2.0 * t3 - 3.0 * t2 + 1.0)
                        + start * (t3 - 2.0 * t2 + t)
                        + c * (3.0 * t2 - 2.0 * t3)
                        + end * (t3 - t2)
                };
                fine.push((curve(a.0, b.0, c.0, d.0).max(0.0), curve(a.1, b.1, c.1, d.1)));
            }
        }
        let mut lengths = vec![0.0];
        for pair in fine.windows(2) {
            let length = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            lengths.push(lengths[lengths.len() - 1] + length);
        }
        let total = lengths[lengths.len() - 1];
        let even = (0..=1000).map(|i| {
            let wanted = total * i as f32 / 1000.0;
            let next = lengths.partition_point(|l| *l < wanted).clamp(1, fine.len() - 1);
            let gap = (lengths[next] - lengths[next - 1]).max(1e-9);
            let t = ((wanted - lengths[next - 1]) / gap).clamp(0.0, 1.0);
            let (a, b) = (fine[next - 1], fine[next]);
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        });
        Self(even.collect())
    }

    pub fn at(&self, t: f32) -> (f32, f32) {
        let x = (t * 1000.0).clamp(0.0, 999.999);
        let (a, b) = (self.0[x as usize], self.0[x as usize + 1]);
        (a.0 + (b.0 - a.0) * x.fract(), a.1 + (b.1 - a.1) * x.fract())
    }
}
