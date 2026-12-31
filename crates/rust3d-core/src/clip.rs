use glam::Vec3;

use crate::Aabb;

/// A plane in the world that cuts off what is behind it. See
/// [`Mesh::clip_planes`](crate::Mesh::clip_planes()).
///
/// As three.js's `Plane`: what stays is where `normal · point + constant` is 0 or more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipPlane {
    /// Points to the side that stays.
    pub normal: Vec3,
    /// Distance from the plane to the origin, if `normal` has length 1.
    pub constant: f32,
}

impl ClipPlane {
    /// Most planes that a mesh can have.
    pub const MAX: usize = 4;

    /// Creates a plane as in three.js.
    pub fn new(normal: Vec3, constant: f32) -> Self {
        Self { normal, constant }
    }

    /// The plane through a point. What is on the side that `normal` points to stays.
    pub fn through(point: Vec3, normal: Vec3) -> Self {
        Self { normal, constant: -normal.dot(point) }
    }

    /// More than 0 on the side that stays, and less on the other.
    pub fn distance(&self, point: Vec3) -> f32 {
        self.normal.dot(point) + self.constant
    }

    /// Whether nothing of a box stays.
    pub fn hides(&self, bounds: &Aabb) -> bool {
        bounds.corners().iter().all(|corner| self.distance(*corner) < 0.0)
    }
}
