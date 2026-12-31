//! Shapes beyond the basic ones of `geometry.rs`. Sizes, segments and orientation are those of
//! three.js; angles are in degrees.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{DVec2, Vec2, Vec3};

use crate::{Geometry, GeometryError, geometry::Surface};

/// The sine and cosine of a part of an arc, exactly closed if that is a full circle.
fn on_arc([start, length]: [f32; 2], part: f32) -> (f32, f32) {
    let part = if part == 1.0 && length.abs() == 360.0 { 0.0 } else { part };
    (start + length * part).to_radians().sin_cos()
}

/// A flat disc in the XY plane, facing +Z, or a slice of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircleGeometry {
    /// Distance from the centre to the edge.
    pub radius: f32,
    /// Segments around; at least 3 are used.
    pub segments: u32,
    /// Where a slice starts, counter-clockwise from +X, and its angle, in degrees.
    pub arc: [f32; 2],
}

impl CircleGeometry {
    /// Creates a disc with 32 segments.
    pub fn new(radius: f32) -> Self {
        Self { radius, segments: 32, arc: [0.0, 360.0] }
    }

    /// Sets the segment count.
    #[must_use]
    pub fn segments(mut self, segments: u32) -> Self {
        self.segments = segments;
        self
    }

    /// Leaves only a slice, in degrees counter-clockwise from +X.
    #[must_use]
    pub fn arc(mut self, start: f32, length: f32) -> Self {
        self.arc = [start, length];
        self
    }
}

impl From<CircleGeometry> for Geometry {
    fn from(shape: CircleGeometry) -> Self {
        let segments = shape.segments.max(3);
        let mut surface = Surface::default();
        let mut add = |x: f32, y: f32| {
            surface.positions.push([x * shape.radius, y * shape.radius, 0.0]);
            surface.normals.push([0.0, 0.0, 1.0]);
            surface.uvs.push([x * 0.5 + 0.5, y * 0.5 + 0.5]);
        };
        add(0.0, 0.0);
        for i in 0..=segments {
            let (sin, cos) = on_arc(shape.arc, i as f32 / segments as f32);
            add(cos, sin);
        }
        surface.indices = (1..=segments).flat_map(|i| [0, i, i + 1]).collect();
        surface.finish("circle")
    }
}

/// A flat disc with a round hole in the XY plane, facing +Z, or a slice of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingGeometry {
    /// Distance from the centre to the hole's edge.
    pub inner_radius: f32,
    /// Distance from the centre to the outer edge.
    pub outer_radius: f32,
    /// Segments around; at least 3 are used.
    pub theta_segments: u32,
    /// Segments from the inner to the outer edge; at least 1 is used.
    pub phi_segments: u32,
    /// Where a slice starts, counter-clockwise from +X, and its angle, in degrees.
    pub arc: [f32; 2],
}

impl RingGeometry {
    /// Creates a ring with 32 x 1 segments.
    pub fn new(inner_radius: f32, outer_radius: f32) -> Self {
        Self { inner_radius, outer_radius, theta_segments: 32, phi_segments: 1, arc: [0.0, 360.0] }
    }

    /// Sets the segment counts.
    #[must_use]
    pub fn segments(mut self, theta: u32, phi: u32) -> Self {
        (self.theta_segments, self.phi_segments) = (theta, phi);
        self
    }

    /// Leaves only a slice, in degrees counter-clockwise from +X.
    #[must_use]
    pub fn arc(mut self, start: f32, length: f32) -> Self {
        self.arc = [start, length];
        self
    }
}

impl From<RingGeometry> for Geometry {
    fn from(shape: RingGeometry) -> Self {
        let mut surface = Surface::default();
        let (inner, outer) = (shape.inner_radius, shape.outer_radius);
        surface.grid(shape.theta_segments.max(3), shape.phi_segments.max(1), |s, t| {
            let (sin, cos) = on_arc(shape.arc, s);
            (Vec3::new(cos, sin, 0.0) * (outer + (inner - outer) * t), Vec3::Z)
        });
        for (uv, [x, y, _]) in surface.uvs.iter_mut().zip(&surface.positions) {
            *uv = [x / outer * 0.5 + 0.5, y / outer * 0.5 + 0.5];
        }
        surface.finish("ring")
    }
}

/// A cylinder with round ends around the Y axis, centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapsuleGeometry {
    /// Radius of the cylinder and of its ends.
    pub radius: f32,
    /// Length of the straight part. The whole is `2 * radius` longer.
    pub height: f32,
    /// Segments along each end; at least 1 is used.
    pub cap_segments: u32,
    /// Segments around the axis; at least 3 are used.
    pub radial_segments: u32,
    /// Segments along the straight part; at least 1 is used.
    pub height_segments: u32,
}

