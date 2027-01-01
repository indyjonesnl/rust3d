use std::{
    collections::HashMap,
    ops::{Index, IndexMut},
};

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::{
    Aabb, Animation, ClipPlane, Color, Environment, Fog, Geometry, Lens, Light, Look, Material,
    ToneMapping, Transform,
};

/// A shape with a surface.
#[derive(Clone, Debug)]
pub struct Mesh {
    /// The shape. Clones are cheap and share vertices.
    pub geometry: Geometry,
    /// The surface.
    pub material: Material,
    /// The skeleton that moves the vertices, for geometries with
    /// [`influences`](crate::BufferGeometry::influences). Such a mesh is wherever its
    /// joints are; its own transform does not matter, as in glTF.
    pub joints: Vec<Joint>,
    /// Whether the mesh blocks light. See [`Self::cast_shadow`].
    pub cast_shadow: bool,
    /// The colour of its marked parts. See [`Self::tint`].
    pub tint: Color,
    /// What cuts off parts of it. See [`Self::clip_planes`].
    pub clip_planes: Vec<ClipPlane>,
}

/// Part of a skeleton: an object that vertices of a [`Mesh`] follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// The object. If it has been removed, its vertices stay in their original place.
    pub object: ObjectId,
    /// From the space of the vertices to that of the object: the inverse of where the
    /// object was when the mesh was made around it.
    pub joint_from_mesh: Mat4,
}

impl Mesh {
    /// Combines a geometry and a material.
    pub fn new(geometry: impl Into<Geometry>, material: impl Into<Material>) -> Self {
        Self {
            geometry: geometry.into(),
            material: material.into(),
            joints: Vec::new(),
            cast_shadow: true,
            tint: Color::WHITE,
            clip_planes: Vec::new(),
        }
    }

    /// Sets whether the mesh blocks light that casts shadows, which is the default. Transparent
    /// and wireframe ones never do. Turn it off for the glass of a lamp with a light inside, or for
    /// a very large floor, which would make shadows of directional lights coarser.
    #[must_use]
    pub fn cast_shadow(mut self, cast_shadow: bool) -> Self {
        self.cast_shadow = cast_shadow;
        self
    }

    /// Sets the colour of the parts that the geometry marks with
    /// [`BufferGeometry::tint_mask`](crate::BufferGeometry::tint_mask) or
    /// [`Geometry::tintable`], such as the roof of a house. It is multiplied with the other
    /// colours, so those parts are best white. The default is white, which changes nothing.
    ///
    /// Meshes that differ only in this are still drawn together.
    #[must_use]
    pub fn tint(mut self, tint: impl Into<Color>) -> Self {
        self.tint = tint.into();
        self
    }

    /// Cuts off what is behind any of up to four planes, given in the world: they stay where
    /// they are when the mesh moves. What is cut off casts no shadow either, unlike in
    /// three.js. The cut is open, so make the material double-sided if the inside shows.
    ///
    /// Meshes that differ only in their planes are still drawn together.
    #[must_use]
    pub fn clip_planes(mut self, planes: impl Into<Vec<ClipPlane>>) -> Self {
        self.clip_planes = planes.into();
        self
    }
}

/// What an [`Object3D`] is.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
#[allow(clippy::large_enum_variant, reason = "most objects are meshes, the large kind")]
pub enum ObjectKind {
    /// Nothing visible; useful as a parent.
    #[default]
    Group,
    /// A drawable shape.
    Mesh(Mesh),
    /// A light source.
    Light(Light),
}

/// One node of the scene graph.
#[derive(Clone, Debug)]
pub struct Object3D {
    /// Name for people and tools. Need not be unique; may be empty.
    pub name: String,
    /// Placement relative to the parent.
    pub transform: Transform,
    /// Whether this object and everything below it is drawn.
    pub visible: bool,
    /// What the object is.
    pub kind: ObjectKind,
}

impl Object3D {
    /// An empty object, useful as a parent.
    pub fn group() -> Self {
        ObjectKind::Group.into()
    }

    /// The mesh, if this is one.
    pub fn mesh(&self) -> Option<&Mesh> {
        match &self.kind {
            ObjectKind::Mesh(mesh) => Some(mesh),
            _ => None,
        }
    }

