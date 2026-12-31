use std::{f32::consts::TAU, ops::Deref, sync::Arc};

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::Color;

/// An axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    /// Smallest corner.
    pub min: Vec3,
    /// Largest corner.
    pub max: Vec3,
}

impl Aabb {
    /// The smallest box containing `points`, or `None` if there are none.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        Some(points.fold(Self { min: first, max: first }, |b, p| Self {
            min: b.min.min(p),
            max: b.max.max(p),
        }))
    }

    /// The eight corners.
    pub fn corners(&self) -> [Vec3; 8] {
        std::array::from_fn(|i| {
            let pick = |bit: usize, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            Vec3::new(
                pick(1, self.min.x, self.max.x),
                pick(2, self.min.y, self.max.y),
                pick(4, self.min.z, self.max.z),
            )
        })
    }

    /// The box containing this one after transformation. May be loose if
    /// `matrix` rotates.
    pub fn transformed(&self, matrix: Mat4) -> Self {
        let corners = self.corners().map(|c| matrix.transform_point3(c));
        corners.iter().fold(Self { min: corners[0], max: corners[0] }, |b, &p| Self {
            min: b.min.min(p),
            max: b.max.max(p),
        })
    }

    /// The smallest box containing both.
    pub fn union(&self, other: &Self) -> Self {
        Self { min: self.min.min(other.min), max: self.max.max(other.max) }
    }
}

/// Immutable triangle mesh data behind a cheap, shareable handle.
///
/// Cloning shares the vertices, on the CPU and on the GPU, so reuse one
/// `Geometry` for many meshes. Make one from a primitive such as
/// [`BoxGeometry`] or from your own vertices with [`BufferGeometry`].
#[derive(Clone, Debug)]
pub struct Geometry(Arc<GeometryData>);

/// The contents of a [`Geometry`], reached through `Deref`.
#[derive(Clone, Debug)]
pub struct GeometryData {
    kind: &'static str,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    /// If different from `uvs`.
    light_uvs: Option<Vec<[f32; 2]>>,
    /// Empty if there are none.
    colors: Vec<Color>,
    /// Empty if nothing is marked.
    tint_mask: Vec<f32>,
    indices: Vec<u32>,
    bounds: Aabb,
    influences: Vec<Influences>,
    /// By joint: the box around the vertices that follow it.
    joint_bounds: Vec<Option<Aabb>>,
}

/// Which of a mesh's [`joints`](crate::Mesh::joints) a vertex follows, and how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Influences {
    /// Positions in the list of joints.
    pub joints: [u16; 4],
    /// The share of each, adding up to 1.
    pub weights: [f32; 4],
}

impl GeometryData {
    /// What made this geometry, e.g. `"box"`; `"custom"` for [`BufferGeometry`].
    pub fn kind(&self) -> &'static str {
        self.kind
    }

    /// Vertex positions.
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// Unit vertex normals, one per position.
    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    /// Texture coordinates, one per position, with `(0, 0)` at the bottom left.
    pub fn uvs(&self) -> &[[f32; 2]] {
        &self.uvs
    }

    /// Where vertices are in a light map: as given to
    /// [`BufferGeometry::light_uvs`], or else the same as [`uvs`](Self::uvs).
    pub fn light_uvs(&self) -> &[[f32; 2]] {
        self.light_uvs.as_deref().unwrap_or(&self.uvs)
    }

    /// Vertex colours, one per position; empty if there are none.
    pub fn colors(&self) -> &[Color] {
        &self.colors
    }

    /// For each position, how much of the mesh's [`tint`](crate::Mesh::tint) it takes; empty
    /// if none does.
    pub fn tint_mask(&self) -> &[f32] {
        &self.tint_mask
    }

    /// Triangle list; counter-clockwise triangles face the viewer.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// Number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Local-space bounding box.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// Which joints move each vertex; empty if none do.
    pub fn influences(&self) -> &[Influences] {
        &self.influences
    }

    /// Number of joints that the vertices refer to.
    pub fn joint_count(&self) -> usize {
        self.joint_bounds.len()
    }

    /// A box around all vertices after joints have moved them, quickly found and
    /// therefore often too large. `joints` are the
    /// matrices from [`Scene::joint_matrices`](crate::Scene::joint_matrices).
    pub fn posed_bounds(&self, joints: &[Mat4]) -> Aabb {
        // A vertex is somewhere between the places its joints would put it.
        let boxes = self.joint_bounds.iter().zip(joints);
        let boxes = boxes.filter_map(|(bounds, joint)| Some((*bounds)?.transformed(*joint)));
        boxes.reduce(|a, b| a.union(&b)).unwrap_or(self.bounds)
    }

    /// Every vertex position after joints have moved it.
    pub(crate) fn posed_positions(&self, joints: &[Mat4]) -> Vec<Vec3> {
        let pose = |(position, influences): (&[f32; 3], &Influences)| {
            let position = Vec3::from(*position);
            let shares = influences.joints.iter().zip(influences.weights);
            shares.map(|(&j, w)| joints[usize::from(j)].transform_point3(position) * w).sum()
        };
        self.positions.iter().zip(&self.influences).map(pose).collect()
    }
}

