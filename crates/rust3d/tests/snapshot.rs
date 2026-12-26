//! Checks a scene made by a program the way an agent would.
#![cfg(feature = "json")]
#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::{fs, path::Path};

use rust3d::prelude::*;

#[test]
fn a_snapshot_is_a_picture_and_a_matching_description() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("snapshot");
    let _ = fs::remove_dir_all(&root);
    let mut scene = Scene::new();
    let square = Mesh::new(PlaneGeometry::new(1.0, 1.0), BasicMaterial::new().color(0xff0000));
    scene.add(square.clone().named("seen").at(-0.5, 0.5, 0.0));
    scene.add(square.named("lost").at(50.0, 0.0, 0.0));
    // Shows 2 by 2 metres, so the first square is exactly the top left quarter.
    let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
    let mut renderer = Renderer::new(64, 64).unwrap();

    // The dot is part of the name, not an extension.
    let path = root.join("new/v1.5");
    let report = rust3d::snapshot(&mut renderer, &scene, &camera, &path).unwrap();

    let picture = Image::load(root.join("new/v1.5.png")).unwrap();
    let red = |x, y| picture.pixel(x, y) == Some([255, 0, 0, 255]);
    assert!(red(1, 1) && red(30, 30) && !red(33, 30) && !red(30, 33));
    let screen = report.objects[0].mesh.as_ref().unwrap().screen.unwrap();
    for (edge, expected) in
        [(screen.left, 0.0), (screen.top, 0.0), (screen.right, 0.5), (screen.bottom, 0.5)]
    {
        assert!((edge - expected).abs() < 1e-5, "{screen:?}");
    }
    let warnings: Vec<_> = report.warnings.iter().map(|w| (w.code, w.object.as_deref())).collect();
    assert_eq!(warnings, [("out-of-view", Some("lost"))]);
    let written = fs::read_to_string(root.join("new/v1.5.json")).unwrap();
    let written: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(written, serde_json::to_value(&report).unwrap());

    // A file where a directory should be.
    let blocked = root.join("new/v1.5.json/more");
    let error = rust3d::snapshot(&mut renderer, &scene, &camera, blocked).unwrap_err();
    assert!(error.to_string().contains("v1.5.json"), "{error}");
}
