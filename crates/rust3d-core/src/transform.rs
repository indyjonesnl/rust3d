use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};

/// Position, rotation and scale, relative to a parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Translation.
    pub position: Vec3,
    /// Rotation. Must stay normalised.
    pub rotation: Quat,
    /// Per-axis scale. Negative values mirror.
    pub scale: Vec3,
}

impl Transform {
    /// No translation, rotation or scaling.
    pub const IDENTITY: Self =
        Self { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };

    /// A pure translation.
    pub const fn from_position(position: Vec3) -> Self {
        Self { position, ..Self::IDENTITY }
    }

    /// The local matrix: scale, then rotate, then translate.
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    /// Sets the rotation from three.js-style XYZ Euler angles in radians.
    pub fn set_euler(&mut self, x: f32, y: f32, z: f32) {
        self.rotation = Quat::from_euler(EulerRot::XYZ, x, y, z);
    }

    /// Rotates about the object's own X axis, in radians.
    pub fn rotate_x(&mut self, angle: f32) {
        self.rotate_local(Quat::from_rotation_x(angle));
    }

    /// Rotates about the object's own Y axis, in radians.
    pub fn rotate_y(&mut self, angle: f32) {
        self.rotate_local(Quat::from_rotation_y(angle));
    }

    /// Rotates about the object's own Z axis, in radians.
    pub fn rotate_z(&mut self, angle: f32) {
        self.rotate_local(Quat::from_rotation_z(angle));
    }

    fn rotate_local(&mut self, by: Quat) {
        // Renormalise so that per-frame rotation does not drift.
        self.rotation = (self.rotation * by).normalize();
    }

    /// Turns so that local -Z points at `target`, keeping +Y as upright as
    /// possible. Does nothing if `target` is the current position.
    pub fn look_at(&mut self, target: Vec3) {
        let Some(back) = (self.position - target).try_normalize() else { return };
        // Looking straight up or down leaves +Y useless as a reference.
        let up = if back.y.abs() > 0.999_999 { Vec3::Z } else { Vec3::Y };
        let right = up.cross(back).normalize();
        self.rotation = Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back));
    }

    /// Whether every component is finite.
    pub fn is_finite(&self) -> bool {
        self.position.is_finite() && self.rotation.is_finite() && self.scale.is_finite()
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn matrix_scales_then_rotates_then_translates() {
        let mut t = Transform::from_position(Vec3::new(10.0, 0.0, 0.0));
        t.scale = Vec3::splat(2.0);
        t.rotate_z(FRAC_PI_2);
        // +X, doubled, turned onto +Y, then moved.
        let p = t.matrix().transform_point3(Vec3::X);
        assert!(p.abs_diff_eq(Vec3::new(10.0, 2.0, 0.0), 1e-5), "{p}");
    }

    #[test]
    fn look_at_points_negative_z_at_the_target() {
        let targets = [
            Vec3::ZERO,
            Vec3::new(5.0, 2.0, 1.0),
            Vec3::new(3.0, 90.0, 4.0),
            Vec3::new(3.0, -9.0, 4.0),
        ];
        for target in targets {
            let mut t = Transform::from_position(Vec3::new(3.0, 2.0, 4.0));
            t.look_at(target);
            let forward = t.rotation * Vec3::NEG_Z;
            let expected = (target - t.position).normalize();
            assert!(forward.abs_diff_eq(expected, 1e-5), "{target}: {forward} != {expected}");
            assert!(t.rotation.is_normalized());
        }
    }

    #[test]
    fn look_at_keeps_the_horizon_level() {
        let mut t = Transform::from_position(Vec3::new(3.0, 2.0, 4.0));
        t.look_at(Vec3::ZERO);
        assert!((t.rotation * Vec3::X).y.abs() < 1e-6);
        assert!((t.rotation * Vec3::Y).y > 0.0);
    }

    #[test]
    fn looking_at_itself_changes_nothing() {
        let mut t = Transform::from_position(Vec3::ONE);
        t.look_at(Vec3::ONE);
        assert_eq!(t, Transform::from_position(Vec3::ONE));
    }

    #[test]
    fn repeated_rotation_stays_normalised() {
        let mut t = Transform::IDENTITY;
        for _ in 0..100_000 {
            t.rotate_y(0.01);
            t.rotate_x(0.007);
        }
        assert!(t.rotation.is_normalized());
    }
}