impl Deref for Geometry {
    type Target = GeometryData;

    fn deref(&self) -> &GeometryData {
        &self.0
    }
}

impl Geometry {
    /// Whether both handles share the same data.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The underlying shared allocation, for renderers that cache by identity.
    pub fn as_arc(&self) -> &Arc<GeometryData> {
        &self.0
    }

    /// A changed copy.
    fn edited(&self, change: impl FnOnce(&mut GeometryData)) -> Self {
        let mut data = GeometryData::clone(&self.0);
        change(&mut data);
        data.bounds = bounds(&data.positions);
        data.joint_bounds = joint_bounds(&data.positions, &data.influences);
        Self(Arc::new(data))
    }

    /// A copy whose vertices are all moved by a matrix. A matrix that mirrors keeps the
    /// outside of the surface outside.
    ///
    /// This is for making shapes. To move an object, change its [`Transform`](crate::Transform),
    /// which costs nothing and keeps equal meshes together.
    #[must_use]
    pub fn transformed(&self, matrix: Mat4) -> Self {
        self.edited(|data| {
            for position in &mut data.positions {
                *position = matrix.transform_point3((*position).into()).to_array();
            }
            // The cofactor matrix keeps normals perpendicular, also if it flattens.
            let [x, y, z] = [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(|c| c.truncate());
            let mirrors = x.dot(y.cross(z)) < 0.0;
            let sign = if mirrors { -1.0 } else { 1.0 };
            let [x, y, z] = [y.cross(z), z.cross(x), x.cross(y)].map(|c| c * sign);
            for normal in &mut data.normals {
                let n = Vec3::from(*normal);
                *normal = (x * n.x + y * n.y + z * n.z).normalize_or(n).to_array();
            }
            if mirrors {
                for triangle in data.indices.as_chunks_mut::<3>().0 {
                    triangle.swap(1, 2);
                }
            }
        })
    }

    /// A copy that is moved. See [`transformed`](Self::transformed).
    #[must_use]
    pub fn translated(&self, x: f32, y: f32, z: f32) -> Self {
        self.transformed(Mat4::from_translation(Vec3::new(x, y, z)))
    }

    /// A copy that is turned about the origin, by XYZ Euler angles in degrees. See
    /// [`transformed`](Self::transformed).
    #[must_use]
    pub fn rotated(&self, x: f32, y: f32, z: f32) -> Self {
        let [x, y, z] = [x, y, z].map(f32::to_radians);
        self.transformed(Mat4::from_quat(Quat::from_euler(EulerRot::XYZ, x, y, z)))
    }

    /// A copy that is scaled from the origin. See [`transformed`](Self::transformed).
    #[must_use]
    pub fn scaled(&self, x: f32, y: f32, z: f32) -> Self {
        self.transformed(Mat4::from_scale(Vec3::new(x, y, z)))
    }

    /// A copy with every vertex in one colour, to [`merge`](Self::merge) with others.
    #[must_use]
    pub fn colored(&self, color: impl Into<Color>) -> Self {
        let color = color.into();
        self.edited(|data| data.colors = vec![color; data.positions.len()])
    }

    /// A copy that takes the colour of the mesh's [`tint`](crate::Mesh::tint): all of it
    /// with 1, none with 0. To [`merge`](Self::merge) with parts that do not.
    #[must_use]
    pub fn tintable(&self, amount: f32) -> Self {
        self.edited(|data| data.tint_mask = vec![amount; data.positions.len()])
    }

    /// Joins shapes into one, so that they are one object and are drawn at once. Where only
    /// some have vertex colours, the others become white. Those without a tint mask take no
    /// tint.
    ///
    /// ```
    /// use rust3d_core::{BoxGeometry, ConeGeometry, Geometry};
    ///
    /// let trunk = Geometry::from(BoxGeometry::new(0.2, 1.0, 0.2)).colored(0x8a5a30);
    /// let crown = Geometry::from(ConeGeometry::new(0.6, 1.5)).translated(0.0, 1.2, 0.0);
    /// let tree = Geometry::merge(&[trunk, crown.colored(0x2f7a3a)])?;
    /// assert_eq!(tree.colors().len(), tree.positions().len());
    /// # Ok::<(), rust3d_core::GeometryError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if there are no shapes, or if only some of them follow
    /// [joints](BufferGeometry::influences).
    pub fn merge(parts: &[Self]) -> Result<Self, GeometryError> {
        fn joined<T: Clone>(parts: &[Geometry], list: impl Fn(&Geometry) -> Vec<T>) -> Vec<T> {
            parts.iter().flat_map(list).collect()
        }
        if parts.is_empty() {
            return Err(GeometryError::Empty);
        }
        let posed = parts.iter().filter(|part| !part.influences.is_empty()).count();
        if posed != 0 && posed != parts.len() {
            return Err(GeometryError::MixedInfluences);
        }
        let mut indices = Vec::with_capacity(parts.iter().map(|part| part.indices.len()).sum());
        let mut first = 0;
        for part in parts {
            indices.extend(part.indices.iter().map(|index| index + first));
            first += part.positions.len() as u32;
        }
        let positions = joined(parts, |part| part.positions.clone());
        let influences = joined(parts, |part| part.influences.clone());
        let light_uvs = parts.iter().any(|part| part.light_uvs.is_some());
        let colors = parts.iter().any(|part| !part.colors.is_empty());
        Ok(Self(Arc::new(GeometryData {
            kind: "merged",
            normals: joined(parts, |part| part.normals.clone()),
            uvs: joined(parts, |part| part.uvs.clone()),
            light_uvs: light_uvs.then(|| joined(parts, |part| part.light_uvs().to_vec())),
            colors: match colors {
                true => joined(parts, |part| match &part.colors[..] {
                    [] => vec![Color::WHITE; part.positions.len()],
                    colors => colors.to_vec(),
                }),
                false => Vec::new(),
            },
            tint_mask: match parts.iter().any(|part| !part.tint_mask.is_empty()) {
                true => joined(parts, |part| match &part.tint_mask[..] {
                    [] => vec![0.0; part.positions.len()],
                    mask => mask.to_vec(),
                }),
                false => Vec::new(),
            },
            indices,
            bounds: bounds(&positions),
            joint_bounds: joint_bounds(&positions, &influences),
            influences,
            positions,
        })))
    }
}

/// Why vertex data was rejected.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum GeometryError {
    /// No triangles.
    #[error("geometry has no triangles")]
    Empty,
    /// The index list is not made of whole triangles.
    #[error("triangle list has {0} indices, which is not a multiple of 3")]
    PartialTriangle(usize),
    /// An index points past the last vertex.
    #[error("indices[{at}] is {index}, but there are only {vertices} vertices")]
    IndexOutOfRange {
        /// Position in the index list.
        at: usize,
        /// The bad index.
        index: u32,
        /// Number of vertices.
        vertices: usize,
    },
    /// An attribute does not have one entry per vertex.
    #[error("{attribute} has {actual} entries, expected one per vertex ({expected})")]
    AttributeLength {
        /// Attribute name.
        attribute: &'static str,
        /// Entries supplied.
        actual: usize,
        /// Entries needed.
        expected: usize,
    },
    /// Points do not describe a shape.
    #[error("outline {0}")]
    Outline(&'static str),
    /// Only some of the shapes to merge follow joints.
    #[error("cannot merge shapes that follow joints with shapes that do not")]
    MixedInfluences,
    /// An attribute contains NaN or infinity.
    #[error("{attribute}[{at}] is not finite")]
    NotFinite {
        /// Attribute name.
        attribute: &'static str,
        /// Vertex number.
        at: usize,
    },
}

/// Builds a [`Geometry`] from your own vertices.
///
/// Missing normals are computed (smooth across shared vertices), missing UVs
/// are zero, and missing indices mean every three vertices form a triangle.
///
/// ```
/// use rust3d_core::BufferGeometry;
///
/// let triangle = BufferGeometry::new(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])
///     .build()?;
/// assert_eq!(triangle.normals()[0], [0.0, 0.0, 1.0]);
/// # Ok::<(), rust3d_core::GeometryError>(())
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct BufferGeometry {
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    uvs: Option<Vec<[f32; 2]>>,
    light_uvs: Option<Vec<[f32; 2]>>,
    colors: Option<Vec<Color>>,
    tint_mask: Option<Vec<f32>>,
    indices: Option<Vec<u32>>,
    joints: Option<Vec<[u16; 4]>>,
    weights: Vec<[f32; 4]>,
}

impl BufferGeometry {
    /// Starts from vertex positions.
    pub fn new(positions: Vec<[f32; 3]>) -> Self {
        Self { positions, ..Self::default() }
    }