    /// The mesh, if this is one.
    pub fn mesh_mut(&mut self) -> Option<&mut Mesh> {
        match &mut self.kind {
            ObjectKind::Mesh(mesh) => Some(mesh),
            _ => None,
        }
    }

    /// The light, if this is one.
    pub fn light(&self) -> Option<&Light> {
        match &self.kind {
            ObjectKind::Light(light) => Some(light),
            _ => None,
        }
    }

    /// The light, if this is one.
    pub fn light_mut(&mut self) -> Option<&mut Light> {
        match &mut self.kind {
            ObjectKind::Light(light) => Some(light),
            _ => None,
        }
    }
}

impl From<ObjectKind> for Object3D {
    fn from(kind: ObjectKind) -> Self {
        Self { name: String::new(), transform: Transform::IDENTITY, visible: true, kind }
    }
}

impl From<Mesh> for Object3D {
    fn from(mesh: Mesh) -> Self {
        ObjectKind::Mesh(mesh).into()
    }
}

impl<L: Into<Light>> From<L> for Object3D {
    fn from(light: L) -> Self {
        ObjectKind::Light(light.into()).into()
    }
}

/// Placement methods for anything that can become an [`Object3D`].
///
/// ```
/// use rust3d_core::{BoxGeometry, IntoObject, Mesh, Scene, StandardMaterial};
///
/// let mut scene = Scene::new();
/// let cube = scene.add(
///     Mesh::new(BoxGeometry::new(1.0, 1.0, 1.0), StandardMaterial::new())
///         .named("cube")
///         .at(0.0, 1.0, 0.0),
/// );
/// assert_eq!(scene[cube].name, "cube");
/// ```
pub trait IntoObject: Into<Object3D> {
    /// Sets the name.
    #[must_use]
    fn named(self, name: impl Into<String>) -> Object3D {
        Object3D { name: name.into(), ..self.into() }
    }

    /// Sets the position.
    #[must_use]
    fn at(self, x: f32, y: f32, z: f32) -> Object3D {
        let mut object = self.into();
        object.transform.position = Vec3::new(x, y, z);
        object
    }

    /// Sets the rotation from XYZ Euler angles in degrees.
    #[must_use]
    fn rotated(self, x: f32, y: f32, z: f32) -> Object3D {
        let mut object = self.into();
        object.transform.set_euler(x.to_radians(), y.to_radians(), z.to_radians());
        object
    }

    /// Sets the per-axis scale.
    #[must_use]
    fn scaled(self, x: f32, y: f32, z: f32) -> Object3D {
        let mut object = self.into();
        object.transform.scale = Vec3::new(x, y, z);
        object
    }

    /// Points local -Z at a position in the parent's space. Call after
    /// [`at`](Self::at). This is how directional lights are aimed.
    #[must_use]
    fn looking_at(self, x: f32, y: f32, z: f32) -> Object3D {
        let mut object = self.into();
        object.transform.look_at(Vec3::new(x, y, z));
        object
    }
}

impl<T: Into<Object3D>> IntoObject for T {}

/// Identifies an object in the [`Scene`] that returned it.
///
/// Ids are never reused: once the object is removed, lookups return `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId {
    index: u32,
    generation: u32,
}

impl ObjectId {
    /// Not in any scene.
    const NOWHERE: Self = Self { index: u32::MAX, generation: 0 };
}

/// A scene graph operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SceneError {
    /// The object was removed, or belongs to another scene.
    #[error("object {0:?} is not in this scene")]
    NotFound(ObjectId),
    /// Attaching would make an object its own ancestor.
    #[error("cannot attach {child:?} to {parent:?}, which is itself or one of its descendants")]
    Cycle {
        /// The object being moved.
        child: ObjectId,
        /// The requested parent.
        parent: ObjectId,
    },
}

#[derive(Clone, Debug)]
struct Node {
    object: Object3D,
    parent: Option<ObjectId>,
    children: Vec<ObjectId>,
}

#[derive(Clone, Debug, Default)]
struct Slot {
    generation: u32,
    node: Option<Node>,
}

