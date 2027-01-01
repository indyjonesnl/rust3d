//! Builds small glTF files by hand and checks what becomes of them.
#![cfg(feature = "gltf")]
#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::{f32::consts::FRAC_PI_2, io};

use rust3d_assets::{Gltf, GltfError};
use rust3d_core::{math::Vec3, *};

/// Puts JSON and binary data into the `.glb` container.
fn glb(json: &str, binary: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut binary = binary.to_vec();
    binary.resize(binary.len().next_multiple_of(4), 0);
    let total = 12 + 8 + json.len() + 8 + binary.len();
    let word = |n: usize| (n as u32).to_le_bytes();
    let mut file = [&b"glTF"[..], &word(2), &word(total)].concat();
    file.extend([&word(json.len())[..], b"JSON", &json].concat());
    file.extend([&word(binary.len())[..], b"BIN\0", &binary].concat());
    file
}

fn parse(file: &[u8]) -> Result<Gltf, GltfError> {
    Gltf::parse(file, |name| Err(io::Error::other(format!("asked for {name}"))))
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A square of two triangles from (0, 0) to (1, 1), with everything in one buffer:
/// positions at byte 0, texture coordinates at 48, indices at 80. `fields` are
/// added to the primitive, and `rest` to the file.
fn square(fields: &str, rest: &str) -> Vec<u8> {
    let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0];
    // glTF starts at the top left.
    let uvs = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let mut binary = [floats(&positions), floats(&uvs)].concat();
    binary.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|i| i.to_le_bytes()));
    let json = format!(
        r#"{{"asset": {{"version": "2.0"}}, "scene": 0, "scenes": [{{"nodes": [0]}}],
        "nodes": [{{"name": "square", "mesh": 0}}],
        "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0, "TEXCOORD_0": 1}}, "indices": 2{fields}}}]}}],
        "buffers": [{{"byteLength": 92}}],
        "bufferViews": [{{"buffer": 0, "byteLength": 48}}, {{"buffer": 0, "byteOffset": 48, "byteLength": 32}},
                        {{"buffer": 0, "byteOffset": 80, "byteLength": 12}}],
        "accessors": [
            {{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]}},
            {{"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"}},
            {{"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"}}]{rest}}}"#
    );
    glb(&json, &binary)
}

fn first_mesh(gltf: &Gltf) -> &Mesh {
    gltf.scene.traverse().find_map(|v| v.object.mesh()).unwrap()
}