    /// Sets vertex normals, which should be unit length.
    pub fn normals(mut self, normals: Vec<[f32; 3]>) -> Self {
        self.normals = Some(normals);
        self
    }

    /// Sets texture coordinates.
    pub fn uvs(mut self, uvs: Vec<[f32; 2]>) -> Self {
        self.uvs = Some(uvs);
        self
    }

    /// Sets where vertices are in a [light map](crate::StandardMaterial::light_map).
    /// Needed if parts of the surface share a place in `uvs`, as the faces of a box
    /// do, because each has its own light.
    pub fn light_uvs(mut self, uvs: Vec<[f32; 2]>) -> Self {
        self.light_uvs = Some(uvs);
        self
    }

    /// Sets vertex colours, which the material's colour is multiplied with. They blend
    /// between vertices.
    pub fn colors(mut self, colors: Vec<Color>) -> Self {
        self.colors = Some(colors);
        self
    }

    /// Marks the parts that take the colour of the mesh's [`tint`](crate::Mesh::tint): 1 for
    /// all of it, 0 for none.
    pub fn tint_mask(mut self, amounts: Vec<f32>) -> Self {
        self.tint_mask = Some(amounts);
        self
    }

    /// Sets the triangle list.
    pub fn indices(mut self, indices: Vec<u32>) -> Self {
        self.indices = Some(indices);
        self
    }