/// A tree of objects, plus a background colour.
///
/// The scene owns its objects. Adding one returns an [`ObjectId`], which stays
/// valid until the object is removed; use `scene[id]` to reach the object, or
/// [`get`](Self::get) if it might be gone.
#[derive(Clone, Debug)]
pub struct Scene {
    /// What is drawn where there are no objects.
    pub background: Color,
    /// Light from all around, which shiny surfaces reflect.
    pub environment: Option<Environment>,
    /// What hides distant objects, if anything.
    pub fog: Option<Fog>,
    /// How brightness beyond white is shown.
    pub tone_mapping: ToneMapping,
    /// Exposure, bloom, vignette and grain.
    pub look: Look,
    /// What blurs things that are out of focus, if anything.
    pub lens: Option<Lens>,
    /// How near things must be to keep light from all around away from each other, as in
    /// corners and under objects. In the units of the scene; the default is 0.5, for scenes
    /// in metres. With 0 they never do. Renderers can be told to leave this out.
    pub occlusion_radius: f32,
    /// How objects move. Takes effect with [`animate`](Self::animate).
    pub animations: Vec<Animation>,
    slots: Vec<Slot>,
    free: Vec<u32>,
    roots: Vec<ObjectId>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            background: Color::default(),
            environment: None,
            fog: None,
            tone_mapping: ToneMapping::default(),
            look: Look::default(),
            lens: None,
            occlusion_radius: 0.5,
            animations: Vec::new(),
            slots: Vec::new(),
            free: Vec::new(),
            roots: Vec::new(),
        }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

impl Scene {
    /// An empty scene with a black background.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an object at the top level.
    pub fn add(&mut self, object: impl Into<Object3D>) -> ObjectId {
        let id = self.insert(object.into(), None);
        self.roots.push(id);
        id
    }

    /// Adds an object below `parent`, whose transform it inherits.
    ///
    /// # Errors
    ///
    /// Fails if `parent` is not in the scene.
    pub fn add_child(
        &mut self,
        parent: ObjectId,
        object: impl Into<Object3D>,
    ) -> Result<ObjectId, SceneError> {
        if !self.contains(parent) {
            return Err(SceneError::NotFound(parent));
        }
        let id = self.insert(object.into(), Some(parent));
        self.siblings_mut(Some(parent)).push(id);
        Ok(id)
    }

    /// Copies every object of another scene, such as a loaded model, below a new
    /// group and returns that. Its animations are added too. Vertices and textures are shared, not copied.
    pub fn add_scene(&mut self, other: &Self) -> ObjectId {
        let group = self.add(Object3D::group());
        self.copy_below(group, other);
        group
    }

    /// Copies every object of another scene below `parent`, which must exist.
    pub(crate) fn copy_below(&mut self, parent: ObjectId, other: &Self) {
        let mut path = vec![parent];
        let mut copies = HashMap::new();
        for visit in other.traverse() {
            path.truncate(visit.depth + 1);
            let copy = self.add_child(path[visit.depth], visit.object.clone());
            let copy = copy.expect("parents are copied first");
            copies.insert(visit.id, copy);
            path.push(copy);
        }
        for &copy in copies.values() {
            // Only now, because a skeleton may come after its mesh.
            for joint in self[copy].mesh_mut().into_iter().flat_map(|mesh| &mut mesh.joints) {
                joint.object = copies.get(&joint.object).copied().unwrap_or(ObjectId::NOWHERE);
            }
        }
        self.animations.extend(other.animations.iter().cloned().map(|mut animation| {
            animation.tracks.retain_mut(|track| match copies.get(&track.object) {
                Some(&copy) => {
                    track.object = copy;
                    true
                }
                None => false,
            });
            animation
        }));
    }

    /// Moves an object below another, or to the top level with `None`. Its local
    /// transform is kept, so it usually moves in the world.
    ///
    /// # Errors
    ///
    /// Fails if either object is missing or the move would create a cycle.
    pub fn set_parent(
        &mut self,
        child: ObjectId,
        parent: Option<ObjectId>,
    ) -> Result<(), SceneError> {
        let old_parent = self.node(child).ok_or(SceneError::NotFound(child))?.parent;
        if let Some(parent) = parent {
            if !self.contains(parent) {
                return Err(SceneError::NotFound(parent));
            }
            if self.ancestors(parent).any(|a| a == child) {
                return Err(SceneError::Cycle { child, parent });
            }
        }
        self.siblings_mut(old_parent).retain(|&id| id != child);
        self.siblings_mut(parent).push(child);
        if let Some(node) = self.node_mut(child) {
            node.parent = parent;
        }
        Ok(())
    }