impl CapsuleGeometry {
    /// Creates a capsule with 4 segments along each end and 8 around the axis.
    pub fn new(radius: f32, height: f32) -> Self {
        Self { radius, height, cap_segments: 4, radial_segments: 8, height_segments: 1 }
    }

    /// Sets the segments along each end and around the axis.
    #[must_use]
    pub fn segments(mut self, cap: u32, radial: u32) -> Self {
        (self.cap_segments, self.radial_segments) = (cap, radial);
        self
    }
}

impl From<CapsuleGeometry> for Geometry {
    fn from(shape: CapsuleGeometry) -> Self {
        let (caps, middle) = (shape.cap_segments.max(1), shape.height_segments.max(1));
        let rows = 2 * caps + middle;
        let mut surface = Surface::default();
        surface.revolve(shape.radial_segments.max(3), rows, |t| {
            let row = (t * rows as f32).round() as u32;
            // How far up the straight part, and how far around the ends.
            let (up, turn) = if row <= caps {
                (-0.5, row as f32 / caps as f32 - 1.0)
            } else if row < caps + middle {
                ((row - caps) as f32 / middle as f32 - 0.5, 0.0)
            } else {
                (0.5, (row - caps - middle) as f32 / caps as f32)
            };
            // Exact poles, as for spheres.
            let (sin, cos) =
                if turn.abs() == 1.0 { (turn, 0.0) } else { (turn * FRAC_PI_2).sin_cos() };
            let height = up * shape.height + sin * shape.radius;
            (cos * shape.radius, height, Vec3::new(cos, sin, 0.0))
        });
        surface.finish("capsule")
    }
}

macro_rules! polyhedron {
    ($type:ident, $kind:literal, $about:literal, $corners:expr, $faces:expr) => {
        #[doc = $about]
        ///
        /// With more `detail` it becomes a sphere of equal triangles.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $type {
            /// Distance from the centre to the corners.
            pub radius: f32,
            /// How many extra corners there are along each edge. With 0, the faces are flat;
            /// otherwise they are lit as a sphere.
            pub detail: u32,
        }

        impl $type {
            /// Creates it with flat faces.
            pub fn new(radius: f32) -> Self {
                Self { radius, detail: 0 }
            }

            /// Sets how many extra corners there are along each edge.
            #[must_use]
            pub fn detail(mut self, detail: u32) -> Self {
                self.detail = detail;
                self
            }
        }

        impl From<$type> for Geometry {
            fn from(shape: $type) -> Self {
                polyhedron($kind, &$corners, &$faces, shape.radius, shape.detail)
            }
        }
    };
}

const GOLDEN: f32 = std::f32::consts::GOLDEN_RATIO;

polyhedron!(
    OctahedronGeometry,
    "octahedron",
    "Eight triangles with corners on the axes, centred on the origin.",
    [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0]
    ],
    [[0, 2, 4], [0, 4, 3], [0, 3, 5], [0, 5, 2], [1, 2, 5], [1, 5, 3], [1, 3, 4], [1, 4, 2]]
);

polyhedron!(
    IcosahedronGeometry,
    "icosahedron",
    "Twenty equal triangles, centred on the origin.",
    [
        [-1.0, GOLDEN, 0.0],
        [1.0, GOLDEN, 0.0],
        [-1.0, -GOLDEN, 0.0],
        [1.0, -GOLDEN, 0.0],
        [0.0, -1.0, GOLDEN],
        [0.0, 1.0, GOLDEN],
        [0.0, -1.0, -GOLDEN],
        [0.0, 1.0, -GOLDEN],
        [GOLDEN, 0.0, -1.0],
        [GOLDEN, 0.0, 1.0],
        [-GOLDEN, 0.0, -1.0],
        [-GOLDEN, 0.0, 1.0],
    ],
    [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ]
);

fn polyhedron(
    kind: &'static str,
    corners: &[[f32; 3]],
    faces: &[[usize; 3]],
    radius: f32,
    detail: u32,
) -> Geometry {
    let mut surface = Surface::default();
    let parts = detail + 1;
    for face in faces {
        let [a, b, c] = face.map(|i| Vec3::from(corners[i]));
        // `i` towards b, `j` towards c. Written so that shared edges get the same numbers.
        let corner = |i: u32, j: u32| {
            let sum = a * (parts - i - j) as f32 + b * i as f32 + c * j as f32;
            sum.normalize()
        };
        for i in 0..parts {
            for j in 0..parts - i {
                add_facet(
                    &mut surface,
                    [corner(i, j), corner(i + 1, j), corner(i, j + 1)],
                    radius,
                    detail,
                );
                if i + j + 1 < parts {
                    let others = [corner(i + 1, j), corner(i + 1, j + 1), corner(i, j + 1)];
                    add_facet(&mut surface, others, radius, detail);
                }
            }
        }
    }
    surface.finish(kind)
}