    /// Makes vertices follow the mesh's [`joints`](crate::Mesh::joints): up to four
    /// for each vertex, given by their position in that list, and the weight of each.
    pub fn influences(mut self, joints: Vec<[u16; 4]>, weights: Vec<[f32; 4]>) -> Self {
        self.joints = Some(joints);
        self.weights = weights;
        self
    }

    /// Checks the data and builds the geometry.
    ///
    /// # Errors
    ///
    /// Fails if there are no triangles, an index is out of range, attribute
    /// lengths differ, or any value is not finite.
    pub fn build(self) -> Result<Geometry, GeometryError> {
        let vertices = self.positions.len();
        let indices = self.indices.unwrap_or_else(|| (0..vertices as u32).collect());
        if indices.is_empty() {
            return Err(GeometryError::Empty);
        }
        if !indices.len().is_multiple_of(3) {
            return Err(GeometryError::PartialTriangle(indices.len()));
        }
        if let Some((at, &index)) =
            indices.iter().enumerate().find(|(_, i)| **i as usize >= vertices)
        {
            return Err(GeometryError::IndexOutOfRange { at, index, vertices });
        }
        check_attribute("positions", &self.positions, vertices)?;
        let normals = match self.normals {
            Some(normals) => {
                check_attribute("normals", &normals, vertices)?;
                normals
            }
            None => smooth_normals(&self.positions, &indices),
        };
        let uvs = match self.uvs {
            Some(uvs) => {
                check_attribute("uvs", &uvs, vertices)?;
                uvs
            }
            None => vec![[0.0; 2]; vertices],
        };
        if let Some(uvs) = &self.light_uvs {
            check_attribute("light_uvs", uvs, vertices)?;
        }
        if let Some(colors) = &self.colors {
            let colors: Vec<_> = colors.iter().map(|c| [c.r, c.g, c.b]).collect();
            check_attribute("colors", &colors, vertices)?;
        }
        if let Some(mask) = &self.tint_mask {
            let mask: Vec<_> = mask.iter().map(|amount| [*amount]).collect();
            check_attribute("tint_mask", &mask, vertices)?;
        }
        let influences: Vec<_> = match self.joints {
            Some(joints) => {
                if joints.len() != vertices {
                    let (attribute, actual, expected) = ("joints", joints.len(), vertices);
                    return Err(GeometryError::AttributeLength { attribute, actual, expected });
                }
                check_attribute("weights", &self.weights, vertices)?;
                joints.into_iter().zip(self.weights).map(|(j, w)| normalized(j, w)).collect()
            }
            None => Vec::new(),
        };
        let joint_bounds = joint_bounds(&self.positions, &influences);
        let bounds = bounds(&self.positions);
        Ok(Geometry(Arc::new(GeometryData {
            kind: "custom",
            positions: self.positions,
            normals,
            uvs,
            light_uvs: self.light_uvs,
            colors: self.colors.unwrap_or_default(),
            tint_mask: self.tint_mask.unwrap_or_default(),
            indices,
            bounds,
            influences,
            joint_bounds,
        })))
    }
}

/// Makes weights add up to 1. Joints without weight become 0, so that they need
/// not exist.
fn normalized(joints: [u16; 4], weights: [f32; 4]) -> Influences {
    let weights = weights.map(|w| w.max(0.0));
    let sum: f32 = weights.iter().sum();
    if sum <= 0.0 || !sum.is_finite() {
        return Influences { joints: [joints[0], 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] };
    }
    Influences {
        joints: std::array::from_fn(|i| if weights[i] > 0.0 { joints[i] } else { 0 }),
        weights: weights.map(|w| w / sum),
    }
}

fn joint_bounds(positions: &[[f32; 3]], influences: &[Influences]) -> Vec<Option<Aabb>> {
    let mut boxes: Vec<Option<Aabb>> = Vec::new();
    for (&position, influences) in positions.iter().zip(influences) {
        let point = Aabb { min: position.into(), max: position.into() };
        for (&joint, _) in
            influences.joints.iter().zip(influences.weights).filter(|(_, w)| *w > 0.0)
        {
            let joint = usize::from(joint);
            if joint >= boxes.len() {
                boxes.resize(joint + 1, None);
            }
            boxes[joint] = Some(boxes[joint].map_or(point, |b| b.union(&point)));
        }
    }
    boxes
}

fn bounds(positions: &[[f32; 3]]) -> Aabb {
    Aabb::from_points(positions.iter().copied().map(Vec3::from))
        .unwrap_or(Aabb { min: Vec3::ZERO, max: Vec3::ZERO })
}

fn check_attribute<const N: usize>(
    attribute: &'static str,
    values: &[[f32; N]],
    expected: usize,
) -> Result<(), GeometryError> {
    if values.len() != expected {
        return Err(GeometryError::AttributeLength { attribute, actual: values.len(), expected });
    }
    match values.iter().position(|v| !v.iter().all(|c| c.is_finite())) {
        Some(at) => Err(GeometryError::NotFinite { attribute, at }),
        None => Ok(()),
    }
}

/// Area-weighted vertex normals. Unused vertices get +Y.
fn smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(positions[triangle[k] as usize]));
        let normal = (b - a).cross(c - a);
        for &index in triangle {
            sums[index as usize] += normal;
        }
    }
    sums.into_iter().map(|n| n.normalize_or(Vec3::Y).to_array()).collect()
}