    /// Removes an object and everything below it. Returns the object, or `None`
    /// if it was already gone.
    pub fn remove(&mut self, id: ObjectId) -> Option<Object3D> {
        let parent = self.node(id)?.parent;
        self.siblings_mut(parent).retain(|&other| other != id);
        let mut removed = None;
        let mut pending = vec![id];
        while let Some(id) = pending.pop() {
            let slot = &mut self.slots[id.index as usize];
            if let Some(node) = slot.node.take() {
                pending.extend(node.children);
                removed.get_or_insert(node.object);
                // A slot whose generations have run out is retired, so that an
                // old id can never point at a new object.
                if let Some(next) = slot.generation.checked_add(1) {
                    slot.generation = next;
                    self.free.push(id.index);
                }
            }
        }
        removed
    }

    /// Whether the object is still in the scene.
    pub fn contains(&self, id: ObjectId) -> bool {
        self.node(id).is_some()
    }

    /// The object, or `None` if it was removed.
    pub fn get(&self, id: ObjectId) -> Option<&Object3D> {
        self.node(id).map(|node| &node.object)
    }

    /// The object, or `None` if it was removed.
    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut Object3D> {
        self.node_mut(id).map(|node| &mut node.object)
    }

    /// The first object with this name, in traversal order.
    pub fn find(&self, name: &str) -> Option<ObjectId> {
        self.traverse().find(|visit| visit.object.name == name).map(|visit| visit.id)
    }

    /// The names of the object and its parents, such as `car/wheel`. An object without
    /// a name appears as `#n`, its position among its siblings. `None` if it was removed.
    pub fn path(&self, id: ObjectId) -> Option<String> {
        self.contains(id).then(|| {
            let mut names: Vec<_> = self.ancestors(id).map(|id| self.label(id)).collect();
            names.reverse();
            names.join("/")
        })
    }

    /// One part of a [`path`](Self::path).
    pub(crate) fn label(&self, id: ObjectId) -> String {
        match self.get(id) {
            Some(object) if !object.name.is_empty() => object.name.clone(),
            _ => {
                let siblings = self.parent(id).map_or(self.roots(), |p| self.children(p));
                let index = siblings.iter().position(|&other| other == id).unwrap_or_default();
                format!("#{index}")
            }
        }
    }

    /// The object's parent; `None` at the top level or if it was removed.
    pub fn parent(&self, id: ObjectId) -> Option<ObjectId> {
        self.node(id)?.parent
    }

    /// The object's direct children, in insertion order.
    pub fn children(&self, id: ObjectId) -> &[ObjectId] {
        self.node(id).map_or(&[], |node| &node.children)
    }

    /// Top-level objects, in insertion order.
    pub fn roots(&self) -> &[ObjectId] {
        &self.roots
    }

