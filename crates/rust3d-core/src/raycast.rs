use glam::{Mat4, Vec2, Vec3};

use crate::{Aabb, AlphaMode, MapSlot, Material, Mesh, ObjectId, Scene, Texture, Wrap};

/// A straight line from a point, to find out what it hits.
///
/// [`Camera::ray`](crate::Camera::ray) gives the one below a point of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where it starts.
    pub origin: Vec3,
    /// Where it goes: a unit vector.
    pub direction: Vec3,
    /// How far it reaches.
    pub length: f32,
}

impl Ray {
    /// An endless ray. `direction` need not have length 1.
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self { origin, direction: direction.normalize_or_zero(), length: f32::INFINITY }
    }

    /// The point at a distance from the start.
    pub fn at(&self, distance: f32) -> Vec3 {
        self.origin + self.direction * distance
    }

    /// Whether it touches a box. May say yes for boxes just beside it.
    fn touches(&self, bounds: Aabb) -> bool {
        let margin = (bounds.max - bounds.min).max_element() * 1e-4;
        let (mut enter, mut leave) = (0.0_f32, self.length);
        for axis in 0..3 {
            let (origin, direction) = (self.origin[axis], self.direction[axis]);
            let (min, max) = (bounds.min[axis] - margin, bounds.max[axis] + margin);
            if direction == 0.0 {
                if origin < min || origin > max {
                    return false;
                }
                continue;
            }
            let (a, b) = ((min - origin) / direction, (max - origin) / direction);
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
        enter <= leave
    }

    /// The distance to a triangle, and the weights of its second and third corner
    /// at that point.
    fn triangle(&self, [a, b, c]: [Vec3; 3]) -> Option<(f32, f32, f32)> {
        // Moller and Trumbore, 1997.
        let (ab, ac) = (b - a, c - a);
        let p = self.direction.cross(ac);
        let determinant = ab.dot(p);
        if determinant == 0.0 {
            return None;
        }
        let s = self.origin - a;
        let v = s.dot(p) / determinant;
        let q = s.cross(ab);
        let w = self.direction.dot(q) / determinant;
        let distance = ac.dot(q) / determinant;
        let inside = v >= 0.0 && w >= 0.0 && v + w <= 1.0;
        (inside && distance >= 0.0 && distance <= self.length).then_some((distance, v, w))
    }
}

/// Where a [`Ray`] meets a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The mesh.
    pub object: ObjectId,
    /// Distance from the start of the ray.
    pub distance: f32,
    /// The point in the world.
    pub point: Vec3,
    /// Which way the triangle there faces in the world: a unit vector, towards the
    /// start of the ray.
    pub normal: Vec3,
    /// The texture coordinates there.
    pub uv: Vec2,
}

impl Scene {
    /// Everything a ray passes through, nearest first, each mesh once.
    ///
    /// It hits what a picture shows: not hidden objects, backs of one-sided
    /// surfaces, or fully transparent parts of textures. A wireframe counts as solid.
    ///
    /// ```
    /// use rust3d_core::*;
    ///
    /// let mut scene = Scene::new();
    /// let ball = scene.add(Mesh::new(SphereGeometry::new(1.0), BasicMaterial::new()));
    /// let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0).at(0.0, 0.0, 5.0);
    ///
    /// // The middle of the picture.
    /// let hits = scene.raycast(&camera.ray(0.5, 0.5));
    /// assert_eq!(hits[0].object, ball);
    /// ```
    pub fn raycast(&self, ray: &Ray) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self
            .traverse()
            .filter(|visit| visit.visible)
            .filter_map(|visit| self.hit_mesh(ray, visit.object.mesh()?, visit.world, visit.id))
            .collect();
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits
    }

    fn hit_mesh(&self, ray: &Ray, mesh: &Mesh, world: Mat4, object: ObjectId) -> Option<Hit> {
        let geometry = &mesh.geometry;
        match self.joint_matrices(mesh) {
            Some(joints) => ray.touches(geometry.posed_bounds(&joints)).then(|| {
                let positions = geometry.posed_positions(&joints);
                hit_triangles(ray, mesh, joints[0], object, |i| positions[i])
            })?,
            None => ray.touches(geometry.bounds().transformed(world)).then(|| {
                let position = |i: usize| world.transform_point3(geometry.positions()[i].into());
                hit_triangles(ray, mesh, world, object, position)
            })?,
        }
    }
}