fn finish(
    kind: &'static str,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
) -> Geometry {
    let bounds = bounds(&positions);
    let (influences, joint_bounds) = (Vec::new(), Vec::new());
    Geometry(Arc::new(GeometryData {
        kind,
        positions,
        normals,
        uvs,
        light_uvs: None,
        colors: Vec::new(),
        tint_mask: Vec::new(),
        indices,
        bounds,
        influences,
        joint_bounds,
    }))
}

/// Accumulates patches of a parametric surface.
#[derive(Default)]
pub(crate) struct Surface {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) uvs: Vec<[f32; 2]>,
    pub(crate) indices: Vec<u32>,
}

impl Surface {
    /// Adds a `columns` x `rows` grid. `vertex` maps `(s, t)` in `0.0..=1.0` to a
    /// position and normal, where (d/ds) x (d/dt) must point along the normal.
    pub(crate) fn grid(
        &mut self,
        columns: u32,
        rows: u32,
        vertex: impl Fn(f32, f32) -> (Vec3, Vec3),
    ) {
        let base = self.positions.len() as u32;
        for row in 0..=rows {
            for column in 0..=columns {
                let (s, t) = (column as f32 / columns as f32, row as f32 / rows as f32);
                let (position, normal) = vertex(s, t);
                self.positions.push(position.to_array());
                self.normals.push(normal.to_array());
                self.uvs.push([s, t]);
            }
        }
        let stride = columns + 1;
        for row in 0..rows {
            for column in 0..columns {
                let a = base + row * stride + column;
                let (b, c, d) = (a + 1, a + stride + 1, a + stride);
                for triangle in [[a, b, c], [a, c, d]] {
                    // Rows that collapse to a point, such as a sphere's poles,
                    // would otherwise contribute zero-area triangles.
                    let [p, q, r] = triangle.map(|i| self.positions[i as usize]);
                    if p != q && q != r && r != p {
                        self.indices.extend(triangle);
                    }
                }
            }
        }
    }

    /// Sweeps a `(radius, height, normal)` profile around +Y, listed so that the
    /// outside is on its right-hand side.
    pub(crate) fn revolve(
        &mut self,
        segments: u32,
        rows: u32,
        profile: impl Fn(f32) -> (f32, f32, Vec3),
    ) {
        self.grid(segments, rows, |s, t| {
            let (radius, height, normal) = profile(t);
            // Reuse angle 0 at the seam so that it closes exactly.
            let (sin, cos) = if s == 1.0 { (0.0, 1.0) } else { (s * TAU).sin_cos() };
            let around = |r: f32, y: f32| Vec3::new(r * sin, y, r * cos);
            (around(radius, height), around(normal.x, normal.y))
        });
    }

    pub(crate) fn finish(self, kind: &'static str) -> Geometry {
        finish(kind, self.positions, self.normals, self.uvs, self.indices)
    }
}

/// A box centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxGeometry {
    /// Size along X.
    pub width: f32,
    /// Size along Y.
    pub height: f32,
    /// Size along Z.
    pub depth: f32,
}

impl BoxGeometry {
    /// Creates a box.
    pub fn new(width: f32, height: f32, depth: f32) -> Self {
        Self { width, height, depth }
    }
}

impl From<BoxGeometry> for Geometry {
    fn from(shape: BoxGeometry) -> Self {
        let half = Vec3::new(shape.width, shape.height, shape.depth) * 0.5;
        let mut surface = Surface::default();
        // (right, up) as seen from outside each face.
        for (u, v) in [
            (Vec3::NEG_Z, Vec3::Y),
            (Vec3::Z, Vec3::Y),
            (Vec3::X, Vec3::NEG_Z),
            (Vec3::X, Vec3::Z),
            (Vec3::X, Vec3::Y),
            (Vec3::NEG_X, Vec3::Y),
        ] {
            let normal = u.cross(v);
            surface.grid(1, 1, |s, t| {
                ((normal + u * (2.0 * s - 1.0) + v * (2.0 * t - 1.0)) * half, normal)
            });
        }
        surface.finish("box")
    }
}

/// A flat rectangle in the XY plane, facing +Z. Rotate it by -90° about X for a
/// floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneGeometry {
    /// Size along X.
    pub width: f32,
    /// Size along Y.
    pub height: f32,
}