/// Adds one triangle of a polyhedron, given by unit vectors.
fn add_facet(surface: &mut Surface, corners: [Vec3; 3], radius: f32, detail: u32) {
    let [a, b, c] = corners;
    let flat = (b - a).cross(c - a).normalize_or(a);
    let around = |v: Vec3| v.z.atan2(-v.x) / (2.0 * PI) + 0.5;
    let middle = around(a + b + c);
    let mut uvs = corners.map(|v| {
        // The poles are at every angle.
        let u = if v.x.abs().max(v.z.abs()) < 1e-6 { middle } else { around(v) };
        [u, v.y.clamp(-1.0, 1.0).asin() / PI + 0.5]
    });
    // One that crosses the place where the image starts again.
    let most = uvs.iter().fold(0.0_f32, |most, uv| most.max(uv[0]));
    for uv in &mut uvs {
        if most - uv[0] > 0.5 {
            uv[0] += 1.0;
        }
    }
    for (corner, uv) in corners.into_iter().zip(uvs) {
        surface.indices.push(surface.positions.len() as u32);
        surface.positions.push((corner * radius).to_array());
        surface.normals.push(if detail == 0 { flat } else { corner }.to_array());
        surface.uvs.push(uv);
    }
}

/// A profile that is turned around the Y axis: vases, bottles, open pipes.
///
/// The points are distances from the axis and heights, from bottom to top for a surface that
/// faces outwards. Light runs smoothly over the points; give a point twice for a sharp edge.
///
/// ```
/// use rust3d_core::LatheGeometry;
///
/// let bowl = LatheGeometry::new([[0.0, 0.0], [0.5, 0.1], [0.8, 0.6]]).segments(32).build()?;
/// assert_eq!(bowl.bounds().max.y, 0.6);
/// # Ok::<(), rust3d_core::GeometryError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct LatheGeometry {
    /// Distances from the axis and heights.
    pub points: Vec<[f32; 2]>,
    /// Segments around the axis; at least 3 are used.
    pub segments: u32,
    /// Where it starts, from +Z towards +X, and how far it is turned, in degrees.
    pub arc: [f32; 2],
}

impl LatheGeometry {
    /// Turns a profile all around, in 12 segments.
    pub fn new(points: impl Into<Vec<[f32; 2]>>) -> Self {
        Self { points: points.into(), segments: 12, arc: [0.0, 360.0] }
    }

    /// Sets the segment count.
    pub fn segments(mut self, segments: u32) -> Self {
        self.segments = segments;
        self
    }

    /// Turns only part of the way, in degrees from +Z towards +X.
    pub fn arc(mut self, start: f32, length: f32) -> Self {
        self.arc = [start, length];
        self
    }

    /// Checks the points and builds the geometry.
    ///
    /// # Errors
    ///
    /// Fails if there are fewer than two different points, or one is not finite or on the
    /// other side of the axis.
    pub fn build(self) -> Result<Geometry, GeometryError> {
        let points: Vec<Vec2> = self.points.iter().copied().map(Vec2::from).collect();
        if !points.iter().all(|p| p.is_finite() && p.x >= 0.0) {
            return Err(GeometryError::Outline("must have finite distances of 0 or more"));
        }
        if points.iter().all(|p| *p == points[0]) {
            return Err(GeometryError::Outline("needs at least 2 different points"));
        }
        let across = |i: usize| {
            let along = points[i + 1] - points[i];
            Vec2::new(along.y, -along.x).normalize_or_zero()
        };
        let normals: Vec<Vec2> = (0..points.len())
            .map(|i| {
                let before = i.checked_sub(1).map_or(Vec2::ZERO, across);
                let after = if i + 1 < points.len() { across(i) } else { Vec2::ZERO };
                (before + after).normalize_or(Vec2::X)
            })
            .collect();
        let mut surface = Surface::default();
        let rows = points.len() as u32 - 1;
        surface.grid(self.segments.max(3), rows, |s, t| {
            let row = (t * rows as f32).round() as usize;
            let (sin, cos) = on_arc(self.arc, s);
            let around = |v: Vec2| Vec3::new(v.x * sin, v.y, v.x * cos);
            (around(points[row]), around(normals[row]))
        });
        if surface.indices.is_empty() {
            return Err(GeometryError::Empty);
        }
        Ok(surface.finish("lathe"))
    }
}

