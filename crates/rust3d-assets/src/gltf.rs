//! Models in the glTF 2.0 format, `.gltf` and `.glb`.

use std::{
    collections::{HashMap, HashSet},
    f32::consts::FRAC_PI_2,
    fs, io,
    path::Path,
};

use gltf::{
    accessor::DataType,
    animation::{Interpolation, Property},
    buffer::Source as BufferSource,
    image::Source as ImageSource,
    json::Value,
    khr_lights_punctual::Kind as LightKind,
    material::AlphaMode as GltfAlphaMode,
    mesh::{Mode, Semantic},
    texture::{MagFilter, WrappingMode},
};
use rust3d_core::{
    AlphaMode, Animation, BasicMaterial, BufferGeometry, Channel, Color, Curve, CurveError,
    CurveValue, DirectionalLight, Filter, Geometry, GeometryError, Joint, Light, Material, Mesh,
    Object3D, ObjectId, PointLight, Scene, SpotLight, StandardMaterial, Texture, Transform, Wrap,
    math::{Mat4, Quat, Vec3, Vec4},
};

use crate::{Image, ImageError};

/// Extensions that are understood well enough to load files that insist on them.
const SUPPORTED: [&str; 5] = [
    "KHR_lights_punctual",
    "KHR_materials_emissive_strength",
    "KHR_materials_unlit",
    "KHR_mesh_quantization",
    TRANSFORM,
];

const TRANSFORM: &str = "KHR_texture_transform";

/// Largest number of values in an accessor without data, which is all zeros.
const MAX_ZEROS: usize = 1 << 24;

/// A glTF model.
///
/// ```no_run
/// use rust3d_assets::Gltf;
/// use rust3d_core::Scene;
///
/// let duck = Gltf::load("duck.glb")?;
/// let mut scene = Scene::new();
/// // Copies share vertices and textures, so more ducks are cheap.
/// for x in 0..3 {
///     let id = scene.add_scene(&duck.scene);
///     scene[id].transform.position.x = x as f32 * 2.0;
/// }
/// # Ok::<(), rust3d_assets::GltfError>(())
/// ```
///
/// Loaded are the node hierarchy, triangles, materials with their textures,
/// directional and point lights, and animations of nodes. Of animations that move
/// the same nodes, the first plays; choose another with [`Scene::play`]. Skins follow
/// their skeletons. Not yet loaded are morph targets and cameras; [`warnings`](Self::warnings) tells which of
/// those that change the picture a file has.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Gltf {
    /// The model. Put it into another scene with [`Scene::add_scene`].
    pub scene: Scene,
    /// What the file contains that is not shown as intended.
    pub warnings: Vec<String>,
}

/// A glTF file could not be used.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GltfError {
    /// A file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file, as the model names it.
        path: String,
        /// Why.
        source: io::Error,
    },
    /// Not glTF, or not valid.
    #[error("not a valid glTF file: {0}")]
    Format(#[from] gltf::Error),
    /// The file cannot be shown without something this crate lacks.
    #[error("the file requires {}, which rust3d does not support{}", .0.join(", "), hint(.0))]
    Extensions(Vec<String>),
    /// An image is missing or damaged.
    #[error("cannot use image {image}: {source}")]
    Image {
        /// Its position in the file's list of images.
        image: usize,
        /// Why.
        source: ImageError,
    },
    /// Vertices make no sense.
    #[error("mesh {mesh:?}: {source}")]
    Geometry {
        /// The mesh's name.
        mesh: String,
        /// Why.
        source: GeometryError,
    },
    /// Numbers in the file contradict each other.
    #[error("damaged glTF file: {0}")]
    Damaged(String),
}

fn hint(extensions: &[String]) -> &'static str {
    let compressed = ["KHR_draco", "EXT_meshopt", "KHR_meshopt", "KHR_texture_basisu"];
    if extensions.iter().any(|e| compressed.iter().any(|c| e.starts_with(c))) {
        "; export it again without compression"
    } else {
        ""
    }
}

fn damaged<T>(message: impl Into<String>) -> Result<T, GltfError> {
    Err(GltfError::Damaged(message.into()))
}