impl PlaneGeometry {
    /// Creates a plane.
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

impl From<PlaneGeometry> for Geometry {
    fn from(shape: PlaneGeometry) -> Self {
        let mut surface = Surface::default();
        surface.grid(1, 1, |s, t| {
            (Vec3::new((s - 0.5) * shape.width, (t - 0.5) * shape.height, 0.0), Vec3::Z)
        });
        surface.finish("plane")
    }
}

/// A sphere centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SphereGeometry {
    /// Radius.
    pub radius: f32,
    /// Segments around the equator; at least 3 are used.
    pub width_segments: u32,
    /// Segments from pole to pole; at least 2 are used.
    pub height_segments: u32,
}

impl SphereGeometry {
    /// Creates a sphere with 32 x 16 segments.
    pub fn new(radius: f32) -> Self {
        Self { radius, width_segments: 32, height_segments: 16 }
    }

    /// Sets the segment counts.
    #[must_use]
    pub fn segments(mut self, width: u32, height: u32) -> Self {
        self.width_segments = width;
        self.height_segments = height;
        self
    }
}

impl From<SphereGeometry> for Geometry {
    fn from(shape: SphereGeometry) -> Self {
        let mut surface = Surface::default();
        surface.revolve(shape.width_segments.max(3), shape.height_segments.max(2), |t| {
            // Exact poles: sin(PI) is not quite zero in f32.
            let (sin, cos) = match t {
                0.0 => (0.0, 1.0),
                1.0 => (0.0, -1.0),
                _ => (t * TAU * 0.5).sin_cos(),
            };
            (sin * shape.radius, -cos * shape.radius, Vec3::new(sin, -cos, 0.0))
        });
        surface.finish("sphere")
    }
}

/// A capped cylinder around the Y axis, centred on the origin. Different radii
/// make a truncated cone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CylinderGeometry {
    /// Radius at the top.
    pub radius_top: f32,
    /// Radius at the bottom.
    pub radius_bottom: f32,
    /// Size along Y.
    pub height: f32,
    /// Segments around the axis; at least 3 are used.
    pub radial_segments: u32,
}

impl CylinderGeometry {
    /// Creates a cylinder with 32 segments.
    pub fn new(radius_top: f32, radius_bottom: f32, height: f32) -> Self {
        Self { radius_top, radius_bottom, height, radial_segments: 32 }
    }

    /// Sets the segment count.
    #[must_use]
    pub fn segments(mut self, radial: u32) -> Self {
        self.radial_segments = radial;
        self
    }

    fn build(self, kind: &'static str) -> Geometry {
        let (top, bottom, half) = (self.radius_top, self.radius_bottom, self.height * 0.5);
        let segments = self.radial_segments.max(3);
        let side = Vec3::new(self.height, bottom - top, 0.0).normalize_or(Vec3::X);
        let mut surface = Surface::default();
        surface
            .revolve(segments, 1, |t| (bottom + (top - bottom) * t, (2.0 * t - 1.0) * half, side));
        if bottom > 0.0 {
            surface.revolve(segments, 1, |t| (bottom * t, -half, Vec3::NEG_Y));
        }
        if top > 0.0 {
            surface.revolve(segments, 1, |t| (top * (1.0 - t), half, Vec3::Y));
        }
        surface.finish(kind)
    }
}

impl From<CylinderGeometry> for Geometry {
    fn from(shape: CylinderGeometry) -> Self {
        shape.build("cylinder")
    }
}

/// A cone around the Y axis with its tip up, centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConeGeometry {
    /// Radius of the base.
    pub radius: f32,
    /// Size along Y.
    pub height: f32,
    /// Segments around the axis; at least 3 are used.
    pub radial_segments: u32,
}

impl ConeGeometry {
    /// Creates a cone with 32 segments.
    pub fn new(radius: f32, height: f32) -> Self {
        Self { radius, height, radial_segments: 32 }
    }

    /// Sets the segment count.
    #[must_use]
    pub fn segments(mut self, radial: u32) -> Self {
        self.radial_segments = radial;
        self
    }
}

impl From<ConeGeometry> for Geometry {
    fn from(shape: ConeGeometry) -> Self {
        CylinderGeometry::new(0.0, shape.radius, shape.height)
            .segments(shape.radial_segments)
            .build("cone")
    }
}

/// A doughnut lying in the XY plane, centred on the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TorusGeometry {
    /// Distance from the centre to the middle of the tube.
    pub radius: f32,
    /// Radius of the tube.
    pub tube: f32,
    /// Segments around the tube; at least 3 are used.
    pub radial_segments: u32,
    /// Segments around the ring; at least 3 are used.
    pub tubular_segments: u32,
}

impl TorusGeometry {
    /// Creates a torus with 16 x 48 segments.
    pub fn new(radius: f32, tube: f32) -> Self {
        Self { radius, tube, radial_segments: 16, tubular_segments: 48 }
    }

    /// Sets the segment counts.
    #[must_use]
    pub fn segments(mut self, radial: u32, tubular: u32) -> Self {
        self.radial_segments = radial;
        self.tubular_segments = tubular;
        self
    }
}