/// A flat shape in the XY plane: a closed line of points, and holes in it.
///
/// Points may run either way around, and the last need not repeat the first.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct Outline {
    /// The outer edge.
    pub points: Vec<[f32; 2]>,
    /// The edges of holes. They must be inside, and apart from each other.
    pub holes: Vec<Vec<[f32; 2]>>,
}

impl Outline {
    /// A shape without holes.
    pub fn new(points: impl Into<Vec<[f32; 2]>>) -> Self {
        Self { points: points.into(), holes: Vec::new() }
    }

    /// Adds a hole.
    pub fn hole(mut self, points: impl Into<Vec<[f32; 2]>>) -> Self {
        self.holes.push(points.into());
        self
    }

    /// The edges, with the shape at the left-hand side of each.
    fn rings(&self) -> Result<Vec<Vec<Vec2>>, GeometryError> {
        let holes = self.holes.iter().map(|hole| (hole, -1.0));
        std::iter::once((&self.points, 1.0))
            .chain(holes)
            .map(|(points, side)| {
                let mut ring: Vec<Vec2> = points.iter().copied().map(Vec2::from).collect();
                if !ring.iter().all(|p| p.is_finite()) {
                    return Err(GeometryError::Outline("has a point that is not finite"));
                }
                ring.dedup();
                while ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                let area = area(&ring);
                if ring.len() < 3 || area == 0.0 {
                    return Err(GeometryError::Outline("or hole has no area"));
                }
                if area * side < 0.0 {
                    ring.reverse();
                }
                Ok(ring)
            })
            .collect()
    }
}

/// The area inside a ring, negative if that is at its right-hand side.
fn area(ring: &[Vec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a.as_dvec2().perp_dot(b.as_dvec2())).sum::<f64>() * 0.5
}

/// A flat surface with any outline, in the XY plane and facing +Z.
///
/// ```
/// use rust3d_core::{Outline, ShapeGeometry};
///
/// let frame = Outline::new([[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [0.0, 2.0]])
///     .hole([[0.5, 0.5], [2.5, 0.5], [2.5, 1.5], [0.5, 1.5]]);
/// let frame = ShapeGeometry::new(frame).build()?;
/// assert_eq!(frame.triangle_count(), 8);
/// # Ok::<(), rust3d_core::GeometryError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ShapeGeometry {
    /// Its edges.
    pub outline: Outline,
}

impl ShapeGeometry {
    /// Fills an outline.
    pub fn new(outline: Outline) -> Self {
        Self { outline }
    }

    /// Checks the outline and builds the geometry. Texture coordinates are the positions.
    ///
    /// # Errors
    ///
    /// Fails if the outline or a hole has no area or crosses another edge.
    pub fn build(self) -> Result<Geometry, GeometryError> {
        let rings = self.outline.rings()?;
        let mut surface = Surface::default();
        add_cap(&mut surface, &rings.concat(), &triangulate(&rings)?, 0.0, true);
        Ok(surface.finish("shape"))
    }
}

/// Adds a flat face at a height, facing +Z or -Z.
fn add_cap(surface: &mut Surface, points: &[Vec2], triangles: &[[usize; 3]], z: f32, up: bool) {
    let first = surface.positions.len() as u32;
    for p in points {
        surface.positions.push([p.x, p.y, z]);
        surface.normals.push([0.0, 0.0, if up { 1.0 } else { -1.0 }]);
        surface.uvs.push([p.x, p.y]);
    }
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| first + i as u32);
        surface.indices.extend(if up { [a, b, c] } else { [a, c, b] });
    }
}

/// An outline in the XY plane that is given thickness, from z = 0 to `depth`: signs, letters,
/// roofs, walls with windows.
///
/// ```
/// use rust3d_core::{ExtrudeGeometry, Outline};
///
/// let gable = Outline::new([[-1.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
/// let roof = ExtrudeGeometry::new(gable, 3.0).build()?;
/// assert_eq!(roof.bounds().max.z, 3.0);
/// # Ok::<(), rust3d_core::GeometryError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ExtrudeGeometry {
    /// Its edges.
    pub outline: Outline,
    /// Size along Z, without the bevel.
    pub depth: f32,
    /// Segments along Z; at least 1 is used.
    pub steps: u32,
    /// Rounds the edges. Unlike in three.js, there is none unless you ask for it.
    pub bevel: Option<Bevel>,
}