/// `position` tells where a vertex is in the world, rather than in the mesh's own
/// space, which might be flat. `world` only tells whether that is a mirror image.
fn hit_triangles(
    ray: &Ray,
    mesh: &Mesh,
    world: Mat4,
    object: ObjectId,
    position: impl Fn(usize) -> Vec3,
) -> Option<Hit> {
    let geometry = &mesh.geometry;
    let both_sides = mesh.material.is_double_sided() || mesh.material.is_wireframe();
    let outwards = if world.determinant() < 0.0 { -1.0 } else { 1.0 };
    let mut nearest: Option<Hit> = None;
    for corners in geometry.indices().as_chunks::<3>().0 {
        let corners = corners.map(|i| i as usize);
        let points = corners.map(&position);
        let Some((distance, v, w)) = ray.triangle(points) else { continue };
        if mesh.clip_planes.iter().any(|plane| plane.distance(ray.at(distance)) < 0.0) {
            continue;
        }
        let normal = (points[1] - points[0]).cross(points[2] - points[0]) * outwards;
        let front = normal.dot(ray.direction) < 0.0;
        if !(front || both_sides) || nearest.is_some_and(|hit| hit.distance <= distance) {
            continue;
        }
        let [a, b, c] = corners.map(|i| Vec2::from(geometry.uvs()[i]));
        let uv = a + (b - a) * v + (c - a) * w;
        if !shows(&mesh.material, uv) {
            continue;
        }
        let normal = normal.normalize_or_zero() * if front { 1.0 } else { -1.0 };
        nearest = Some(Hit { object, distance, point: ray.at(distance), normal, uv });
    }
    nearest
}

/// Whether anything is drawn at these texture coordinates.
fn shows(material: &Material, uv: Vec2) -> bool {
    let texel = material.map(MapSlot::Color).map_or(1.0, |texture| alpha(texture, uv));
    let alpha = texel * material.opacity();
    match material.alpha_mode() {
        AlphaMode::Blend | AlphaMode::Add => alpha > 0.0,
        AlphaMode::Cutoff(cutoff) => alpha >= cutoff,
        AlphaMode::Opaque => true,
    }
}