impl From<TorusGeometry> for Geometry {
    fn from(shape: TorusGeometry) -> Self {
        let mut surface = Surface::default();
        surface.revolve(shape.tubular_segments.max(3), shape.radial_segments.max(3), |t| {
            let (sin, cos) = if t == 1.0 { (0.0, 1.0) } else { (t * TAU).sin_cos() };
            (shape.radius + shape.tube * cos, shape.tube * sin, Vec3::new(cos, sin, 0.0))
        });
        // Swept around Y; three.js lays the ring in the XY plane.
        for v in surface.positions.iter_mut().chain(&mut surface.normals) {
            *v = [v[0], -v[2], v[1]];
        }
        surface.finish("torus")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn influences_are_normalised_and_checked() {
        let corners = || vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let build =
            |joints, weights| BufferGeometry::new(corners()).influences(joints, weights).build();
        let joints = vec![[2, 0, 900, 0], [1, 3, 0, 0], [3, 7, 7, 7]];
        let weights = vec![[0.0, 2.0, 0.0, 0.0], [1.0, 3.0, 0.0, 0.0], [0.0; 4]];
        let geometry = build(joints.clone(), weights.clone()).unwrap();
        let influences = geometry.influences();
        // Unused joints need not exist, and every vertex follows something.
        assert_eq!(influences[0], Influences { joints: [0; 4], weights: [0.0, 1.0, 0.0, 0.0] });
        assert_eq!(
            influences[1],
            Influences { joints: [1, 3, 0, 0], weights: [0.25, 0.75, 0.0, 0.0] }
        );
        assert_eq!(
            influences[2],
            Influences { joints: [3, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] }
        );
        assert_eq!(geometry.joint_count(), 4);

        let error = build(joints[..2].to_vec(), weights.clone()).unwrap_err();
        assert!(error.to_string().contains("joints has 2 entries"), "{error}");
        assert!(build(joints, vec![[f32::NAN; 4]; 3]).is_err());
    }
    use std::f32::consts::PI;

    fn triangles(g: &Geometry) -> impl Iterator<Item = ([Vec3; 3], Vec3)> + '_ {
        g.indices().as_chunks::<3>().0.iter().map(|t| {
            let at = |values: &[[f32; 3]], k: usize| Vec3::from(values[t[k] as usize]);
            let corners = [0, 1, 2].map(|k| at(g.positions(), k));
            (corners, (0..3).map(|k| at(g.normals(), k)).sum::<Vec3>())
        })
    }

    /// Signed volume by the divergence theorem: right only if the surface is
    /// closed and every triangle winds outwards.
    fn volume(g: &Geometry) -> f32 {
        triangles(g).map(|([a, b, c], _)| a.dot(b.cross(c)) / 6.0).sum()
    }

    fn solids() -> [(Geometry, f32); 6] {
        [
            (BoxGeometry::new(1.0, 2.0, 3.0).into(), 6.0),
            (SphereGeometry::new(2.0).segments(128, 64).into(), 4.0 / 3.0 * PI * 8.0),
            (CylinderGeometry::new(1.0, 1.0, 2.0).segments(256).into(), 2.0 * PI),
            (CylinderGeometry::new(1.0, 2.0, 3.0).segments(256).into(), 7.0 * PI),
            (ConeGeometry::new(1.0, 3.0).segments(256).into(), PI),
            (TorusGeometry::new(3.0, 1.0).segments(128, 256).into(), 6.0 * PI * PI),
        ]
    }

    #[test]
    fn solids_are_closed_and_enclose_the_analytic_volume() {
        for (g, expected) in solids() {
            let v = volume(&g);
            assert!((v / expected - 1.0).abs() < 0.005, "{}: {v} != {expected}", g.kind());
        }
    }

    #[test]
    fn winding_agrees_with_unit_normals() {
        let plane = (PlaneGeometry::new(2.0, 1.0).into(), 0.0);
        for (g, _) in solids().into_iter().chain([plane]) {
            for n in g.normals() {
                assert!((Vec3::from(*n).length() - 1.0).abs() < 1e-5, "{} normal {n:?}", g.kind());
            }
            for ([a, b, c], normal) in triangles(&g) {
                let face = (b - a).cross(c - a);
                assert!(face.length() > 0.0, "{} has a zero-area triangle", g.kind());
                assert!(face.dot(normal) > 0.0, "{} winds inwards", g.kind());
            }
        }
    }

    #[test]
    fn bounds_match_dimensions() {
        let b = Geometry::from(BoxGeometry::new(1.0, 2.0, 3.0)).bounds();
        assert_eq!((b.min, b.max), (Vec3::new(-0.5, -1.0, -1.5), Vec3::new(0.5, 1.0, 1.5)));
        let t = Geometry::from(TorusGeometry::new(3.0, 1.0)).bounds();
        assert!((t.max.x - 4.0).abs() < 1e-5 && (t.max.z - 1.0).abs() < 1e-5, "{t:?}");
    }