fn standard(gltf: &Gltf) -> &StandardMaterial {
    match &first_mesh(gltf).material {
        Material::Standard(m) => m,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_square_arrives_intact() {
    let model = parse(&square("", "")).unwrap();
    assert_eq!(model.warnings, [""; 0]);
    let mesh = first_mesh(&model);
    // Without normals, faces are flat and share no vertices.
    assert_eq!((mesh.geometry.positions().len(), mesh.geometry.triangle_count()), (6, 2));
    assert!(mesh.geometry.normals().iter().all(|n| *n == [0.0, 0.0, 1.0]));
    // Texture coordinates start at the bottom left here, so they equal the position.
    for (p, uv) in mesh.geometry.positions().iter().zip(mesh.geometry.uvs()) {
        assert_eq!([p[0], p[1]], *uv);
    }
    // The default material of the standard is metal.
    assert_eq!((standard(&model).metalness, standard(&model).roughness), (1.0, 1.0));
    assert_eq!(model.scene[model.scene.roots()[0]].name, "square");
}

#[test]
fn nodes_keep_their_hierarchy_and_transforms() {
    let json = r#"{"asset": {"version": "2.0"}, "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": {"KHR_lights_punctual": {"lights": [
            {"type": "point", "intensity": 7, "color": [1, 0.5, 0]}, {"type": "spot",
                "spot": {"innerConeAngle": 0.1, "outerConeAngle": 0.4}}]}},
        "scenes": [{"nodes": [2, 0]}], "nodes": [
        {"name": "arm", "translation": [1, 2, 3], "rotation": [0, 0, 0.70710678, 0.70710678], "children": [1]},
        {"name": "hand", "matrix": [2,0,0,0, 0,2,0,0, 0,0,2,0, 5,0,0,1]},
        {"name": "lamp", "extensions": {"KHR_lights_punctual": {"light": 0}}, "children": [3]},
        {"name": "spot", "extensions": {"KHR_lights_punctual": {"light": 1}}}]}"#;
    let model = parse(json.as_bytes()).unwrap();
    let scene = &model.scene;
    let names: Vec<_> = scene.traverse().map(|v| v.object.name.as_str()).collect();
    assert_eq!(names, ["lamp", "spot", "arm", "hand"]);
    let hand = scene.world_matrix(scene.find("hand").unwrap()).unwrap();
    // A quarter turn about Z takes +X to +Y.
    let expected = Vec3::new(1.0, 2.0 + 5.0 + 2.0, 3.0);
    assert!(hand.transform_point3(Vec3::X).abs_diff_eq(expected, 1e-5));
    let light = scene[scene.find("lamp").unwrap()].light().unwrap();
    assert_eq!(light.color_and_intensity(), (Color::linear(1.0, 0.5, 0.0), 7.0));
    let Some(Light::Spot(spot)) = scene[scene.find("spot").unwrap()].light() else {
        panic!("not a spotlight")
    };
    // 0.4 radians are 22.918 degrees.
    assert!((spot.angle - 22.918).abs() < 1e-3 && (spot.penumbra - 0.75).abs() < 1e-6);
    assert_eq!(model.warnings, [""; 0]);
}