impl Gltf {
    /// Loads a `.glb` or `.gltf` file and the files it refers to.
    ///
    /// # Errors
    ///
    /// Fails if a file is missing, damaged, or requires an unsupported extension.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, GltfError> {
        let path = path.as_ref();
        let data = fs::read(path)
            .map_err(|source| GltfError::Io { path: path.display().to_string(), source })?;
        let directory = path.parent().unwrap_or(Path::new(""));
        Self::parse(&data, |name| fs::read(directory.join(name)))
    }

    /// Reads a model from memory, using `read` to get other files it refers to.
    ///
    /// # Errors
    ///
    /// See [`load`](Self::load).
    pub fn parse(
        data: &[u8],
        mut read: impl FnMut(&str) -> io::Result<Vec<u8>>,
    ) -> Result<Self, GltfError> {
        // The library subtracts the size of the header from this without looking.
        if data.starts_with(b"glTF") && data.get(8..12).is_some_and(|size| unsigned(size) < 12) {
            return damaged("the file claims to be shorter than its header");
        }
        let gltf::Gltf { document, blob } = gltf::Gltf::from_slice_without_validation(data)?;
        let mut json = document.into_json();
        // Checked here rather than by the library, which knows fewer.
        let unsupported: Vec<String> = json
            .extensions_required
            .drain(..)
            .filter(|name| !SUPPORTED.contains(&name.as_str()))
            .collect();
        if !unsupported.is_empty() {
            return Err(GltfError::Extensions(unsupported));
        }
        check(&mut json)?;
        let document = gltf::Document::from_json(json)?;

        let mut buffers = Vec::new();
        for buffer in document.buffers() {
            let data = match buffer.source() {
                BufferSource::Bin => blob.clone().unwrap_or_default(),
                BufferSource::Uri(uri) => resolve(uri, &mut read)?,
            };
            if data.len() < buffer.length() {
                let (index, expected, actual) = (buffer.index(), buffer.length(), data.len());
                return damaged(format!("buffer {index} has {actual} of {expected} bytes"));
            }
            buffers.push(data);
        }
        let mut importer = Importer {
            buffers,
            read: &mut read,
            textures: HashMap::new(),
            materials: HashMap::new(),
            meshes: HashMap::new(),
            scene: Scene::new(),
            nodes: HashMap::new(),
            skinned: Vec::new(),
            warnings: Vec::new(),
        };
        for name in document.extensions_used().filter(|name| !SUPPORTED.contains(name)) {
            importer.warn(format!("{name} is ignored"));
        }
        match document.default_scene().or_else(|| document.scenes().next()) {
            Some(scene) => importer.nodes(scene.nodes())?,
            None => importer.warn("the file contains no scene"),
        }
        importer.skins(&document)?;
        importer.animations(&document)?;
        Ok(Self { scene: importer.scene, warnings: importer.warnings })
    }
}

/// Refuses files that would make the library panic, which it does for these
/// although it finds most other mistakes itself.
fn check(json: &mut gltf::json::Root) -> Result<(), GltfError> {
    use gltf::json::{image::MimeType, validation::Checked};

    for primitive in json.meshes.iter().flat_map(|mesh| &mesh.primitives) {
        let positions = primitive.attributes.get(&Checked::Valid(Semantic::Positions));
        if let Some(positions) = positions.filter(|p| p.value() >= json.accessors.len()) {
            return damaged(format!("there is no accessor {}", positions.value()));
        }
    }
    for (index, animation) in json.animations.iter().enumerate() {
        for target in animation.channels.iter().map(|channel| &channel.target) {
            if target.node.value() >= json.nodes.len() || target.path == Checked::Invalid {
                return damaged(format!("animation {index} moves something that does not exist"));
            }
        }
    }
    for (index, image) in json.images.iter_mut().enumerate() {
        if image.uri.is_none() && image.buffer_view.is_none() {
            return damaged(format!("image {index} has no data"));
        }
        // Required, but not needed: the data tells what it is.
        image.mime_type.get_or_insert_with(|| MimeType(String::new()));
    }
    Ok(())
}

/// Gets the data behind a URI: part of the URI itself, or a file.
fn resolve(
    uri: &str,
    read: &mut dyn FnMut(&str) -> io::Result<Vec<u8>>,
) -> Result<Vec<u8>, GltfError> {
    use base64::{Engine, prelude::BASE64_STANDARD};

    if let Some(rest) = uri.strip_prefix("data:") {
        let data = rest.split_once(";base64,").and_then(|(_, d)| BASE64_STANDARD.decode(d).ok());
        return data.map_or_else(|| damaged("a data URI is not valid base64"), Ok);
    }
    let path = percent_decoded(uri);
    read(&path).map_err(|source| GltfError::Io { path, source })
}

