//! Runs the `rust3d` program the way an agent would.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use rust3d::render::Image;
use serde_json::Value;

const SCENE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/scenes/table.json");

fn rust3d(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rust3d")).args(args).output().unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&output.stderr)))
}

/// A path for a test's output; tests run in parallel, so each needs its own.
fn temporary(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Compares every example scene with its approved picture. After an intended
/// change, approve the new pictures as described in `docs/development`.
#[test]
fn the_example_scenes_look_as_they_should() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let (scenes, expected) = (root.join("scenes"), root.join("expected"));
    let output = temporary("gallery");
    // The pictures were drawn on the CPU. GPUs round differently, which shows along the many
    // edges of relief.
    let software = std::env::var("RUST3D_ADAPTER").is_ok_and(|adapter| adapter == "software");
    let result = rust3d(&[
        "gallery",
        scenes.to_str().unwrap(),
        "--expected",
        expected.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
        "--max-fraction",
        if software { "0.002" } else { "0.006" },
    ]);
    let summary = json(&result);
    assert!(result.status.success(), "{summary:#}\nsee {}", output.join("index.html").display());
    for scene in summary["scenes"].as_array().unwrap() {
        assert_eq!(scene["warnings"], serde_json::json!([]), "{}", scene["name"]);
    }
}

#[test]
fn gallery_reports_what_changed_and_carries_on_after_errors() {
    let root = temporary("changing");
    let (scenes, expected, output) = (root.join("scenes"), root.join("expected"), root.join("out"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&scenes).unwrap();
    let scene = |background: &str| {
        format!(
            r##"{{"version": 1, "background": "{background}",
                 "camera": {{"type": "perspective", "position": [0, 0, 1]}}}}"##
        )
    };
    let run = |extra: &[&str]| {
        let paths = [&scenes, &expected, &output].map(|p| p.to_str().unwrap());
        let size = ["--width", "8", "--height", "8"];
        let args = ["gallery", paths[0], "--expected", paths[1], "--output", paths[2]];
        let result = rust3d(&[&args[..], &size, extra].concat());
        let summary = json(&result);
        let scenes = summary["scenes"].as_array().unwrap().iter();
        let statuses: Vec<_> = scenes.map(|s| s["status"].as_str().unwrap().to_owned()).collect();
        (result.status.success(), statuses.join(" "))
    };

    fs::write(scenes.join("a.json"), scene("#336699")).unwrap();
    assert_eq!(run(&[]), (false, "new".to_owned()));
    assert_eq!(run(&["--update"]), (true, "updated".to_owned()));
    assert_eq!(run(&[]), (true, "same".to_owned()));

    fs::write(scenes.join("a.json"), scene("#996633")).unwrap();
    fs::write(scenes.join("b.json"), "{").unwrap();
    assert_eq!(run(&[]), (false, "different failed".to_owned()));
    // Every pixel changed, so all are marked.
    let marked = Image::load(output.join("a.diff.png")).unwrap();
    assert!(marked.pixels().iter().all(|p| *p == [255, 0, 0, 255]));
    let page = fs::read_to_string(output.join("index.html")).unwrap();
    assert!(page.contains("2 need attention") && page.contains("a.expected.png"));
}

/// The report and the renderer project vertices independently, so this would
/// catch a mistake in either.
#[test]
fn inspect_agrees_with_the_picture() {
    let scene = temporary("box.json");
    fs::write(
        &scene,
        r#"{
            "version": 1,
            "camera": {"type": "perspective", "position": [1, 2, 6], "look_at": [0.5, 0, 0]},
            "objects": [{"position": [1, 0, 0], "children": [{
                "name": "box", "position": [0, 0.5, 0], "rotation": [20, 30, 40], "scale": [1, 2, 1],
                "mesh": {"geometry": {"type": "box", "size": [1, 1, 1]}, "material": {"type": "basic"}}
            }]}]
        }"#,
    )
    .unwrap();
    let picture = temporary("box.png");
    let (scene, picture) = (scene.to_str().unwrap(), picture.to_str().unwrap());
    assert!(rust3d(&["render", scene, "-o", picture]).status.success());
    let report = json(&rust3d(&["inspect", scene]));
    assert_eq!(report["objects"][1]["path"], "#0/box");

    let image = Image::load(picture).unwrap();
    let (width, height) = (image.width(), image.height());
    let drawn: Vec<(u32, u32)> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| image.pixel(x, y).unwrap()[0] > 0)
        .collect();
    let (xs, ys) = (drawn.iter().map(|p| p.0), drawn.iter().map(|p| p.1));
    let extents = [
        ("left", xs.clone().min().unwrap(), width),
        ("right", xs.max().unwrap() + 1, width),
        ("top", ys.clone().min().unwrap(), height),
        ("bottom", ys.max().unwrap() + 1, height),
    ];
    for (side, actual, size) in extents {
        let reported =
            report["objects"][1]["mesh"]["screen"][side].as_f64().unwrap() * f64::from(size);
        assert!(
            (reported - f64::from(actual)).abs() < 2.0,
            "{side}: {reported} but drawn at {actual}"
        );
    }
}