/// Rounded edges of an [`ExtrudeGeometry`]. They are added around the shape, as in three.js.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "json", serde(deny_unknown_fields))]
pub struct Bevel {
    /// How far it reaches beyond both ends along Z.
    pub thickness: f32,
    /// How far the sides are moved outwards.
    pub size: f32,
    /// Segments of the rounding; at least 1 is used, which makes it straight.
    pub segments: u32,
}

impl ExtrudeGeometry {
    /// Gives an outline thickness.
    pub fn new(outline: Outline, depth: f32) -> Self {
        Self { outline, depth, steps: 1, bevel: None }
    }

    /// Sets the segments along Z.
    pub fn steps(mut self, steps: u32) -> Self {
        self.steps = steps;
        self
    }

    /// Rounds the edges; see [`Bevel`].
    pub fn bevel(mut self, thickness: f32, size: f32, segments: u32) -> Self {
        self.bevel = Some(Bevel { thickness, size, segments });
        self
    }

    /// Checks the outline and builds the geometry. Every side is flat.
    ///
    /// # Errors
    ///
    /// Fails if the outline or a hole has no area or crosses another edge, or if a size is
    /// not usable.
    pub fn build(self) -> Result<Geometry, GeometryError> {
        let Bevel { thickness, size, segments } =
            self.bevel.unwrap_or(Bevel { thickness: 0.0, size: 0.0, segments: 0 });
        if !(self.depth.is_finite() && self.depth > 0.0) {
            return Err(GeometryError::Outline("must have a depth greater than 0"));
        }
        if !(thickness.is_finite() && size.is_finite() && thickness >= 0.0) {
            return Err(GeometryError::Outline("has a bevel that is not usable"));
        }
        let rings = self.outline.rings()?;
        let triangles = triangulate(&rings)?;

        // Heights, and how far the sides are moved outwards there.
        let segments = if self.bevel.is_some() { segments.max(1) } else { 0 };
        let rounding = (0..segments).map(|i| {
            let (sin, cos) = (i as f32 / segments as f32 * FRAC_PI_2).sin_cos();
            (thickness * cos, size * sin)
        });
        let rounding: Vec<_> = rounding.collect();
        let steps = self.steps.max(1);
        let mut layers: Vec<(f32, f32)> = rounding.iter().map(|(z, out)| (-z, *out)).collect();
        layers.extend((0..=steps).map(|i| (self.depth * i as f32 / steps as f32, size)));
        layers.extend(rounding.iter().rev().map(|(z, out)| (self.depth + z, *out)));

        let mut surface = Surface::default();
        let points = rings.concat();
        add_cap(&mut surface, &points, &triangles, layers[0].0, false);
        add_cap(&mut surface, &points, &triangles, layers[layers.len() - 1].0, true);
        for ring in &rings {
            let outwards = outwards(ring);
            let mut along = 0.0;
            for i in 0..ring.len() {
                let j = (i + 1) % ring.len();
                let length = ring[i].distance(ring[j]);
                for pair in layers.windows(2) {
                    let corner =
                        |i: usize, (z, out): (f32, f32)| (ring[i] + outwards[i] * out).extend(z);
                    let corners = [
                        corner(i, pair[0]),
                        corner(j, pair[0]),
                        corner(j, pair[1]),
                        corner(i, pair[1]),
                    ];
                    let [a, b, c, d] = corners;
                    let normal = (c - a).cross(d - b);
                    let Some(normal) = normal.try_normalize() else { continue };
                    let first = surface.positions.len() as u32;
                    let us = [along, along + length, along + length, along];
                    for (corner, u) in corners.into_iter().zip(us) {
                        surface.positions.push(corner.to_array());
                        surface.normals.push(normal.to_array());
                        surface.uvs.push([u, corner.z]);
                    }
                    surface.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
                }
                along += length;
            }
        }
        Ok(surface.finish("extrude"))
    }
}

/// For each point of a ring, where it goes if all sides move outwards by 1.
fn outwards(ring: &[Vec2]) -> Vec<Vec2> {
    let count = ring.len();
    let side = |i: usize| {
        let along = (ring[(i + 1) % count] - ring[i]).normalize_or_zero();
        Vec2::new(along.y, -along.x)
    };
    (0..count)
        .map(|i| {
            let (before, after) = (side((i + count - 1) % count), side(i));
            // Very sharp corners would go very far.
            (before + after) / (1.0 + before.dot(after)).max(0.2)
        })
        .collect()
}