    /// Number of objects at every level.
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.node.is_some()).count()
    }

    /// Whether there are no objects.
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Object space to world space, or `None` if the object was removed.
    pub fn world_matrix(&self, id: ObjectId) -> Option<Mat4> {
        self.contains(id).then(|| {
            self.ancestors(id)
                .filter_map(|a| self.get(a))
                .fold(Mat4::IDENTITY, |matrix, object| object.transform.matrix() * matrix)
        })
    }

    /// The box around all visible meshes in the world, or `None` if there are none.
    pub fn bounds(&self) -> Option<Aabb> {
        self.traverse()
            .filter(|visit| visit.visible)
            .filter_map(|v| Some(self.mesh_bounds(v.object.mesh()?, v.world)))
            .reduce(|a, b| a.union(&b))
    }

    /// The box around a mesh in the world.
    pub(crate) fn mesh_bounds(&self, mesh: &Mesh, world: Mat4) -> Aabb {
        match self.joint_matrices(mesh) {
            // Exact, unlike `posed_bounds`.
            Some(joints) => Aabb::from_points(mesh.geometry.posed_positions(&joints))
                .unwrap_or(mesh.geometry.bounds()),
            None => mesh.geometry.bounds().transformed(world),
        }
    }

    /// For each joint of a mesh, the matrix that takes vertices to where that joint has
    /// them in the world. `None` if no joints move the mesh. There is one for every
    /// joint that vertices refer to, even if the mesh lacks it.
    pub fn joint_matrices(&self, mesh: &Mesh) -> Option<Vec<Mat4>> {
        if mesh.joints.is_empty() || mesh.geometry.influences().is_empty() {
            return None;
        }
        let matrix = |joint: &Joint| {
            let world = self.world_matrix(joint.object);
            world.map_or(Mat4::IDENTITY, |world| world * joint.joint_from_mesh)
        };
        let mut matrices: Vec<Mat4> = mesh.joints.iter().map(matrix).collect();
        let needed = mesh.geometry.joint_count().max(matrices.len());
        matrices.resize(needed, Mat4::IDENTITY);
        Some(matrices)
    }

    /// Visits every object, parents before children, with its world matrix.
    pub fn traverse(&self) -> Traverse<'_> {
        Traverse {
            scene: self,
            pending: self.roots.iter().rev().map(|&id| (id, Mat4::IDENTITY, true, 0)).collect(),
        }
    }

    /// `id` and its parents, up to the top level.
    fn ancestors(&self, id: ObjectId) -> impl Iterator<Item = ObjectId> + '_ {
        std::iter::successors(Some(id), |&id| self.parent(id))
    }

    fn insert(&mut self, object: Object3D, parent: Option<ObjectId>) -> ObjectId {
        let index = self.free.pop().unwrap_or_else(|| {
            self.slots.push(Slot::default());
            self.slots.len() as u32 - 1
        });
        let slot = &mut self.slots[index as usize];
        slot.node = Some(Node { object, parent, children: Vec::new() });
        ObjectId { index, generation: slot.generation }
    }

    fn node(&self, id: ObjectId) -> Option<&Node> {
        let slot = self.slots.get(id.index as usize)?;
        slot.node.as_ref().filter(|_| slot.generation == id.generation)
    }

    fn node_mut(&mut self, id: ObjectId) -> Option<&mut Node> {
        let slot = self.slots.get_mut(id.index as usize)?;
        slot.node.as_mut().filter(|_| slot.generation == id.generation)
    }

    /// The list holding `parent`'s children. `parent` must be in the scene.
    fn siblings_mut(&mut self, parent: Option<ObjectId>) -> &mut Vec<ObjectId> {
        match parent {
            Some(parent) => {
                let node = self.slots[parent.index as usize].node.as_mut();
                &mut node.expect("parent links point at live objects").children
            }
            None => &mut self.roots,
        }
    }
}

impl Index<ObjectId> for Scene {
    type Output = Object3D;

    /// # Panics
    ///
    /// Panics if the object was removed; see [`Scene::get`].
    fn index(&self, id: ObjectId) -> &Object3D {
        self.get(id).unwrap_or_else(|| panic!("{}", SceneError::NotFound(id)))
    }
}

impl IndexMut<ObjectId> for Scene {
    /// # Panics
    ///
    /// Panics if the object was removed; see [`Scene::get_mut`].
    fn index_mut(&mut self, id: ObjectId) -> &mut Object3D {
        self.get_mut(id).unwrap_or_else(|| panic!("{}", SceneError::NotFound(id)))
    }
}

/// One step of [`Scene::traverse`].
#[derive(Clone, Copy, Debug)]
pub struct Visit<'a> {
    /// The object's id.
    pub id: ObjectId,
    /// The object.
    pub object: &'a Object3D,
    /// Object space to world space.
    pub world: Mat4,
    /// Whether the object and all its ancestors are visible.
    pub visible: bool,
    /// Number of ancestors.
    pub depth: usize,
}

/// Iterator returned by [`Scene::traverse`].
#[derive(Clone, Debug)]
pub struct Traverse<'a> {
    scene: &'a Scene,
    pending: Vec<(ObjectId, Mat4, bool, usize)>,
}