/// Turns `%20` into a space, and so on. Leaves alone what is not an escape.
fn percent_decoded(uri: &str) -> String {
    let mut bytes = Vec::with_capacity(uri.len());
    let mut rest = uri.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = tail.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|hex| u8::from_str_radix(str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| uri.to_owned())
}

/// Which texture coordinates a material uses, and how it changes them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coordinates {
    set: u32,
    offset: [f32; 2],
    rotation: f32,
    scale: [f32; 2],
}

impl Default for Coordinates {
    fn default() -> Self {
        Self { set: 0, offset: [0.0; 2], rotation: 0.0, scale: [1.0; 2] }
    }
}

impl Coordinates {
    /// Reads `KHR_texture_transform`, given as JSON because the library knows it for
    /// some kinds of texture only.
    fn new(set: u32, transform: Option<&Value>) -> Self {
        let number = |value: &Value| value.as_f64().map(|v| v as f32);
        let field = |name| transform.and_then(|t| t.get(name));
        let pair = |name, default| {
            let value = field(name).and_then(Value::as_array);
            let pair = value.and_then(|v| Some([number(v.first()?)?, number(v.get(1)?)?]));
            pair.unwrap_or(default)
        };
        Self {
            set: field("texCoord").and_then(Value::as_u64).map_or(set, |set| set as u32),
            offset: pair("offset", [0.0; 2]),
            rotation: field("rotation").and_then(number).unwrap_or(0.0),
            scale: pair("scale", [1.0; 2]),
        }
    }

    /// Converts to this framework's coordinates, which start at the bottom left.
    fn apply(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.rotation.sin_cos();
        let (u, v) = (u * self.scale[0], v * self.scale[1]);
        [cos * u + sin * v + self.offset[0], 1.0 - (cos * v - sin * u + self.offset[1])]
    }
}

struct Importer<'a> {
    buffers: Vec<Vec<u8>>,
    read: &'a mut dyn FnMut(&str) -> io::Result<Vec<u8>>,
    /// By image.
    textures: HashMap<usize, Texture>,
    /// By index; `None` is the default material.
    materials: HashMap<Option<usize>, (Material, Coordinates)>,
    /// By mesh: its parts.
    meshes: HashMap<usize, Vec<Mesh>>,
    scene: Scene,
    /// By node: what it became.
    nodes: HashMap<usize, ObjectId>,
    /// Meshes that follow a skeleton, and the index of their skin.
    skinned: Vec<(ObjectId, usize)>,
    warnings: Vec<String>,
}