/// Splits what is between rings into triangles, whose corners count through all rings.
///
/// Holes are first joined to the outer edge, by a line there and back. Then corners that hold
/// no other point are cut off one by one.
fn triangulate(rings: &[Vec<Vec2>]) -> Result<Vec<[usize; 3]>, GeometryError> {
    const CROSSED: GeometryError = GeometryError::Outline("or hole crosses itself or another edge");
    let points: Vec<DVec2> = rings.iter().flatten().map(|p| p.as_dvec2()).collect();
    let mut first = 0;
    let mut loops: Vec<Vec<usize>> = Vec::new();
    for ring in rings {
        loops.push((first..first + ring.len()).collect());
        first += ring.len();
    }
    let mut holes = loops.split_off(1);
    let mut polygon = loops.remove(0);
    let rightmost = |hole: &[usize]| {
        let places = hole.iter().enumerate();
        places.max_by(|a, b| points[*a.1].x.total_cmp(&points[*b.1].x)).map_or(0, |(i, _)| i)
    };
    holes.sort_by(|a, b| {
        let [a, b] = [a, b].map(|hole| points[hole[rightmost(hole)]].x);
        b.total_cmp(&a)
    });
    while !holes.is_empty() {
        let hole = holes.remove(0);
        let start = rightmost(&hole);
        let from = points[hole[start]];
        let mut places: Vec<usize> = (0..polygon.len()).collect();
        places.sort_by(|a, b| {
            let away = |i: usize| points[polygon[i]].distance_squared(from);
            away(*a).total_cmp(&away(*b))
        });
        let free = |place: &usize| {
            let to = points[polygon[*place]];
            let before = points[polygon[(place + polygon.len() - 1) % polygon.len()]];
            let after = points[polygon[(place + 1) % polygon.len()]];
            sees(before, to, after, from)
                && [&polygon, &hole].into_iter().chain(&holes).all(|ring| {
                    let next = ring.iter().cycle().skip(1);
                    ring.iter().zip(next).all(|(a, b)| !blocks(from, to, points[*a], points[*b]))
                })
        };
        let place = places.into_iter().find(free).ok_or(CROSSED)?;
        let there = hole[start..].iter().chain(&hole[..=start]).copied();
        let bridge: Vec<usize> = there.chain([polygon[place]]).collect();
        polygon.splice(place + 1..place + 1, bridge);
    }

    let mut triangles = Vec::with_capacity(polygon.len());
    let mut at = 0;
    let mut tried = 0;
    while polygon.len() > 2 {
        let count = polygon.len();
        let corner = [at % count, (at + 1) % count, (at + 2) % count].map(|i| polygon[i]);
        let [a, b, c] = corner.map(|i| points[i]);
        let turn = side(a, b, c);
        let empty = || {
            let mut others = polygon.iter().map(|i| points[*i]).filter(|p| ![a, b, c].contains(p));
            !others.any(|p| side(a, b, p) >= 0.0 && side(b, c, p) >= 0.0 && side(c, a, p) >= 0.0)
        };
        // After a whole round without success, points on a straight line may go.
        if turn > 0.0 && empty() || turn == 0.0 && tried >= count {
            if turn > 0.0 {
                triangles.push(corner);
            }
            polygon.remove((at + 1) % count);
            tried = 0;
            // The next corner starts elsewhere, which avoids long thin triangles.
            at = (at + 1) % (count - 1);
        } else {
            tried += 1;
            at = (at + 1) % count;
            if tried > 2 * count {
                return Err(CROSSED);
            }
        }
    }
    let covered: f64 =
        triangles.iter().map(|t| t.map(|i| points[i])).map(|[a, b, c]| side(a, b, c) * 0.5).sum();
    let expected: f64 = rings.iter().map(|ring| area(ring)).sum();
    if expected <= 0.0 || (covered - expected).abs() > expected * 1e-6 {
        return Err(CROSSED);
    }
    Ok(triangles)
}

