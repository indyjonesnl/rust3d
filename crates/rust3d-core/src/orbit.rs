use std::f32::consts::{FRAC_PI_2, TAU};

use glam::Vec3;

use crate::Camera;

/// Moves a camera around a point, as when turning a model in one's hands.
///
/// This is only the arithmetic: it does not read the mouse. Distances are
/// fractions of the picture's height, with X to the right and Y down, so that
/// dragging feels the same at any size. With the `window` feature of `rust3d`,
/// `Input::orbit` does it for you.
///
/// ```
/// use rust3d_core::{OrbitControls, PerspectiveCamera, math::Vec3};
///
/// let mut camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 5.0);
/// let mut controls = OrbitControls::new(Vec3::ZERO);
/// // Half the height to the left takes the camera halfway round, to the right.
/// controls.rotate(&mut camera, -0.5, 0.0);
/// assert!(camera.transform.position.abs_diff_eq(Vec3::new(0.0, 0.0, -5.0), 1e-4));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitControls {
    /// The point to move around, which stays in the centre of the picture.
    pub target: Vec3,
}

impl OrbitControls {
    /// Creates controls that move around `target`.
    pub fn new(target: Vec3) -> Self {
        Self { target }
    }

    /// Moves around the target as if the scene were dragged by `(x, y)`. A full
    /// height is a full turn. Stops short of the poles, so +Y stays up.
    pub fn rotate(&mut self, camera: &mut dyn Camera, x: f32, y: f32) {
        let offset = camera.transform().position - self.target;
        let distance = offset.length();
        if distance == 0.0 {
            return;
        }
        let limit = FRAC_PI_2 - 0.01;
        let around = offset.x.atan2(offset.z) - x * TAU;
        let above = ((offset.y / distance).clamp(-1.0, 1.0).asin() + y * TAU).clamp(-limit, limit);
        let direction =
            Vec3::new(above.cos() * around.sin(), above.sin(), above.cos() * around.cos());
        let transform = camera.transform_mut();
        transform.position = self.target + direction * distance;
        transform.look_at(self.target);
    }

    /// Moves camera and target sideways, so that what is at the target follows a
    /// drag by `(x, y)` exactly.
    pub fn pan(&mut self, camera: &mut dyn Camera, x: f32, y: f32) {
        let projection = camera.projection_matrix();
        let distance = camera.transform().position.distance(self.target);
        // How much of the world the picture's height covers at that distance.
        let w = (projection * Vec3::new(0.0, 0.0, -distance).extend(1.0)).w;
        let height = 2.0 * w / projection.y_axis.y;
        let shift = camera.transform().rotation * Vec3::new(-x, y, 0.0) * height;
        camera.transform_mut().position += shift;
        self.target += shift;
    }

    /// Makes the target appear larger (`factor` below 1) or smaller.
    pub fn zoom(&mut self, camera: &mut dyn Camera, factor: f32) {
        camera.zoom(self.target, factor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OrthographicCamera, PerspectiveCamera};

    fn cameras() -> [Box<dyn Camera>; 2] {
        [
            Box::new(PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 5.0)),
            Box::new(OrthographicCamera::new(4.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 5.0)),
        ]
    }

    /// Where a point is in the picture: x and y from -1 to 1, y up.
    fn on_screen(camera: &dyn Camera, point: Vec3) -> Vec3 {
        (camera.projection_matrix() * camera.view_matrix()).project_point3(point)
    }

    #[test]
    fn rotating_keeps_distance_and_faces_the_target() {
        for mut camera in cameras() {
            let target = Vec3::new(1.0, 2.0, 0.0);
            let mut controls = OrbitControls::new(target);
            let distance = camera.transform().position.distance(target);
            controls.rotate(camera.as_mut(), 0.1, 0.07);
            assert!((camera.transform().position.distance(target) - distance).abs() < 1e-4);
            assert!(on_screen(camera.as_ref(), target).truncate().length() < 1e-4);
        }
    }

    #[test]
    fn dragging_right_goes_left_and_dragging_down_goes_up() {
        for mut camera in cameras() {
            let mut controls = OrbitControls::new(Vec3::ZERO);
            controls.rotate(camera.as_mut(), 0.25, 0.0);
            assert!(camera.transform().position.abs_diff_eq(Vec3::new(-5.0, 0.0, 0.0), 1e-4));
            controls.rotate(camera.as_mut(), 0.0, 0.125);
            let height = 5.0 * (std::f32::consts::FRAC_PI_4).sin();
            assert!((camera.transform().position.y - height).abs() < 1e-4);
        }
    }

    #[test]
    fn the_poles_cannot_be_crossed() {
        let [mut camera, _] = cameras();
        let mut controls = OrbitControls::new(Vec3::ZERO);
        for direction in [1.0, -1.0] {
            for _ in 0..9 {
                controls.rotate(camera.as_mut(), 0.0, direction * 0.2);
            }
            assert!(camera.transform().position.y * direction > 4.99);
            assert!((camera.transform().rotation * Vec3::Y).y > 0.0);
        }
    }

    #[test]
    fn panning_moves_the_picture_exactly_with_the_pointer() {
        for mut camera in cameras() {
            let mut controls = OrbitControls::new(Vec3::ZERO);
            controls.rotate(camera.as_mut(), 0.1, 0.05);
            controls.pan(camera.as_mut(), 0.25, 0.125);
            // The picture is 2 high in these units, and up is positive.
            let origin = on_screen(camera.as_ref(), Vec3::ZERO);
            assert!((origin.x - 0.5).abs() < 1e-4 && (origin.y + 0.25).abs() < 1e-4, "{origin}");
            assert!(on_screen(camera.as_ref(), controls.target).truncate().length() < 1e-4);
        }
    }

    #[test]
    fn zooming_scales_what_is_at_the_target() {
        for mut camera in cameras() {
            let mut controls = OrbitControls::new(Vec3::ZERO);
            let before = on_screen(camera.as_ref(), Vec3::X).x;
            controls.zoom(camera.as_mut(), 0.5);
            assert!((on_screen(camera.as_ref(), Vec3::X).x - before * 2.0).abs() < 1e-4);
        }
    }

    #[test]
    fn a_camera_at_the_target_stays_usable() {
        let [mut camera, _] = cameras();
        let mut controls = OrbitControls::new(Vec3::new(0.0, 0.0, 5.0));
        controls.rotate(camera.as_mut(), 0.1, 0.1);
        controls.pan(camera.as_mut(), 0.1, 0.1);
        controls.zoom(camera.as_mut(), 0.5);
        assert!(camera.transform().is_finite());
    }
}
