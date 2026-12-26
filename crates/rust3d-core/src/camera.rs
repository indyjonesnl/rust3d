use glam::{Mat4, Vec3};

use crate::{Ray, Transform};

/// A viewpoint. Clip space is right-handed with depth in `0.0..=1.0`.
pub trait Camera {
    /// Where the camera is and which way it faces (local -Z). Scale is ignored.
    fn transform(&self) -> &Transform;

    /// Mutable access to the camera's placement.
    fn transform_mut(&mut self) -> &mut Transform;

    /// View space to clip space.
    fn projection_matrix(&self) -> Mat4;

    /// Matches the projection to an output `width / height`.
    fn set_aspect(&mut self, aspect: f32);

    /// Makes what is at `target` appear larger (`factor` below 1) or smaller, by
    /// moving closer or away.
    fn zoom(&mut self, target: Vec3, factor: f32) {
        let position = &mut self.transform_mut().position;
        *position = target + (*position - target) * factor;
    }

    /// World space to view space.
    fn view_matrix(&self) -> Mat4 {
        let t = self.transform();
        Mat4::from_rotation_translation(t.rotation, t.position).inverse()
    }

    /// The ray that runs through a point of the picture, from the near to the far
    /// clipping plane. `(0, 0)` is the top left and `(1, 1)` the bottom right.
    ///
    /// See [`Scene::raycast`](crate::Scene::raycast).
    fn ray(&self, x: f32, y: f32) -> Ray {
        let view_from_clip = self.projection_matrix().inverse();
        let world_from_view = self.view_matrix().inverse();
        let [start, end] = [0.0, 1.0].map(|depth| {
            let point = Vec3::new(x * 2.0 - 1.0, 1.0 - y * 2.0, depth);
            world_from_view.transform_point3(view_from_clip.project_point3(point))
        });
        Ray { length: start.distance(end), ..Ray::new(start, end - start) }
    }
}

/// Lets the kind of camera be chosen at run time.
impl<C: Camera + ?Sized> Camera for Box<C> {
    fn transform(&self) -> &Transform {
        (**self).transform()
    }

    fn transform_mut(&mut self) -> &mut Transform {
        (**self).transform_mut()
    }

    fn projection_matrix(&self) -> Mat4 {
        (**self).projection_matrix()
    }

    fn set_aspect(&mut self, aspect: f32) {
        (**self).set_aspect(aspect);
    }

    fn zoom(&mut self, target: Vec3, factor: f32) {
        (**self).zoom(target, factor);
    }

    fn view_matrix(&self) -> Mat4 {
        (**self).view_matrix()
    }
}

/// A camera with perspective: distant things look smaller.
///
/// ```
/// use rust3d_core::PerspectiveCamera;
///
/// let camera = PerspectiveCamera::new(75.0, 16.0 / 9.0, 0.1, 1000.0)
///     .at(3.0, 2.0, 4.0)
///     .looking_at(0.0, 0.0, 0.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct PerspectiveCamera {
    /// Placement in the world.
    pub transform: Transform,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Output width divided by height.
    pub aspect: f32,
    /// Distance to the near clipping plane; must be positive.
    pub near: f32,
    /// Distance to the far clipping plane.
    pub far: f32,
}

impl PerspectiveCamera {
    /// Creates a camera at the origin looking along -Z. `fov` is the vertical
    /// field of view in degrees.
    pub fn new(fov: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self { transform: Transform::IDENTITY, fov, aspect, near, far }
    }
}

/// A camera without perspective: size does not depend on distance.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct OrthographicCamera {
    /// Placement in the world.
    pub transform: Transform,
    /// Height of the visible volume in world units; its width is `height * aspect`.
    pub height: f32,
    /// Output width divided by height.
    pub aspect: f32,
    /// Distance to the near clipping plane.
    pub near: f32,
    /// Distance to the far clipping plane.
    pub far: f32,
}