/// More than 0 if `c` is at the left of the way from `a` to `b`.
fn side(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

/// Whether `point` is on the inside of a corner of a ring.
fn sees(before: DVec2, corner: DVec2, after: DVec2, point: DVec2) -> bool {
    let (first, second) = (side(before, corner, point) > 0.0, side(corner, after, point) > 0.0);
    if side(before, corner, after) >= 0.0 { first && second } else { first || second }
}

/// Whether an edge is in the way between two points. Edges that end in one of these are not.
fn blocks(from: DVec2, to: DVec2, a: DVec2, b: DVec2) -> bool {
    if [a, b].iter().any(|p| *p == from || *p == to) {
        // Unless its other end is on the way.
        return [a, b].iter().any(|p| {
            *p != from && *p != to && side(from, to, *p) == 0.0 && (*p - from).dot(*p - to) < 0.0
        });
    }
    side(from, to, a) * side(from, to, b) <= 0.0 && side(a, b, from) * side(a, b, to) <= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(g: &Geometry) -> Vec<([Vec3; 3], Vec3)> {
        let at = |values: &[[f32; 3]], i: u32| Vec3::from(values[i as usize]);
        let triangles = g.indices().as_chunks::<3>().0.iter();
        triangles
            .map(|t| {
                (t.map(|i| at(g.positions(), i)), t.map(|i| at(g.normals(), i)).into_iter().sum())
            })
            .collect()
    }

    /// Right only if the surface is closed.
    fn volume(g: &Geometry) -> f32 {
        triangles(g).iter().map(|([a, b, c], _)| a.dot(b.cross(*c)) / 6.0).sum()
    }

    fn surface_area(g: &Geometry) -> f32 {
        triangles(g).iter().map(|([a, b, c], _)| (b - a).cross(c - a).length() / 2.0).sum()
    }

    fn check_winding(g: &Geometry) {
        for n in g.normals() {
            assert!((Vec3::from(*n).length() - 1.0).abs() < 1e-5, "{} normal {n:?}", g.kind());
        }
        for ([a, b, c], normal) in triangles(g) {
            let face = (b - a).cross(c - a);
            assert!(face.length() > 0.0, "{} has a triangle without area", g.kind());
            assert!(face.dot(normal) > 0.0, "{} winds inwards", g.kind());
        }
    }

    fn rectangle(x: f32, y: f32, width: f32, height: f32) -> Vec<[f32; 2]> {
        vec![[x, y], [x + width, y], [x + width, y + height], [x, y + height]]
    }

    #[test]
    fn solids_are_closed_and_have_the_right_volume() {
        let edge = 1.0 / (0.4 * PI).sin();
        let square = Outline::new(rectangle(-1.0, -1.0, 2.0, 2.0));
        let window = square.clone().hole(rectangle(-0.5, -0.5, 1.0, 1.0));
        // From 2 x 2 to 2.4 x 2.4 over 0.3, at both ends.
        let bevel = 0.3 / 3.0 * (4.0 + 5.76 + (4.0_f32 * 5.76).sqrt());
        let can = LatheGeometry::new([
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.0],
            [1.0, 2.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ]);
        let solids: [(Geometry, f32); 10] = [
            (CapsuleGeometry::new(1.0, 2.0).segments(64, 128).into(), PI * (4.0 / 3.0 + 2.0)),
            (CapsuleGeometry::new(1.0, 0.0).segments(64, 128).into(), PI * 4.0 / 3.0),
            (OctahedronGeometry::new(2.0).into(), 4.0 / 3.0 * 8.0),
            (
                IcosahedronGeometry::new(1.0).into(),
                5.0 / 12.0 * (3.0 + 5.0_f32.sqrt()) * edge.powi(3),
            ),
            (IcosahedronGeometry::new(1.0).detail(20).into(), PI * 4.0 / 3.0),
            (OctahedronGeometry::new(1.0).detail(40).into(), PI * 4.0 / 3.0),
            (ExtrudeGeometry::new(square.clone(), 3.0).steps(4).build().unwrap(), 12.0),
            (ExtrudeGeometry::new(window, 3.0).build().unwrap(), 9.0),
            (
                ExtrudeGeometry::new(square, 1.0).bevel(0.3, 0.2, 1).build().unwrap(),
                5.76 + 2.0 * bevel,
            ),
            (can.segments(256).build().unwrap(), 2.0 * PI),
        ];
        for (g, expected) in solids {
            let v = volume(&g);
            assert!((v / expected - 1.0).abs() < 0.005, "{}: {v} != {expected}", g.kind());
            check_winding(&g);
        }
    }

    #[test]
    fn flat_shapes_face_the_viewer_and_have_the_right_area() {
        let star: Vec<[f32; 2]> = (0..10)
            .map(|i| {
                let (sin, cos) = (i as f32 * PI / 5.0).sin_cos();
                let radius = if i % 2 == 0 { 2.0 } else { 0.8 };
                [cos * radius, sin * radius]
            })
            .collect();
        // Ten triangles from the centre.
        let star_area = 10.0 * 0.5 * 2.0 * 0.8 * (PI / 5.0).sin();
        let shape = |outline: Outline| ShapeGeometry::new(outline).build().unwrap();
        // A wall with a row of windows, given the wrong way around, and with a door that
        // makes it concave.
        let mut wall = Outline::new([
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 2.0],
            [5.0, 2.0],
            [5.0, 0.0],
            [9.0, 0.0],
            [9.0, 5.0],
            [0.0, 5.0],
            [0.0, 0.0],
        ]);
        wall.points.reverse();
        for x in 0..4 {
            wall = wall.hole(rectangle(0.5 + 2.2 * x as f32, 3.0, 1.0, 1.0));
        }
        let flat: [(Geometry, f32); 7] = [
            (CircleGeometry::new(2.0).segments(256).into(), PI * 4.0),
            (CircleGeometry::new(2.0).segments(256).arc(90.0, 90.0).into(), PI),
            (RingGeometry::new(1.0, 2.0).segments(256, 3).into(), PI * 3.0),
            (RingGeometry::new(1.0, 2.0).segments(256, 1).arc(0.0, 180.0).into(), PI * 1.5),
            (shape(Outline::new(star.clone())), star_area),
            (shape(Outline::new(star).hole(rectangle(-0.3, -0.3, 0.6, 0.6))), star_area - 0.36),
            (shape(wall), 45.0 - 2.0 - 4.0),
        ];
        for (g, expected) in flat {
            let area = surface_area(&g);
            assert!((area / expected - 1.0).abs() < 0.001, "{}: {area} != {expected}", g.kind());
            check_winding(&g);
            assert!(g.normals().iter().all(|n| *n == [0.0, 0.0, 1.0]), "{}", g.kind());
        }
    }

    #[test]
    fn shapes_lie_where_those_of_three_js_do() {
        let bounds = |g: Geometry| (g.bounds().min, g.bounds().max);
        // A quarter from +X to +Y.
        let (min, max) = bounds(CircleGeometry::new(1.0).arc(0.0, 90.0).into());
        assert!(
            min.abs_diff_eq(Vec3::ZERO, 1e-6) && max.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1e-6)
        );
        let (min, max) = bounds(CapsuleGeometry::new(0.5, 2.0).into());
        assert_eq!((min.y, max.y), (-1.5, 1.5));
        let triangle = || Outline::new([[0.0, 0.0], [2.0, 0.0], [0.0, 1.0]]);
        let (min, max) = bounds(ExtrudeGeometry::new(triangle(), 3.0).build().unwrap());
        assert_eq!((min, max), (Vec3::ZERO, Vec3::new(2.0, 1.0, 3.0)));
        let round = ExtrudeGeometry::new(triangle(), 3.0).bevel(0.25, 0.1, 4).build().unwrap();
        assert_eq!((round.bounds().min.z, round.bounds().max.z), (-0.25, 3.25));
        assert!((round.bounds().min.x + 0.1).abs() < 1e-6);
        // A quarter from +Z to +X.
        let pipe = LatheGeometry::new([[1.0, 0.0], [1.0, 1.0]]).arc(0.0, 90.0).build().unwrap();
        let (min, max) = (pipe.bounds().min, pipe.bounds().max);
        assert!(min.abs_diff_eq(Vec3::ZERO, 1e-6) && max.abs_diff_eq(Vec3::ONE, 1e-6));
        assert_eq!(Geometry::from(OctahedronGeometry::new(1.0)).triangle_count(), 8);
        assert_eq!(Geometry::from(IcosahedronGeometry::new(1.0).detail(2)).triangle_count(), 180);
    }

    #[test]
    fn unusable_outlines_are_refused() {
        let square = || Outline::new(rectangle(0.0, 0.0, 2.0, 2.0));
        for (outline, what) in [
            (Outline::default(), "nothing"),
            (Outline::new([[0.0, 0.0], [1.0, 1.0]]), "a line"),
            (Outline::new([[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]), "a line of three"),
            (Outline::new([[0.0, 0.0], [f32::NAN, 1.0], [2.0, 0.0]]), "not a number"),
            (Outline::new([[0.0, 0.0], [2.0, 2.0], [3.0, 0.0], [0.0, 2.5]]), "crossed"),
            (square().hole(rectangle(5.0, 5.0, 1.0, 1.0)), "a hole outside"),
        ] {
            let result = ShapeGeometry::new(outline).build();
            assert!(matches!(result, Err(GeometryError::Outline(_))), "{what}");
        }
        assert!(ExtrudeGeometry::new(square(), 0.0).build().is_err());
        assert!(LatheGeometry::new([[1.0, 0.0]]).build().is_err());
        assert!(LatheGeometry::new([]).build().is_err());
        assert!(LatheGeometry::new([[-1.0, 0.0], [1.0, 1.0]]).build().is_err());
    }
}