#[test]
fn validate_accepts_the_example() {
    let output = rust3d(&["validate", SCENE]);
    assert!(output.status.success());
    assert_eq!(json(&output)["valid"], true);
}

#[test]
fn validate_lists_problems_and_fails() {
    let path = temporary("broken.json");
    let broken =
        fs::read_to_string(SCENE).unwrap().replace("\"radius\": 0.3 }", "\"radius\": -1 }");
    fs::write(&path, broken).unwrap();
    let output = rust3d(&["validate", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(json(&output)["problems"][0]["path"], "objects[1].children[2].mesh.geometry.radius");

    fs::write(&path, "{").unwrap();
    let output = rust3d(&["validate", path.to_str().unwrap()]);
    assert_eq!(
        (output.status.code(), json(&output)["valid"].clone()),
        (Some(1), Value::Bool(false))
    );
}

#[test]
fn images_are_found_beside_the_scene() {
    let scene = temporary("poster.json");
    let text = r#"{"version": 1, "camera": {"type": "orthographic", "height": 1, "position": [0, 0, 5]},
        "objects": [{"mesh": {"geometry": {"type": "plane", "size": [9, 9]},
        "material": {"type": "basic", "color_map": {"image": "poster.png"}}}}]}"#;
    fs::write(&scene, text).unwrap();
    let _ = fs::remove_file(temporary("poster.png"));
    let scene = scene.to_str().unwrap();
    let output = rust3d(&["validate", scene]);
    assert_eq!(output.status.code(), Some(1));
    let problem = &json(&output)["problems"][0];
    assert_eq!(problem["path"], "objects[0].mesh.material.color_map.image");
    assert!(problem["message"].as_str().unwrap().contains("poster.png"), "{problem}");

    let blue = [0x33, 0x66, 0x99, 255];
    let image = Image::from_pixels(1, 1, vec![blue]).unwrap();
    image.save_png(temporary("poster.png")).unwrap();
    assert!(rust3d(&["validate", scene]).status.success());
    let picture = temporary("poster-drawn.png");
    assert!(rust3d(&["render", scene, "-o", picture.to_str().unwrap()]).status.success());
    assert_eq!(Image::load(picture).unwrap().pixel(600, 300), Some(blue));
    let report = json(&rust3d(&["inspect", scene]));
    assert_eq!(report["objects"][0]["mesh"]["maps"][0]["width"], 1);
}

/// One triangle that is 200 units wide, to see that the camera adapts.
const TRIANGLE: &str = r#"{"asset": {"version": "2.0"}, "scenes": [{"nodes": [0]}],
    "nodes": [{"name": "triangle", "mesh": 0}], "materials": [{"extensions": {"KHR_materials_unlit": {}},
        "pbrMetallicRoughness": {"baseColorFactor": [1, 0, 0, 1]}}],
    "extensionsUsed": ["KHR_materials_unlit"],
    "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
    "buffers": [{"byteLength": 36, "uri": "triangle.bin"}], "bufferViews": [{"buffer": 0, "byteLength": 36}],
    "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
        "min": [-100, -100, 0], "max": [100, 100, 0]}]}"#;