impl Importer<'_> {
    fn warn(&mut self, message: impl Into<String>) {
        let message = message.into();
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    fn nodes<'d>(&mut self, roots: impl Iterator<Item = gltf::Node<'d>>) -> Result<(), GltfError> {
        let mut pending: Vec<(gltf::Node<'d>, Option<ObjectId>)> =
            roots.map(|node| (node, None)).collect();
        pending.reverse();
        let mut seen = HashSet::new();
        while let Some((node, parent)) = pending.pop() {
            if !seen.insert(node.index()) {
                return damaged(format!("node {} is in more than one place", node.index()));
            }
            let mut objects = self.objects(&node)?;
            // One object is the node itself. More than one need a group.
            let mut object = if objects.len() == 1 { objects.remove(0) } else { Object3D::group() };
            object.name = node
                .name()
                .or_else(|| node.mesh()?.name())
                .or_else(|| node.light()?.name())
                .unwrap_or_default()
                .to_owned();
            object.transform = self.transform(&node);
            let id = self.add(parent, object);
            self.nodes.insert(node.index(), id);
            let mut parts = vec![id];
            parts.extend(objects.into_iter().map(|part| self.add(Some(id), part)));
            if let Some(skin) = node.skin() {
                parts.retain(|&part| self.scene[part].mesh().is_some());
                self.skinned.extend(parts.into_iter().map(|part| (part, skin.index())));
            }
            let children: Vec<_> = node.children().map(|child| (child, Some(id))).collect();
            pending.extend(children.into_iter().rev());
        }
        Ok(())
    }

    fn add(&mut self, parent: Option<ObjectId>, object: Object3D) -> ObjectId {
        match parent {
            Some(parent) => self.scene.add_child(parent, object).expect("parents are added first"),
            None => self.scene.add(object),
        }
    }

    fn transform(&mut self, node: &gltf::Node<'_>) -> Transform {
        match node.transform() {
            gltf::scene::Transform::Decomposed { translation, rotation, scale } => Transform {
                position: translation.into(),
                rotation: Quat::from_array(rotation).normalize(),
                scale: scale.into(),
            },
            gltf::scene::Transform::Matrix { matrix } => {
                let matrix = Mat4::from_cols_array_2d(&matrix);
                let (scale, rotation, position) = matrix.to_scale_rotation_translation();
                let transform = Transform { position, rotation, scale };
                let tolerance = 1e-3 * scale.abs().max_element().max(1.0);
                if !transform.matrix().abs_diff_eq(matrix, tolerance) {
                    self.warn(format!(
                        "node {:?} has a skewed matrix, which is only approximated",
                        node.name().unwrap_or_default()
                    ));
                }
                if transform.is_finite() {
                    transform
                } else {
                    Transform { position, ..Transform::IDENTITY }
                }
            }
        }
    }

    /// What a node shows, not counting its children.
    fn objects(&mut self, node: &gltf::Node<'_>) -> Result<Vec<Object3D>, GltfError> {
        let mut objects = Vec::new();
        if let Some(mesh) = node.mesh() {
            if !self.meshes.contains_key(&mesh.index()) {
                let parts = self.mesh(&mesh)?;
                self.meshes.insert(mesh.index(), parts);
            }
            objects.extend(self.meshes[&mesh.index()].iter().cloned().map(Object3D::from));
        }
        if let Some(light) = node.light() {
            let [r, g, b] = light.color();
            let (color, intensity) = (Color::linear(r, g, b), light.intensity());
            let light: Light = match light.kind() {
                LightKind::Directional => DirectionalLight::new(color, intensity).into(),
                LightKind::Point => PointLight::new(color, intensity).into(),
                LightKind::Spot { inner_cone_angle, outer_cone_angle } => {
                    let outer = outer_cone_angle.clamp(1e-3, FRAC_PI_2);
                    let penumbra = (1.0 - inner_cone_angle / outer).clamp(0.0, 1.0);
                    let light = SpotLight::new(color, intensity);
                    light.angle(outer.to_degrees()).penumbra(penumbra).into()
                }
            };
            objects.push(light.into());
        }
        Ok(objects)
    }

    fn mesh(&mut self, mesh: &gltf::Mesh<'_>) -> Result<Vec<Mesh>, GltfError> {
        let mut parts = Vec::new();
        for primitive in mesh.primitives() {
            let (material, coordinates) = self.material(&primitive.material())?;
            if let Some(geometry) = self.geometry(mesh, &primitive, coordinates)? {
                parts.push(Mesh::new(geometry, material));
            }
        }
        Ok(parts)
    }

    fn geometry(
        &mut self,
        mesh: &gltf::Mesh<'_>,
        primitive: &gltf::Primitive<'_>,
        coordinates: Coordinates,
    ) -> Result<Option<Geometry>, GltfError> {
        if primitive.morph_targets().len() > 0 {
            self.warn("morph targets are not applied");
        }
        let Some(positions) = primitive.get(&Semantic::Positions) else {
            self.warn("a mesh without positions is left out");
            return Ok(None);
        };
        let mut positions = self.vectors::<3>(&positions)?;
        let indices = match primitive.indices() {
            Some(indices) => self.indices(&indices)?,
            None => (0..positions.len() as u32).collect(),
        };
        let mut indices: Vec<u32> = match primitive.mode() {
            Mode::Triangles => indices,
            // Every other triangle of a strip is wound the other way.
            Mode::TriangleStrip => indices
                .windows(3)
                .enumerate()
                .flat_map(|(i, w)| if i % 2 == 0 { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] })
                .collect(),
            Mode::TriangleFan => {
                indices.windows(2).skip(1).flat_map(|w| [indices[0], w[0], w[1]]).collect()
            }
            _ => {
                self.warn("points and lines are left out");
                return Ok(None);
            }
        };
        if indices.is_empty() {
            return Ok(None);
        }
        let mut uvs = match primitive.get(&Semantic::TexCoords(coordinates.set)) {
            Some(uvs) => self.vectors::<2>(&uvs)?,
            None => Vec::new(),
        };
        for uv in &mut uvs {
            *uv = coordinates.apply(*uv);
        }
        let mut influences =
            match (primitive.get(&Semantic::Joints(0)), primitive.get(&Semantic::Weights(0))) {
                (Some(joints), Some(weights)) => {
                    // Whole numbers of at most 16 bits, so nothing is lost.
                    let joints =
                        self.vectors::<4>(&joints)?.into_iter().map(|j| j.map(|v| v as u16));
                    Some((joints.collect::<Vec<_>>(), self.vectors::<4>(&weights)?))
                }
                _ => None,
            };
        let mut colors = match primitive.get(&Semantic::Colors(0)) {
            Some(colors) => self.colors(&colors, primitive)?,
            None => Vec::new(),
        };
        if primitive.get(&Semantic::Joints(1)).is_some() {
            self.warn("vertices follow only the first four of their joints");
        }
        let normals = match primitive.get(&Semantic::Normals) {
            Some(normals) => {
                let unit = |n: [f32; 3]| Vec3::from(n).normalize_or(Vec3::Y).to_array();
                Some(self.vectors::<3>(&normals)?.into_iter().map(unit).collect())
            }
            // The standard asks for flat faces then, which cannot share vertices.
            None => {
                let vertices = positions.len();
                if let Some(index) = indices.iter().find(|i| **i as usize >= vertices) {
                    return damaged(format!("index {index} of {vertices} vertices"));
                }
                positions = indices.iter().map(|&i| positions[i as usize]).collect();
                if !uvs.is_empty() {
                    if uvs.len() < vertices {
                        return damaged("there are fewer texture coordinates than vertices");
                    }
                    uvs = indices.iter().map(|&i| uvs[i as usize]).collect();
                }
                if !colors.is_empty() {
                    if colors.len() < vertices {
                        return damaged("there are fewer colours than vertices");
                    }
                    colors = indices.iter().map(|&i| colors[i as usize]).collect();
                }
                if let Some((joints, weights)) = &mut influences {
                    if joints.len() < vertices || weights.len() < vertices {
                        return damaged("there are fewer joints or weights than vertices");
                    }
                    *joints = indices.iter().map(|&i| joints[i as usize]).collect();
                    *weights = indices.iter().map(|&i| weights[i as usize]).collect();
                }
                indices = (0..indices.len() as u32).collect();
                None
            }
        };
        let mut geometry = BufferGeometry::new(positions).indices(indices);
        if let Some(normals) = normals {
            geometry = geometry.normals(normals);
        }
        if !uvs.is_empty() {
            geometry = geometry.uvs(uvs);
        }
        if !colors.is_empty() {
            geometry = geometry.colors(colors);
        }
        if let Some((joints, weights)) = influences {
            geometry = geometry.influences(joints, weights);
        }
        let geometry = geometry.build().map_err(|source| GltfError::Geometry {
            mesh: mesh.name().unwrap_or_default().to_owned(),
            source,
        })?;
        Ok(Some(geometry))
    }

    /// Colours of vertices, which are linear in glTF too.
    fn colors(
        &mut self,
        accessor: &gltf::Accessor<'_>,
        primitive: &gltf::Primitive<'_>,
    ) -> Result<Vec<Color>, GltfError> {
        if accessor.dimensions().multiplicity() == 3 {
            let colors = self.vectors::<3>(accessor)?;
            return Ok(colors.into_iter().map(|[r, g, b]| Color::linear(r, g, b)).collect());
        }
        let colors = self.vectors::<4>(accessor)?;
        let solid = primitive.material().alpha_mode() == GltfAlphaMode::Opaque;
        if !solid && colors.iter().any(|[.., alpha]| *alpha < 1.0) {
            self.warn("the opacity of vertex colours is ignored");
        }
        Ok(colors.into_iter().map(|[r, g, b, _]| Color::linear(r, g, b)).collect())
    }

    fn material(
        &mut self,
        material: &gltf::Material<'_>,
    ) -> Result<(Material, Coordinates), GltfError> {
        if let Some(known) = self.materials.get(&material.index()) {
            return Ok(known.clone());
        }
        let pbr = material.pbr_metallic_roughness();
        let mut used: Vec<Coordinates> = Vec::new();
        let mut map = |info: Option<gltf::texture::Info<'_>>| {
            info.map(|info| {
                let transform = info.extension_value(TRANSFORM);
                used.push(Coordinates::new(info.tex_coord(), transform));
                self.texture(&info.texture())
            })
            .transpose()
        };
        let color_map = map(pbr.base_color_texture())?;
        let metallic_roughness_map = map(pbr.metallic_roughness_texture())?;
        let emissive_map = map(material.emissive_texture())?;
        let normal = material.normal_texture();
        let normal_scale = normal.as_ref().map_or(1.0, |n| n.scale());
        let normal_map = normal.map(|n| {
            used.push(Coordinates::new(n.tex_coord(), n.extension_value(TRANSFORM)));
            self.texture(&n.texture())
        });
        let normal_map = normal_map.transpose()?;
        let occlusion = material.occlusion_texture();
        let occlusion_strength = occlusion.as_ref().map_or(1.0, |o| o.strength());
        let occlusion_map = occlusion.map(|o| {
            used.push(Coordinates::new(o.tex_coord(), o.extension_value(TRANSFORM)));
            self.texture(&o.texture())
        });
        let occlusion_map = occlusion_map.transpose()?;
        if occlusion_strength != 1.0 {
            self.warn("the strength of occlusion textures is ignored");
        }
        if used.iter().any(|other| *other != used[0]) {
            self.warn("textures of one material that are placed differently are placed alike");
        }

        let [r, g, b, opacity] = pbr.base_color_factor();
        let color = Color::linear(r, g, b);
        let alpha_mode = match material.alpha_mode() {
            GltfAlphaMode::Opaque => AlphaMode::Opaque,
            GltfAlphaMode::Mask => AlphaMode::Cutoff(material.alpha_cutoff().unwrap_or(0.5)),
            GltfAlphaMode::Blend => AlphaMode::Blend,
        };
        let double_sided = material.double_sided();
        let result: Material = if material.unlit() {
            BasicMaterial {
                color_map,
                ..BasicMaterial::new()
                    .color(color)
                    .opacity(opacity)
                    .alpha_mode(alpha_mode)
                    .double_sided(double_sided)
            }
            .into()
        } else {
            let strength = material.emissive_strength().unwrap_or(1.0);
            let [r, g, b] = material.emissive_factor().map(|c| c * strength);
            StandardMaterial {
                color_map,
                metallic_roughness_map,
                normal_map,
                occlusion_map,
                emissive_map,
                ..StandardMaterial::new()
                    .color(color)
                    .roughness(pbr.roughness_factor())
                    .metalness(pbr.metallic_factor())
                    .normal_scale(normal_scale)
                    .emissive(Color::linear(r, g, b))
                    .opacity(opacity)
                    .alpha_mode(alpha_mode)
                    .double_sided(double_sided)
            }
            .into()
        };
        let result = (result, used.first().copied().unwrap_or_default());
        self.materials.insert(material.index(), result.clone());
        Ok(result)
    }

    fn texture(&mut self, texture: &gltf::Texture<'_>) -> Result<Texture, GltfError> {
        let image = texture.source();
        let pixels = match self.textures.get(&image.index()) {
            Some(known) => known.clone(),
            None => {
                let decoded = match image.source() {
                    ImageSource::View { view, .. } => Image::decode(self.view(&view)?),
                    ImageSource::Uri { uri, .. } => Image::decode(&resolve(uri, &mut self.read)?),
                };
                let decoded =
                    decoded.map_err(|source| GltfError::Image { image: image.index(), source })?;
                let texture = Texture::from(decoded);
                self.textures.insert(image.index(), texture.clone());
                texture
            }
        };
        let sampler = texture.sampler();
        let mut pixels = pixels.filter(match sampler.mag_filter() {
            Some(MagFilter::Nearest) => Filter::Nearest,
            _ => Filter::Linear,
        });
        pixels.wrap = [sampler.wrap_s(), sampler.wrap_t()].map(|mode| match mode {
            WrappingMode::ClampToEdge => Wrap::Clamp,
            WrappingMode::MirroredRepeat => Wrap::Mirror,
            WrappingMode::Repeat => Wrap::Repeat,
        });
        Ok(pixels)
    }

    /// Ties meshes to their skeletons, which exist only after all nodes do.
    fn skins(&mut self, document: &gltf::Document) -> Result<(), GltfError> {
        let mut skins: Vec<Option<Vec<Joint>>> = Vec::new();
        for skin in document.skins() {
            let count = skin.joints().len();
            let matrices = match skin.inverse_bind_matrices() {
                Some(accessor) => self.vectors::<16>(&accessor)?,
                None => vec![Mat4::IDENTITY.to_cols_array(); count],
            };
            if matrices.len() < count {
                return damaged(format!("skin {} has too few matrices", skin.index()));
            }
            let joints = skin.joints().zip(matrices).map(|(node, matrix)| {
                let object = *self.nodes.get(&node.index())?;
                Some(Joint { object, joint_from_mesh: Mat4::from_cols_array(&matrix) })
            });
            skins.push(joints.collect());
        }
        for (id, skin) in std::mem::take(&mut self.skinned) {
            let Some(joints) = skins[skin].clone() else {
                self.warn("a skeleton is not part of the scene, so its mesh does not move");
                continue;
            };
            let mesh = self.scene[id].mesh_mut().expect("only meshes were listed");
            if mesh.geometry.joint_count() > joints.len() {
                return damaged(format!("a mesh refers to joints that skin {skin} does not have"));
            }
            mesh.joints = joints;
        }
        Ok(())
    }

    fn animations(&mut self, document: &gltf::Document) -> Result<(), GltfError> {
        // Those of the same objects would mix, so only the first of them plays.
        let mut moved = HashSet::new();
        for source in document.animations() {
            let mut animation = Animation::new(source.name().unwrap_or_default());
            for channel in source.channels() {
                let target = channel.target();
                // Nodes outside the scene do not matter.
                let Some(&object) = self.nodes.get(&target.node().index()) else { continue };
                let sampler = channel.sampler();
                let channel = match target.property() {
                    Property::Translation => {
                        Channel::Position(self.curve(&sampler, |[x, y, z]| Vec3::new(x, y, z))?)
                    }
                    Property::Scale => {
                        Channel::Scale(self.curve(&sampler, |[x, y, z]| Vec3::new(x, y, z))?)
                    }
                    Property::Rotation => Channel::Rotation(self.curve(&sampler, |v| {
                        Quat::from_vec4(Vec4::from(v).try_normalize().unwrap_or(Vec4::W))
                    })?),
                    Property::MorphTargetWeights => {
                        self.warn("morph targets are not applied");
                        continue;
                    }
                };
                animation = animation.with(object, channel);
            }
            let objects: HashSet<_> = animation.tracks.iter().map(|track| track.object).collect();
            if !objects.is_empty() {
                animation.weight = if moved.is_disjoint(&objects) { 1.0 } else { 0.0 };
                moved.extend(objects);
                self.scene.animations.push(animation);
            }
        }
        Ok(())
    }

    fn curve<const N: usize, T: CurveValue>(
        &self,
        sampler: &gltf::animation::Sampler<'_>,
        value: impl Fn([f32; N]) -> T,
    ) -> Result<Curve<T>, GltfError> {
        let times = self.vectors::<1>(&sampler.input())?.into_iter().map(|[time]| time);
        let values = self.vectors::<N>(&sampler.output())?;
        // Splines have a rate of change on either side of each value.
        let cubic = sampler.interpolation() == Interpolation::CubicSpline;
        if times.len().checked_mul(if cubic { 3 } else { 1 }) != Some(values.len()) {
            return damaged("an animation has more or fewer values than times");
        }
        let rate =
            |v: [f32; N]| Vec4::from_array(std::array::from_fn(|i| *v.get(i).unwrap_or(&0.0)));
        let curve = match sampler.interpolation() {
            Interpolation::Linear => Curve::linear(times.zip(values.into_iter().map(value))),
            Interpolation::Step => Curve::step(times.zip(values.into_iter().map(value))),
            Interpolation::CubicSpline => {
                let keys = times.zip(values.as_chunks::<3>().0);
                Curve::cubic(keys.map(|(time, v)| (time, rate(v[0]), value(v[1]), rate(v[2]))))
            }
        };
        curve.or_else(|error: CurveError| damaged(format!("an animation is unusable: {error}")))
    }

    /// The bytes of a buffer view.
    fn view(&self, view: &gltf::buffer::View<'_>) -> Result<&[u8], GltfError> {
        let end = view.offset().checked_add(view.length());
        end.and_then(|end| self.buffers[view.buffer().index()].get(view.offset()..end))
            .map_or_else(|| damaged(format!("buffer view {} is too long", view.index())), Ok)
    }

    /// `count` pieces of `size` bytes from a buffer view.
    fn pieces(
        &self,
        view: gltf::buffer::View<'_>,
        offset: usize,
        count: usize,
        size: usize,
    ) -> Result<impl Iterator<Item = &[u8]>, GltfError> {
        let data = self.view(&view)?;
        let stride = view.stride().unwrap_or(size).max(1);
        let end = count
            .checked_sub(1)
            .map_or(Some(0), |last| last.checked_mul(stride)?.checked_add(size))
            .and_then(|length| length.checked_add(offset));
        if end.is_none_or(|end| end > data.len()) {
            return damaged(format!("an accessor reads past the end of view {}", view.index()));
        }
        Ok((0..count).map(move |i| &data[offset + i * stride..][..size]))
    }

    /// Every value of an accessor, whatever way it is stored.
    fn values<T: Clone>(
        &self,
        accessor: &gltf::Accessor<'_>,
        zero: T,
        parse: impl Fn(&[u8]) -> T,
    ) -> Result<Vec<T>, GltfError> {
        let (count, size) = (accessor.count(), accessor.size());
        let mut values = match accessor.view() {
            Some(view) => self.pieces(view, accessor.offset(), count, size)?.map(&parse).collect(),
            None if count > MAX_ZEROS => return damaged("an accessor is too long"),
            None => vec![zero; count],
        };
        if let Some(sparse) = accessor.sparse() {
            let (indices, replacements) = (sparse.indices(), sparse.values());
            let index_size = indices.index_type().size();
            let count = sparse.count();
            let at = self.pieces(indices.view(), indices.offset(), count, index_size)?;
            let new = self.pieces(replacements.view(), replacements.offset(), count, size)?;
            for (at, new) in at.map(unsigned).zip(new) {
                match values.get_mut(at as usize) {
                    Some(value) => *value = parse(new),
                    None => return damaged("a sparse accessor changes values it does not have"),
                }
            }
        }
        Ok(values)
    }

    fn indices(&self, accessor: &gltf::Accessor<'_>) -> Result<Vec<u32>, GltfError> {
        let integer = matches!(accessor.data_type(), DataType::U8 | DataType::U16 | DataType::U32);
        if !integer || accessor.dimensions().multiplicity() != 1 {
            return damaged("indices are not whole numbers");
        }
        self.values(accessor, 0, unsigned)
    }

    fn vectors<const N: usize>(
        &self,
        accessor: &gltf::Accessor<'_>,
    ) -> Result<Vec<[f32; N]>, GltfError> {
        if accessor.dimensions().multiplicity() != N {
            return damaged(format!("accessor {} has the wrong shape", accessor.index()));
        }
        let (kind, normalized) = (accessor.data_type(), accessor.normalized());
        self.values(accessor, [0.0; N], |bytes| {
            std::array::from_fn(|i| number(&bytes[i * kind.size()..], kind, normalized))
        })
    }
}

/// A little-endian whole number of 1, 2 or 4 bytes.
fn unsigned(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |value, &byte| value << 8 | u32::from(byte))
}

/// The number that `bytes` start with. Normalized ones stand for fractions.
fn number(bytes: &[u8], kind: DataType, normalized: bool) -> f32 {
    let (value, max) = match kind {
        DataType::I8 => (f32::from(bytes[0] as i8), 127.0),
        DataType::U8 => (f32::from(bytes[0]), 255.0),
        DataType::I16 => (f32::from(i16::from_le_bytes([bytes[0], bytes[1]])), 32767.0),
        DataType::U16 => (f32::from(u16::from_le_bytes([bytes[0], bytes[1]])), 65535.0),
        DataType::U32 => (unsigned(&bytes[..4]) as f32, u32::MAX as f32),
        DataType::F32 => return f32::from_bits(unsigned(&bytes[..4])),
    };
    if normalized { (value / max).max(-1.0) } else { value }
}