impl<'a> Iterator for Traverse<'a> {
    type Item = Visit<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (id, parent_world, parent_visible, depth) = self.pending.pop()?;
        let node = self.scene.node(id)?;
        let world = parent_world * node.object.transform.matrix();
        let visible = parent_visible && node.object.visible;
        self.pending.extend(node.children.iter().rev().map(|&c| (c, world, visible, depth + 1)));
        Some(Visit { id, object: &node.object, world, visible, depth })
    }
}

/// Kept next to the graph because it is how Euler angles are reported.
impl Transform {
    /// The rotation as three.js-style XYZ Euler angles in degrees.
    pub fn euler_degrees(&self) -> Vec3 {
        let (x, y, z) = Quat::to_euler(self.rotation, EulerRot::XYZ);
        Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip from y = 0 to 2 whose upper end follows a joint at y = 1.
    fn arm(scene: &mut Scene) -> (ObjectId, ObjectId) {
        let strip = crate::BufferGeometry::new(vec![
            [-0.5, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.5, 2.0, 0.0],
            [-0.5, 2.0, 0.0],
        ])
        .indices(vec![0, 1, 2, 0, 2, 3])
        .influences(
            vec![[0; 4], [0; 4], [1, 0, 0, 0], [1, 0, 0, 0]],
            vec![[1.0, 0.0, 0.0, 0.0]; 4],
        );
        // Before its skeleton, and moved, which must not matter.
        let mesh = Mesh::new(strip.build().unwrap(), crate::BasicMaterial::new());
        let mesh = scene.add(mesh.at(50.0, 0.0, 0.0));
        let shoulder = scene.add(Object3D::group());
        let elbow = scene.add_child(shoulder, Object3D::group().at(0.0, 1.0, 0.0)).unwrap();
        let joints = [(shoulder, 0.0), (elbow, -1.0)].map(|(object, y)| Joint {
            object,
            joint_from_mesh: Mat4::from_translation(Vec3::Y * y),
        });
        scene[mesh].mesh_mut().unwrap().joints = joints.to_vec();
        (shoulder, elbow)
    }

    #[test]
    fn meshes_follow_their_joints() {
        let mut scene = Scene::new();
        let (shoulder, elbow) = arm(&mut scene);
        let bounds = |scene: &Scene| scene.bounds().map(|b| (b.min, b.max)).unwrap();
        assert_eq!(bounds(&scene), (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 2.0, 0.0)));

        scene[shoulder].transform.position.x = 3.0;
        scene[elbow].transform.position.y = 4.0;
        assert_eq!(bounds(&scene), (Vec3::new(2.5, 0.0, 0.0), Vec3::new(3.5, 5.0, 0.0)));
        let at = |y| crate::Ray::new(Vec3::new(3.0, y, 9.0), Vec3::NEG_Z);
        assert_eq!(scene.raycast(&at(4.5)).len(), 1);
        assert_eq!(scene.raycast(&at(5.5)).len(), 0);

        // Copies follow their own skeleton.
        let mut other = Scene::new();
        other.add(Object3D::group());
        let copy = other.add_scene(&scene);
        other[copy].transform.position.x = -3.0;
        assert_eq!(bounds(&other), (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 5.0, 0.0)));