#[test]
fn models_can_be_shown_alone_and_in_scenes() {
    let directory = temporary("models");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let path = |name: &str| directory.join(name).to_str().unwrap().to_owned();
    let (model, scene, picture) = (path("triangle.gltf"), path("scene.json"), path("out.png"));
    fs::write(&model, TRIANGLE).unwrap();
    fs::write(
        &scene,
        r#"{"version": 1, "camera": {"type": "orthographic", "height": 1, "position": [0, 0, 5]},
        "objects": [{"name": "sign", "model": "triangle.gltf"}]}"#,
    )
    .unwrap();

    // Without its vertices, the model is of no use.
    for (file, place) in [(&model, Value::Null), (&scene, "objects[0].model".into())] {
        let output = rust3d(&["validate", file]);
        let problem = &json(&output)["problems"][0];
        assert_eq!((output.status.code(), &problem["path"]), (Some(1), &place));
        assert!(problem["message"].as_str().unwrap().contains("triangle.bin"), "{problem}");
    }

    let corners = [[-100.0f32, -100.0, 0.0], [100.0, -100.0, 0.0], [0.0, 100.0, 0.0]];
    let bytes: Vec<u8> = corners.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    fs::write(path("triangle.bin"), bytes).unwrap();
    for (file, name) in [(&model, "triangle"), (&scene, "sign/triangle")] {
        assert!(rust3d(&["validate", file]).status.success());
        assert!(rust3d(&["render", file, "-o", &picture]).status.success());
        // The middle of the view is inside the triangle in both cases.
        assert_eq!(Image::load(&picture).unwrap().pixel(640, 360), Some([255, 0, 0, 255]));
        let report = json(&rust3d(&["inspect", file]));
        let objects = report["objects"].as_array().unwrap();
        assert!(objects.iter().any(|o| o["path"] == name), "{report:#}");
        assert_eq!(report["warnings"], serde_json::json!([]));
    }
}

#[test]
fn diff_notices_a_change() {
    let (a, b) = (temporary("a.png"), temporary("b.png"));
    Image::from_pixels(2, 1, vec![[0, 0, 0, 255]; 2]).unwrap().save_png(&a).unwrap();
    Image::from_pixels(2, 1, vec![[0, 0, 0, 255], [9, 0, 0, 255]]).unwrap().save_png(&b).unwrap();
    let diff = |extra: &[&str]| {
        rust3d(&[&["diff", a.to_str().unwrap(), b.to_str().unwrap()], extra].concat()).status.code()
    };
    assert_eq!(diff(&[]), Some(1));
    assert_eq!(diff(&["--threshold", "9"]), Some(0));
    assert_eq!(diff(&["--max-fraction", "0.5"]), Some(0));
}

#[test]
fn a_missing_file_is_a_readable_error() {
    let output = rust3d(&["render", "nowhere.json", "-o", "never.png"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read nowhere.json"));
}

#[test]
fn scenes_can_be_seen_at_any_time() {
    let fair = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/scenes/fair.json");
    let report = |time| json(&rust3d(&["inspect", fair, "--time", time]));
    let height = |report: &Value| {
        let objects = report["objects"].as_array().unwrap();
        let gondola = objects.iter().find(|o| o["path"] == "ferris wheel/wheel/gondola 1").unwrap();
        gondola["world_position"][1].as_f64().unwrap()
    };
    // The wheel has a radius of 2.3 around a height of 3.15 and turns once in 24 seconds.
    let start = report("0");
    assert!((height(&start) - 3.15).abs() < 1e-3);
    assert!((height(&report("6")) - 5.45).abs() < 1e-3);
    assert!((height(&report("42")) - 0.85).abs() < 1e-3);
    let wheel = start["animations"].as_array().unwrap().iter().find(|a| a["name"] == "wheel");
    let wheel = wheel.unwrap();
    assert_eq!((wheel["duration"].as_f64(), &wheel["playing"]), (Some(24.0), &Value::Bool(true)));
    assert_eq!(wheel["objects"], serde_json::json!(["ferris wheel/wheel"]));
}

#[test]
fn pick_names_what_is_at_a_pixel() {
    let report = json(&rust3d(&["inspect", SCENE]));
    let hits = |x: u32, y: u32| {
        let output = rust3d(&["pick", SCENE, &x.to_string(), &y.to_string()]);
        assert!(output.status.success());
        json(&output)["hits"].as_array().unwrap().clone()
    };
    // The middle of a ball is in the middle of its rectangle on screen.
    let objects = report["objects"].as_array().unwrap();
    let ball = objects.iter().find(|o| o["path"].as_str().unwrap().contains("ball")).unwrap();
    let screen = |side: &str| ball["mesh"]["screen"][side].as_f64().unwrap();
    let x = (screen("left") + screen("right")) / 2.0 * 1280.0;
    let y = (screen("top") + screen("bottom")) / 2.0 * 720.0;
    assert_eq!(hits(x as u32, y as u32)[0]["object"], ball["path"]);
    assert_eq!(hits(0, 0), [] as [Value; 0]);
    assert!(!rust3d(&["pick", SCENE, "1280", "0"]).status.success());
}