/// The opacity of the nearest pixel.
fn alpha(texture: &Texture, uv: Vec2) -> f32 {
    let data = texture.data();
    if data.is_opaque() {
        return 1.0;
    }
    // Texture coordinates start at the bottom left, images at the top left.
    let at = [uv.x * texture.repeat[0], 1.0 - uv.y * texture.repeat[1]];
    let size = [data.width(), data.height()];
    let [x, y] = [0, 1].map(|axis| {
        let position = match texture.wrap[axis] {
            Wrap::Clamp => at[axis],
            Wrap::Repeat => at[axis].rem_euclid(1.0),
            Wrap::Mirror => 1.0 - (at[axis].rem_euclid(2.0) - 1.0).abs(),
        };
        ((position * size[axis] as f32).max(0.0) as usize).min(size[axis] as usize - 1)
    });
    f32::from(data.pixels()[y * data.width() as usize + x][3]) / 255.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn down(x: f32, z: f32) -> Ray {
        Ray::new(Vec3::new(x, 10.0, z), Vec3::NEG_Y)
    }

    #[test]
    fn a_hit_tells_where() {
        let mut scene = Scene::new();
        let parent = scene.add(Object3D::group().at(0.0, 1.0, 0.0).scaled(2.0, 2.0, 2.0));
        let cube = Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), BasicMaterial::new());
        let cube = scene.add_child(parent, cube).unwrap();
        // Two wide and centred at height 1, so its top is at 2.
        let [hit] = scene.raycast(&down(0.5, 0.0))[..] else { panic!("one hit") };
        assert_eq!(hit.object, cube);
        assert!((hit.distance - 8.0).abs() < 1e-5);
        assert!(hit.point.abs_diff_eq(Vec3::new(0.5, 2.0, 0.0), 1e-5));
        assert!(hit.normal.abs_diff_eq(Vec3::Y, 1e-6));
        assert!(scene.raycast(&down(1.1, 0.0)).is_empty());
    }

    #[test]
    fn nearest_first_and_only_what_shows() {
        let floor = || {
            let plane = Mesh::new(PlaneGeometry::new(2.0, 2.0), BasicMaterial::new());
            Object3D::from(plane).rotated(-90.0, 0.0, 0.0)
        };
        let mut scene = Scene::new();
        let low = scene.add(floor());
        let high = scene.add(floor().at(0.0, 2.0, 0.0));
        let order = |scene: &Scene, ray: &Ray| -> Vec<ObjectId> {
            scene.raycast(ray).iter().map(|hit| hit.object).collect()
        };
        assert_eq!(order(&scene, &down(0.0, 0.0)), [high, low]);
        // Their backs do not show from below.
        let up = Ray::new(Vec3::new(0.0, -5.0, 0.0), Vec3::Y);
        assert_eq!(order(&scene, &up), []);
        let double_sided = BasicMaterial::new().double_sided(true);
        scene[low].mesh_mut().unwrap().material = double_sided.into();
        assert_eq!(order(&scene, &up), [low]);
        assert!(scene.raycast(&up)[0].normal.abs_diff_eq(Vec3::NEG_Y, 1e-6));
        // Mirroring does not turn a surface around.
        scene[high].transform.scale.x = -1.0;
        assert_eq!(order(&scene, &down(0.0, 0.0)), [high, low]);
        scene[high].visible = false;
        assert_eq!(order(&scene, &down(0.0, 0.0)), [low]);
        assert_eq!(order(&scene, &Ray { length: 9.0, ..down(0.0, 0.0) }), []);
    }

    #[test]
    fn rays_pass_through_what_is_cut_off() {
        let mut scene = Scene::new();
        let cube = Mesh::new(BoxGeometry::new(2.0, 2.0, 2.0), BasicMaterial::new());
        // Only what is right of x = 0.5 in the world stays, although the cube is moved.
        let plane = ClipPlane::through(Vec3::new(0.5, 0.0, 0.0), Vec3::X);
        assert_eq!(plane, ClipPlane::new(Vec3::X, -0.5));
        scene.add(cube.clip_planes([plane]).at(0.25, 0.0, 0.0));
        assert_eq!(scene.raycast(&down(0.4, 0.0)).len(), 0);
        assert_eq!(scene.raycast(&down(0.6, 0.0)).len(), 1);
    }

    #[test]
    fn rays_pass_through_holes() {
        // Two pixels: the left one is see-through.
        let texture = Texture::new(2, 1, vec![[0, 0, 0, 0], [255; 4]]).unwrap();
        for texture in [texture.clone(), texture.clone().repeat(-1.0, 1.0)] {
            let mirrored = texture.repeat[0] < 0.0;
            let mut scene = Scene::new();
            let material = BasicMaterial::new().color_map(texture);
            scene.add(Mesh::new(PlaneGeometry::new(2.0, 2.0), material));
            let hits = |x| scene.raycast(&Ray::new(Vec3::new(x, 0.0, 1.0), Vec3::NEG_Z)).len();
            assert_eq!([hits(-0.5), hits(0.5)], if mirrored { [1, 0] } else { [0, 1] });
        }
    }

    #[test]
    fn camera_rays_run_between_the_clipping_planes() {
        let perspective = PerspectiveCamera::new(90.0, 2.0, 1.0, 101.0).at(0.0, 0.0, 5.0);
        let middle = perspective.ray(0.5, 0.5);
        assert!(middle.origin.abs_diff_eq(Vec3::new(0.0, 0.0, 4.0), 1e-5));
        assert!(middle.direction.abs_diff_eq(Vec3::NEG_Z, 1e-6));
        assert!((middle.length - 100.0).abs() < 1e-2);
        // At 90 degrees and twice as wide as high, the top left is at (-2, 1, -1).
        let corner = perspective.ray(0.0, 0.0);
        assert!(corner.origin.abs_diff_eq(Vec3::new(-2.0, 1.0, 4.0), 1e-5));

        let orthographic = OrthographicCamera::new(2.0, 1.0, 0.0, 10.0)
            .at(3.0, 0.0, 0.0)
            .looking_at(0.0, 0.0, 0.0);
        // From +X, right is -Z.
        let right = orthographic.ray(1.0, 0.5);
        assert!(right.origin.abs_diff_eq(Vec3::new(3.0, 0.0, -1.0), 1e-5));
        assert!(right.direction.abs_diff_eq(Vec3::NEG_X, 1e-6));
    }
}