    #[test]
    fn segment_counts_are_clamped_to_something_drawable() {
        assert!(Geometry::from(SphereGeometry::new(1.0).segments(0, 0)).triangle_count() > 0);
        assert!(Geometry::from(TorusGeometry::new(1.0, 0.1).segments(0, 0)).triangle_count() > 0);
    }

    #[test]
    fn invalid_buffers_are_rejected_with_the_reason() {
        let p = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let build = |b: BufferGeometry| b.build().map(|_| ()).unwrap_err();
        assert_eq!(build(BufferGeometry::new(vec![])), GeometryError::Empty);
        assert_eq!(
            build(BufferGeometry::new(p.clone()).indices(vec![0, 1])),
            GeometryError::PartialTriangle(2)
        );
        assert_eq!(
            build(BufferGeometry::new(p.clone()).indices(vec![0, 1, 3])),
            GeometryError::IndexOutOfRange { at: 2, index: 3, vertices: 3 }
        );
        assert_eq!(
            build(BufferGeometry::new(p.clone()).uvs(vec![[0.0; 2]])),
            GeometryError::AttributeLength { attribute: "uvs", actual: 1, expected: 3 }
        );
        let mut nan = p;
        nan[1][2] = f32::NAN;
        assert_eq!(
            build(BufferGeometry::new(nan)),
            GeometryError::NotFinite { attribute: "positions", at: 1 }
        );
    }

    #[test]
    fn shapes_can_be_moved_before_they_are_used() {
        let g = Geometry::from(BoxGeometry::new(1.0, 2.0, 4.0));
        let size = |g: &Geometry| (g.bounds().min, g.bounds().max);
        let moved = g.translated(1.0, 0.0, 0.0);
        assert_eq!(size(&moved), (Vec3::new(0.5, -1.0, -2.0), Vec3::new(1.5, 1.0, 2.0)));
        // A quarter turn about Y swaps x and z.
        let (min, max) = size(&g.rotated(0.0, 90.0, 0.0));
        assert!(min.abs_diff_eq(Vec3::new(-2.0, -1.0, -0.5), 1e-5), "{min}");
        assert!(max.abs_diff_eq(Vec3::new(2.0, 1.0, 0.5), 1e-5), "{max}");
        // Mirrored, it is still closed and its triangles still face outwards.
        let mirrored = g.scaled(-2.0, 1.0, 1.0);
        assert!((volume(&mirrored) - 16.0).abs() < 1e-4);
        for ([a, b, c], normal) in triangles(&mirrored) {
            assert!((b - a).cross(c - a).dot(normal) > 0.0);
        }
        // On a cone that is stretched, normals stay perpendicular to the surface.
        let cone = Geometry::from(ConeGeometry::new(1.0, 1.0)).scaled(1.0, 3.0, 1.0);
        // Its side falls 3 for each 1 outwards, so its normals rise 1 for each 3.
        let n = Vec3::from(cone.normals()[0]);
        assert!((n.y - 1.0 / 10.0_f32.sqrt()).abs() < 1e-5, "{n}");
        assert_eq!(g.positions().len(), 24, "the original is unchanged");
    }

    #[test]
    fn merging_keeps_every_part_as_it_was() {
        let red = Geometry::from(BoxGeometry::new(1.0, 1.0, 1.0)).colored(0xff0000);
        let plain = Geometry::from(BoxGeometry::new(2.0, 2.0, 2.0)).translated(5.0, 0.0, 0.0);
        let both = Geometry::merge(&[red.clone(), plain.clone()]).unwrap();
        assert_eq!(both.kind(), "merged");
        assert!((volume(&both) - 9.0).abs() < 1e-4);
        assert_eq!(both.bounds().max, Vec3::new(6.0, 1.0, 1.0));
        assert_eq!(both.positions().len(), 48);
        assert_eq!((both.colors()[23], both.colors()[24]), (Color::hex(0xff0000), Color::WHITE));
        assert!(Geometry::merge(&[plain.clone(), plain.clone()]).unwrap().colors().is_empty());
        let marked = Geometry::merge(&[red.tintable(1.0), plain.clone()]).unwrap();
        assert_eq!((marked.tint_mask()[23], marked.tint_mask()[24]), (1.0, 0.0));

        assert_eq!(Geometry::merge(&[]).unwrap_err(), GeometryError::Empty);
        let corners = vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let posed = BufferGeometry::new(corners.clone());
        let posed = posed.influences(vec![[0; 4]; 3], vec![[1.0; 4]; 3]).build().unwrap();
        assert_eq!(Geometry::merge(&[plain, posed]).unwrap_err(), GeometryError::MixedInfluences);
        let short = BufferGeometry::new(corners).colors(vec![Color::WHITE]).build();
        assert!(matches!(
            short,
            Err(GeometryError::AttributeLength { attribute: "colors", actual: 1, expected: 3 })
        ));
    }

    #[test]
    fn clones_share_data() {
        let a = Geometry::from(BoxGeometry::new(1.0, 1.0, 1.0));
        assert!(a.ptr_eq(&a.clone()));
        assert!(!a.ptr_eq(&BoxGeometry::new(1.0, 1.0, 1.0).into()));
    }
}