#[test]
fn materials_and_textures_are_translated() {
    // A one-pixel PNG.
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let rest = format!(
        r#", "images": [{{"uri": "{png}"}}], "samplers": [{{"magFilter": 9728, "wrapS": 33071, "wrapT": 33648}}],
        "textures": [{{"source": 0, "sampler": 0}}, {{"source": 0}}],
        "materials": [{{"alphaMode": "MASK", "alphaCutoff": 0.25, "doubleSided": true,
            "emissiveFactor": [0.5, 0.25, 0], "extensions": {{"KHR_materials_emissive_strength": {{"emissiveStrength": 4}}}},
            "normalTexture": {{"index": 1, "scale": 0.5}}, "pbrMetallicRoughness": {{
                "baseColorFactor": [0.5, 0.25, 1, 0.75], "metallicFactor": 0.125, "roughnessFactor": 0.375,
                "baseColorTexture": {{"index": 0}}}}}}]"#
    );
    let model = parse(&square(r#", "material": 0"#, &rest)).unwrap();
    let m = standard(&model);
    assert_eq!((m.color, m.opacity), (Color::linear(0.5, 0.25, 1.0), 0.75));
    assert_eq!((m.metalness, m.roughness, m.normal_scale), (0.125, 0.375, 0.5));
    assert_eq!(m.emissive, Color::linear(2.0, 1.0, 0.0));
    assert_eq!((m.alpha_mode, m.double_sided), (AlphaMode::Cutoff(0.25), true));
    let (color, normal) = (m.color_map.as_ref().unwrap(), m.normal_map.as_ref().unwrap());
    assert_eq!((color.filter, color.wrap), (Filter::Nearest, [Wrap::Clamp, Wrap::Mirror]));
    assert_eq!((normal.filter, normal.wrap), (Filter::Linear, [Wrap::Repeat; 2]));
    assert!(std::sync::Arc::ptr_eq(color.data(), normal.data()), "one image, one copy");
}

#[test]
fn texture_transforms_are_applied_to_coordinates() {
    let transform = format!(
        r#"{{"KHR_texture_transform": {{"offset": [0.5, 0.25], "rotation": {FRAC_PI_2}, "scale": [2, 3]}}}}"#
    );
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let info = format!(r#"{{"index": 0, "extensions": {transform}}}"#);
    for material in [
        format!(r#"{{"occlusionTexture": {info}}}"#),
        format!(r#"{{"normalTexture": {info}}}"#),
        format!(r#"{{"emissiveTexture": {info}}}"#),
        format!(r#"{{"pbrMetallicRoughness": {{"baseColorTexture": {info}}}}}"#),
        format!(r#"{{"pbrMetallicRoughness": {{"metallicRoughnessTexture": {info}}}}}"#),
    ] {
        let rest = format!(
            r#", "images": [{{"uri": "{png}"}}], "textures": [{{"source": 0}}], "materials": [{material}]"#
        );
        let model = parse(&square(r#", "material": 0"#, &rest)).unwrap();
        let geometry = &first_mesh(&model).geometry;
        // The corner at (1, 1) has glTF coordinates (1, 0). Scaled: (2, 0). Turned a
        // quarter: (0, -2). Moved: (0.5, -1.75). From the bottom: (0.5, 2.75).
        let at = geometry.positions().iter().position(|p| *p == [1.0, 1.0, 0.0]).unwrap();
        let [u, v] = geometry.uvs()[at];
        assert!((u - 0.5).abs() < 1e-5 && (v - 2.75).abs() < 1e-5, "{material}: {u}, {v}");
    }
}

#[test]
fn strips_and_fans_become_triangles_that_face_the_same_way() {
    // The corners of the square in the order that each mode wants.
    for (mode, order) in [(5, [0u16, 1, 3, 2]), (6, [0, 1, 2, 3])] {
        let mut file = square(&format!(r#", "mode": {mode}"#), "");
        let json = String::from_utf8_lossy(&file[20..]).replace("\"count\": 6", "\"count\": 4");
        let end = json.find("BIN").unwrap() - 4;
        let start = file.len() - 92;
        let mut binary = file.split_off(start);
        binary[80..88].copy_from_slice(&order.map(u16::to_le_bytes).concat());
        let model = parse(&glb(json[..end].trim_end(), &binary)).unwrap();
        let geometry = &first_mesh(&model).geometry;
        assert_eq!(geometry.triangle_count(), 2, "mode {mode}");
        assert!(geometry.normals().iter().all(|n| *n == [0.0, 0.0, 1.0]), "mode {mode}");
    }
}

#[test]
fn small_integers_and_sparse_changes_are_understood() {
    // One triangle: positions as normalized bytes padded to 4, all zeros at first
    // apart from the sparse changes: vertex 1 is (127, 0, 0), vertex 2 is (0, -127, 0).
    let binary = [1u8, 2, 0, 0, 127, 0, 0, 0, 0, 129, 0, 0];
    let json = r#"{"asset": {"version": "2.0"}, "extensionsUsed": ["KHR_mesh_quantization"],
        "extensionsRequired": ["KHR_mesh_quantization"], "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}], "buffers": [{"byteLength": 12}],
        "bufferViews": [{"buffer": 0, "byteLength": 2}, {"buffer": 0, "byteOffset": 4, "byteLength": 8, "byteStride": 4}],
        "accessors": [{"componentType": 5120, "normalized": true, "count": 3, "type": "VEC3",
            "min": [0, -1, 0], "max": [1, 0, 0], "sparse": {"count": 2,
            "indices": {"bufferView": 0, "componentType": 5121}, "values": {"bufferView": 1}}}]}"#;
    let model = parse(&glb(json, &binary)).unwrap();
    let positions = first_mesh(&model).geometry.positions();
    assert_eq!(positions, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]]);
}

#[test]
fn other_files_are_asked_for_by_their_real_names() {
    let json = r#"{"asset": {"version": "2.0"}, "buffers": [{"uri": "my%20data%C3%A9.bin", "byteLength": 4}]}"#;
    let mut asked = Vec::new();
    let result = Gltf::parse(json.as_bytes(), |name| {
        asked.push(name.to_owned());
        Ok(vec![0; 4])
    });
    assert_eq!(result.unwrap().warnings, ["the file contains no scene"]);
    assert_eq!(asked, ["my dataé.bin"]);
    let error = parse(json.as_bytes()).unwrap_err();
    assert!(matches!(error, GltfError::Io { path, .. } if path == "my dataé.bin"));
}

#[test]
fn unusable_files_are_explained() {
    let message = |file: &[u8]| parse(file).unwrap_err().to_string();
    let draco = r#", "extensionsRequired": ["KHR_draco_mesh_compression"]"#;
    let error = message(&square("", draco));
    assert!(error.contains("KHR_draco") && error.contains("without compression"), "{error}");

    let whole = square("", "");
    let changed = |from: &str, to: &str| {
        assert_eq!(from.len(), to.len());
        let at = whole.windows(from.len()).position(|w| w == from.as_bytes()).unwrap();
        let mut file = whole.clone();
        file[at..at + to.len()].copy_from_slice(to.as_bytes());
        message(&file)
    };
    let error = changed(r#""byteLength": 92"#, r#""byteLength": 99"#);
    assert!(error.contains("buffer 0 has 92 of 99 bytes"), "{error}");
    let error = changed(r#""count": 6"#, r#""count": 9"#);
    assert!(error.contains("reads past the end"), "{error}");
    let error = changed(r#""POSITION": 0"#, r#""POSITION": 7"#);
    assert!(error.contains("no accessor 7"), "{error}");
    let image = square("", r#", "images": [{}]"#);
    assert!(message(&image).contains("image 0 has no data"));
    let mut short = whole.clone();
    short[8..12].copy_from_slice(&3u32.to_le_bytes());
    assert!(message(&short).contains("shorter than its header"));

    let cycle = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": [0]}],
        "nodes": [{"children": [1]}, {"children": [0]}]}"#;
    assert!(message(cycle.as_bytes()).contains("node 0 is in more than one place"));
    assert!(message(b"hello").contains("not a valid glTF file"));
}

/// The square, whose upper corners follow a joint. That one is half way up, and the
/// other at the origin. Influences are at byte 92, matrices from byte 172.
fn skinned(joints: &str) -> Vec<u8> {
    let mut extra: Vec<u8> = [[0u8; 4], [0; 4], [1, 0, 0, 0], [1, 0, 0, 0]].concat();
    extra.extend(floats(&[1.0, 0.0, 0.0, 0.0].repeat(4)));
    let matrix = |y| [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., y, 0., 1.];
    extra.extend(floats(&[matrix(0.0), matrix(-0.5)].concat()));
    let file =
        square("", &format!(r#", "skins": [{{"joints": {joints}, "inverseBindMatrices": 5}}]"#));
    let json_size = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let json = str::from_utf8(&file[20..20 + json_size]).unwrap().trim_end();
    let json = json
        .replace(r#"{"nodes": [0]}"#, r#"{"nodes": [0, 1]}"#)
        .replace(
            r#""mesh": 0}]"#,
            r#""mesh": 0, "skin": 0, "translation": [9, 9, 9]}, {"name": "root", "children": [2]},
            {"name": "top", "translation": [0, 0.5, 0]}, {"name": "lost"}]"#,
        )
        .replace(r#""TEXCOORD_0": 1"#, r#""TEXCOORD_0": 1, "JOINTS_0": 3, "WEIGHTS_0": 4"#)
        .replace(r#""byteLength": 92}"#, &format!(r#""byteLength": {}}}"#, 92 + extra.len()))
        .replace(
            r#""byteOffset": 80, "byteLength": 12}]"#,
            r#""byteOffset": 80, "byteLength": 12}, {"buffer": 0, "byteOffset": 92, "byteLength": 16},
            {"buffer": 0, "byteOffset": 108, "byteLength": 64}, {"buffer": 0, "byteOffset": 172, "byteLength": 128}]"#,
        )
        .replace(
            r#""count": 6, "type": "SCALAR"}]"#,
            r#""count": 6, "type": "SCALAR"},
            {"bufferView": 3, "componentType": 5121, "count": 4, "type": "VEC4"},
            {"bufferView": 4, "componentType": 5126, "count": 4, "type": "VEC4"},
            {"bufferView": 5, "componentType": 5126, "count": 2, "type": "MAT4"}]"#,
        );
    glb(&json, &[&file[20 + json_size + 8..], &extra].concat())
}

#[test]
fn skins_follow_their_skeletons() {
    let mut model = parse(&skinned("[1, 2]")).unwrap();
    assert_eq!(model.warnings, [""; 0]);
    let corners = |scene: &Scene| scene.bounds().map(|b| (b.min, b.max)).unwrap();
    // The translation of the mesh's own node must not matter.
    assert_eq!(corners(&model.scene), (Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0)));
    let top = model.scene.find("top").unwrap();
    model.scene[top].transform.position = Vec3::new(0.0, 2.5, 1.0);
    assert_eq!(corners(&model.scene), (Vec3::ZERO, Vec3::new(1.0, 3.0, 1.0)));

    let outside = parse(&skinned("[1, 3]")).unwrap();
    assert!(outside.warnings[0].contains("a skeleton is not part of the scene"));
    let error = parse(&skinned("[1]")).unwrap_err().to_string();
    assert!(error.contains("joints that skin 0 does not have"), "{error}");
}

/// Two animations of the square's node, and one of a node that is not in the scene.
/// Times 0, 1 and 2 are at byte 92, values from byte 104.
fn animated(interpolation: &str, path: &str, kind: &str, values: &[f32]) -> Vec<u8> {
    let extra = [floats(&[0.0, 1.0, 2.0]), floats(values)].concat();
    let components = if kind == "VEC4" { 4 } else { 3 };
    let animation = |name: &str, node: u32, input: u32| {
        format!(
            r#"{{"name": "{name}", "samplers": [{{"input": {input}, "output": 4, "interpolation": "{interpolation}"}}],
            "channels": [{{"sampler": 0, "target": {{"node": {node}, "path": "{path}"}}}}]}}"#
        )
    };
    let all = [animation("first", 0, 3), animation("second", 0, 3), animation("elsewhere", 1, 3)];
    let file = square("", &format!(r#", "animations": [{}]"#, all.join(", ")));
    let json_size = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let json = str::from_utf8(&file[20..20 + json_size]).unwrap().trim_end();
    let json = json
        .replace(r#""mesh": 0}]"#, r#""mesh": 0}, {}]"#)
        .replace(r#""byteLength": 92}"#, &format!(r#""byteLength": {}}}"#, 92 + extra.len()))
        .replace(
            r#""byteOffset": 80, "byteLength": 12}]"#,
            &format!(
                r#""byteOffset": 80, "byteLength": 12}}, {{"buffer": 0, "byteOffset": 92, "byteLength": 12}},
                {{"buffer": 0, "byteOffset": 104, "byteLength": {}}}]"#,
                extra.len() - 12
            ),
        )
        .replace(
            r#""count": 6, "type": "SCALAR"}]"#,
            &format!(
                r#""count": 6, "type": "SCALAR"}},
                {{"bufferView": 3, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0], "max": [2]}},
                {{"bufferView": 4, "componentType": 5126, "count": {}, "type": "{kind}"}}]"#,
                values.len() / components
            ),
        );
    let binary = &file[20 + json_size + 8..];
    glb(&json, &[binary, &extra].concat())
}

#[test]
fn animations_move_their_nodes() {
    let at = |file: &[u8], time| {
        let mut model = parse(file).unwrap();
        assert_eq!(model.warnings, [""; 0]);
        // Both move the same node, so one waits. The third moves nothing here.
        let playing: Vec<_> =
            model.scene.animations.iter().map(|a| (a.name.as_str(), a.weight)).collect();
        assert_eq!(playing, [("first", 1.0), ("second", 0.0)]);
        model.scene.animate(time);
        let square = model.scene.find("square").unwrap();
        model.scene[square].transform
    };
    let path = [0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 4.0, 2.0, 0.0];
    let linear = animated("LINEAR", "translation", "VEC3", &path);
    assert_eq!(at(&linear, 1.5).position, Vec3::new(4.0, 1.0, 0.0));
    let step = animated("STEP", "scale", "VEC3", &path);
    assert_eq!(at(&step, 1.5).scale, Vec3::new(4.0, 0.0, 0.0));

    // A quarter turn about Y each second.
    let half = (FRAC_PI_2 / 2.0).sin_cos();
    let turns = [0.0, 0.0, 0.0, 1.0, 0.0, half.0, 0.0, half.1, 0.0, 1.0, 0.0, 0.0];
    let turned = at(&animated("LINEAR", "rotation", "VEC4", &turns), 1.0).rotation * Vec3::X;
    assert!(turned.abs_diff_eq(Vec3::NEG_Z, 1e-5), "{turned}");

    // x = t³ has the rate 3t², on either side of each value.
    let cubic: Vec<f32> = [0.0f32, 1.0, 2.0]
        .iter()
        .flat_map(|t| [3.0 * t * t, 0.0, 0.0, t * t * t, 0.0, 0.0, 3.0 * t * t, 0.0, 0.0])
        .collect();
    let x = at(&animated("CUBICSPLINE", "translation", "VEC3", &cubic), 1.5).position.x;
    assert!((x - 3.375).abs() < 1e-5, "{x}");
}

#[test]
fn unusable_animations_are_explained() {
    let message = |file: &[u8]| parse(file).unwrap_err().to_string();
    let short = animated("LINEAR", "translation", "VEC3", &[0.0; 6]);
    assert!(message(&short).contains("more or fewer values than times"));
    let wrong = animated("LINEAR", "rotation", "VEC3", &[0.0; 9]);
    assert!(message(&wrong).contains("accessor 4 has the wrong shape"));
    let mut lost = animated("LINEAR", "translation", "VEC3", &[f32::NAN; 9]);
    assert!(message(&lost).contains("key 0 is not finite"));
    let at = lost.windows(9).position(|w| w == br#""node": 0"#).unwrap();
    lost[at + 8] = b'5';
    assert!(message(&lost).contains("animation 0 moves something that does not exist"));
    let unknown = animated("LINEAR", "colour", "VEC3", &[0.0; 9]);
    assert!(message(&unknown).contains("animation 0 moves something that does not exist"));
}

/// The square with a colour for each corner. `kind` is the number that glTF has for the
/// type of `bytes`.
fn colored(kind: u32, shape: &str, bytes: &[u8], fields: &str, rest: &str) -> Vec<u8> {
    let file = square(fields, rest);
    let json_size = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let json = str::from_utf8(&file[20..20 + json_size]).unwrap().trim_end();
    let (length, normalized) = (bytes.len(), kind != 5126);
    let json = json
        .replace(r#""TEXCOORD_0": 1"#, r#""TEXCOORD_0": 1, "COLOR_0": 3"#)
        .replace(r#""byteLength": 92}"#, &format!(r#""byteLength": {}}}"#, 92 + length))
        .replace(
            r#""byteOffset": 80, "byteLength": 12}]"#,
            &format!(
                r#""byteOffset": 80, "byteLength": 12}},
                {{"buffer": 0, "byteOffset": 92, "byteLength": {length}}}]"#
            ),
        )
        .replace(
            r#""count": 6, "type": "SCALAR"}]"#,
            &format!(
                r#""count": 6, "type": "SCALAR"}}, {{"bufferView": 3, "componentType": {kind},
                "normalized": {normalized}, "count": 4, "type": "{shape}"}}]"#
            ),
        );
    glb(&json, &[&file[20 + json_size + 8..], bytes].concat())
}

#[test]
fn vertex_colors_arrive_linear() {
    // 51 / 255 is 0.2 and 13107 / 65535 too.
    let corners = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.2, 0.2, 0.2]];
    let bytes: Vec<u8> =
        [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [51, 51, 51, 0]].concat();
    let words: Vec<u8> = [[65535u16, 0, 0, 0], [0, 65535, 0, 0], [0, 0, 65535, 0], [13107; 4]]
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    for (kind, shape, data) in [
        (5126, "VEC3", floats(corners.as_flattened())),
        (5121, "VEC4", bytes),
        (5123, "VEC4", words),
    ] {
        let model = parse(&colored(kind, shape, &data, "", "")).unwrap();
        // The default material is opaque, so opacity does not matter.
        assert_eq!(model.warnings, [""; 0]);
        // Without normals, both triangles have corners of their own.
        let expected = [0, 1, 2, 0, 2, 3].map(|i: usize| corners[i]);
        let colors = first_mesh(&model).geometry.colors();
        assert_eq!(colors.len(), 6);
        for (color, [r, g, b]) in colors.iter().zip(expected) {
            let off = (color.r - r).abs().max((color.g - g).abs()).max((color.b - b).abs());
            assert!(off < 1e-6, "{shape} {color:?}");
        }
    }
}

#[test]
fn opacity_of_vertex_colors_is_a_warning() {
    let blend = r#", "materials": [{"alphaMode": "BLEND"}]"#;
    let model = |alpha: u8| {
        let bytes = [[255, 255, 255, 255], [255, 255, 255, alpha]].concat().repeat(2);
        parse(&colored(5121, "VEC4", &bytes, r#", "material": 0"#, blend)).unwrap()
    };
    assert_eq!(model(128).warnings, ["the opacity of vertex colours is ignored"]);
    assert_eq!(model(255).warnings, [""; 0]);
}

#[test]
fn damage_never_causes_a_panic() {
    // Something of everything that is read.
    let rest = r#", "images": [{"bufferView": 0}, {"uri": "data:image/png;base64,iVBORw0KGgo="}],
        "samplers": [{"wrapS": 33071}], "textures": [{"source": 0, "sampler": 0}, {"source": 1}],
        "extensionsUsed": ["KHR_lights_punctual"], "extensions": {"KHR_lights_punctual": {"lights": [
            {"type": "spot", "spot": {}}, {"type": "point"}]}},
        "materials": [{"alphaMode": "MASK", "pbrMetallicRoughness": {"metallicFactor": 0.5}},
            {"normalTexture": {"index": 1}, "occlusionTexture": {"index": 0}}]"#;
    survives_damage(&square(r#", "material": 0"#, rest));
    let turns = [0.0, 0.0, 0.0, 1.0].repeat(9);
    survives_damage(&animated("CUBICSPLINE", "rotation", "VEC4", &turns));
    survives_damage(&skinned("[1, 2]"));
    survives_damage(&colored(5121, "VEC4", &[200; 16], "", ""));
}

fn survives_damage(whole: &[u8]) {
    for length in 0..whole.len() {
        let _ = parse(&whole[..length]);
    }
    // A simple generator, so that every run does the same.
    let mut state = 1u32;
    let mut random = |below: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as usize % below
    };
    let (mut good, mut bad) = (0, 0);
    for _ in 0..20_000 {
        let mut file = whole.to_vec();
        for _ in 0..=random(3) {
            let at = random(file.len());
            // Mostly digits, because those keep the JSON readable.
            file[at] = if random(4) == 0 { random(256) as u8 } else { b'0' + random(10) as u8 };
        }
        match parse(&file) {
            Ok(mut model) => {
                model.scene.animate(0.5);
                let _ = model.scene.bounds();
                good += 1;
            }
            Err(_) => bad += 1,
        }
    }
    assert!(good > 1000 && bad > 1000, "{good} good, {bad} bad: this tests little");
}