        // Without a joint, its vertices are where they were made.
        scene.remove(elbow);
        assert_eq!(bounds(&scene), (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(3.5, 2.0, 0.0)));
    }

    fn names(scene: &Scene) -> Vec<&str> {
        scene.traverse().map(|v| v.object.name.as_str()).collect()
    }

    #[test]
    fn children_inherit_transforms() {
        let mut scene = Scene::new();
        let sun = scene.add(Object3D::group().rotated(0.0, 90.0, 0.0));
        let earth = scene
            .add_child(sun, Object3D::group().at(10.0, 0.0, 0.0).scaled(2.0, 2.0, 2.0))
            .unwrap();
        let moon = scene.add_child(earth, Object3D::group().at(1.0, 0.0, 0.0)).unwrap();
        // +X turned 90 degrees about Y is -Z.
        let p = scene.world_matrix(moon).unwrap().transform_point3(Vec3::ZERO);
        assert!(p.abs_diff_eq(Vec3::new(0.0, 0.0, -12.0), 1e-5), "{p}");
        let visited = scene.traverse().find(|v| v.id == moon).unwrap();
        assert!(visited.world.abs_diff_eq(scene.world_matrix(moon).unwrap(), 1e-5));
        assert_eq!(visited.depth, 2);
    }

    #[test]
    fn traversal_is_depth_first_in_insertion_order() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group().named("a"));
        scene.add(Object3D::group().named("b"));
        let a1 = scene.add_child(a, Object3D::group().named("a1")).unwrap();
        scene.add_child(a, Object3D::group().named("a2")).unwrap();
        scene.add_child(a1, Object3D::group().named("a1x")).unwrap();
        assert_eq!(names(&scene), ["a", "a1", "a1x", "a2", "b"]);
    }

    #[test]
    fn scenes_can_be_copied_into_others() {
        use crate::{BasicMaterial, BoxGeometry};

        let mut model = Scene::new();
        let body = model.add(Object3D::group().named("body").at(1.0, 0.0, 0.0));
        let cube = Mesh::new(BoxGeometry::new(2.0, 2.0, 2.0), BasicMaterial::new());
        model.add_child(body, cube.named("arm").at(0.0, 5.0, 0.0)).unwrap();
        model.add(Object3D::group().named("base"));

        let mut scene = Scene::new();
        scene.add_scene(&model);
        let second = scene.add_scene(&model);
        scene[second].transform.position.x = 10.0;
        assert_eq!(names(&scene), ["", "body", "arm", "base", "", "body", "arm", "base"]);
        let bounds = scene.bounds().unwrap();
        assert_eq!(
            (bounds.min, bounds.max),
            (Vec3::new(0.0, 4.0, -1.0), Vec3::new(12.0, 6.0, 1.0))
        );
        let meshes: Vec<&Mesh> = scene.traverse().filter_map(|v| v.object.mesh()).collect();
        assert!(meshes[0].geometry.ptr_eq(&meshes[1].geometry));
        assert_eq!(Scene::new().bounds().map(|b| b.min), None);
    }

    #[test]
    fn removal_takes_descendants_and_invalidates_ids() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group().named("a"));
        let b = scene.add_child(a, Object3D::group().named("b")).unwrap();
        assert_eq!(scene.remove(a).unwrap().name, "a");
        assert!(scene.is_empty());
        assert_eq!(scene.traverse().count(), 0);
        let c = scene.add(Object3D::group().named("c"));
        let d = scene.add(Object3D::group().named("d"));
        assert!(scene.get(a).is_none() && scene.get(b).is_none() && scene.remove(a).is_none());
        assert_eq!((scene[c].name.as_str(), scene[d].name.as_str()), ("c", "d"));
    }

    #[test]
    fn reparenting_moves_between_lists() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group().named("a"));
        let b = scene.add(Object3D::group().named("b"));
        scene.set_parent(b, Some(a)).unwrap();
        assert_eq!(
            (scene.roots(), scene.children(a), scene.parent(b)),
            (&[a][..], &[b][..], Some(a))
        );
        scene.set_parent(b, None).unwrap();
        assert_eq!(
            (scene.roots(), scene.children(a), scene.parent(b)),
            (&[a, b][..], &[][..], None)
        );
    }

    #[test]
    fn cycles_are_refused_and_change_nothing() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group());
        let b = scene.add_child(a, Object3D::group()).unwrap();
        for parent in [a, b] {
            assert_eq!(
                scene.set_parent(a, Some(parent)),
                Err(SceneError::Cycle { child: a, parent })
            );
        }
        assert_eq!(scene.roots(), [a]);
    }

    #[test]
    fn a_removed_parent_is_an_error() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group());
        scene.remove(a);
        assert_eq!(scene.add_child(a, Object3D::group()), Err(SceneError::NotFound(a)));
        assert!(scene.is_empty());
    }

    #[test]
    fn hiding_a_parent_hides_its_children() {
        let mut scene = Scene::new();
        let a = scene.add(Object3D::group());
        scene.add_child(a, Object3D::group()).unwrap();
        scene[a].visible = false;
        assert!(scene.traverse().all(|v| !v.visible));
    }

    #[test]
    fn euler_degrees_round_trip() {
        let e = Object3D::group().rotated(10.0, 20.0, 30.0).transform.euler_degrees();
        assert!(e.abs_diff_eq(Vec3::new(10.0, 20.0, 30.0), 1e-3), "{e}");
    }
}