impl OrthographicCamera {
    /// Creates a camera at the origin looking along -Z, showing `height` world
    /// units from top to bottom.
    pub fn new(height: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self { transform: Transform::IDENTITY, height, aspect, near, far }
    }
}

macro_rules! placement {
    ($type:ident) => {
        impl $type {
            /// Moves the camera. Call before [`looking_at`](Self::looking_at).
            pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
                self.transform.position = Vec3::new(x, y, z);
                self
            }

            /// Turns the camera towards a point.
            pub fn looking_at(mut self, x: f32, y: f32, z: f32) -> Self {
                self.transform.look_at(Vec3::new(x, y, z));
                self
            }
        }
    };
}

placement!(PerspectiveCamera);
placement!(OrthographicCamera);

impl Camera for PerspectiveCamera {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }

    fn projection_matrix(&self) -> Mat4 {
        // Written out rather than taken from glam, which asserts on bad input;
        // renderers check the result for finiteness instead.
        let f = 1.0 / (self.fov.to_radians() * 0.5).tan();
        let depth = self.far / (self.near - self.far);
        Mat4::from_cols_array(&[
            f / self.aspect,
            0.0,
            0.0,
            0.0, //
            0.0,
            f,
            0.0,
            0.0, //
            0.0,
            0.0,
            depth,
            -1.0, //
            0.0,
            0.0,
            self.near * depth,
            0.0,
        ])
    }

    fn set_aspect(&mut self, aspect: f32) {
        self.aspect = aspect;
    }
}

impl Camera for OrthographicCamera {
    fn transform(&self) -> &Transform {
        &self.transform
    }

    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }

    /// Changes the visible height: moving would make no difference.
    fn zoom(&mut self, _target: Vec3, factor: f32) {
        self.height *= factor;
    }

    fn projection_matrix(&self) -> Mat4 {
        let depth = 1.0 / (self.near - self.far);
        Mat4::from_cols_array(&[
            2.0 / (self.height * self.aspect),
            0.0,
            0.0,
            0.0, //
            0.0,
            2.0 / self.height,
            0.0,
            0.0, //
            0.0,
            0.0,
            depth,
            0.0, //
            0.0,
            0.0,
            self.near * depth,
            1.0,
        ])
    }

    fn set_aspect(&mut self, aspect: f32) {
        self.aspect = aspect;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(camera: &dyn Camera, p: Vec3) -> Vec3 {
        (camera.projection_matrix() * camera.view_matrix()).project_point3(p)
    }

    #[test]
    fn perspective_maps_the_frustum_onto_clip_space() {
        let camera = PerspectiveCamera::new(90.0, 2.0, 1.0, 100.0);
        let near = project(&camera, Vec3::new(2.0, 1.0, -1.0));
        let far = project(&camera, Vec3::new(-200.0, -100.0, -100.0));
        assert!(near.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1e-5), "{near}");
        assert!(far.abs_diff_eq(Vec3::new(-1.0, -1.0, 1.0), 1e-5), "{far}");
    }

    #[test]
    fn orthographic_maps_its_box_onto_clip_space() {
        let camera = OrthographicCamera::new(4.0, 2.0, 1.0, 9.0);
        let near = project(&camera, Vec3::new(4.0, 2.0, -1.0));
        let far = project(&camera, Vec3::new(-4.0, -2.0, -9.0));
        assert!(near.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1e-5), "{near}");
        assert!(far.abs_diff_eq(Vec3::new(-1.0, -1.0, 1.0), 1e-5), "{far}");
    }

    #[test]
    fn the_look_at_target_lands_in_the_centre() {
        let camera = PerspectiveCamera::new(50.0, 1.5, 0.1, 100.0)
            .at(3.0, 2.0, 4.0)
            .looking_at(1.0, 1.0, 1.0);
        let p = project(&camera, Vec3::ONE);
        assert!(p.x.abs() < 1e-5 && p.y.abs() < 1e-5 && (0.0..1.0).contains(&p.z), "{p}");
    }
}
