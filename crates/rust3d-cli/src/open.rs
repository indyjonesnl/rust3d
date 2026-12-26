//! Opens what the commands work on: scene files, and models shown by themselves.

use std::{
    error::Error,
    path::{Path, PathBuf},
};

use rust3d::{
    assets::{FileLoader, Gltf},
    core::{
        Aabb, Animation, Camera, Color, DirectionalLight, Environment, IntoObject, ObjectKind,
        PerspectiveCamera, Scene, ToneMapping,
        math::Vec3,
        report::Warning,
        scene_file::{CameraSpec, SceneFile},
    },
};

/// A scene that is ready to be shown.
pub struct Opened {
    pub scene: Scene,
    /// Its aspect ratio still has to be set.
    pub camera: Box<dyn Camera>,
    /// The point in the centre of the view.
    pub target: Vec3,
    /// The viewpoint that a scene file asks for; `None` for a model.
    pub viewpoint: Option<CameraSpec>,
    /// What models contain that is not shown as intended.
    pub warnings: Vec<Warning>,
}

/// Whether a file is a model rather than a scene.
pub fn is_model(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default();
    ["glb", "gltf"].iter().any(|e| extension.eq_ignore_ascii_case(e))
}

/// Opens a file. Sets `files` to it and the files it mentions as soon as those are
/// known, even if one of them turns out to be unusable.
pub fn open(path: &Path, files: &mut Vec<PathBuf>) -> Result<Opened, Box<dyn Error>> {
    *files = vec![path.to_owned()];
    if is_model(path) {
        return Ok(preview(Gltf::load(path)?));
    }
    let file = SceneFile::parse(&crate::read(path)?)?;
    let mut loader = FileLoader::beside(path);
    files.extend(file.files().into_iter().map(|name| loader.resolve(name)));
    let (scene, camera) = file.build_with(&mut loader)?;
    Ok(Opened {
        scene,
        camera,
        target: file.camera.look_at(),
        viewpoint: Some(file.camera),
        warnings: loader.warnings,
    })
}

/// Puts a model in front of a camera, and under lights if it has none.
fn preview(model: Gltf) -> Opened {
    let mut scene = model.scene;
    let unit = Aabb { min: Vec3::splat(-1.0), max: Vec3::ONE };
    let bounds = bounds_in_motion(&mut scene).unwrap_or(unit);
    let target = (bounds.min + bounds.max) * 0.5;
    let radius = ((bounds.max - bounds.min).length() * 0.5).max(1e-4);

    let fov: f32 = 35.0;
    let distance = radius / (fov.to_radians() * 0.5).sin();
    let position = target + Vec3::new(0.55, 0.35, 1.0).normalize() * distance;
    let camera = PerspectiveCamera::new(fov, 1.0, distance * 0.01, distance * 20.0)
        .at(position.x, position.y, position.z)
        .looking_at(target.x, target.y, target.z);

    let has_light = scene.traverse().any(|v| matches!(v.object.kind, ObjectKind::Light(_)));
    if !has_light {
        // A lamp from the front left for shadows, in a studio for everything else.
        let lamp = DirectionalLight::new(Color::WHITE, 2.0).cast_shadow(true);
        let lamp = lamp.at(-1.0, 2.0, 2.0).looking_at(0.0, 0.0, 0.0).named("preview light");
        scene.add(lamp);
        scene.environment = Some(Environment::studio());
        scene.tone_mapping = ToneMapping::Neutral;
    }
    scene.background = Color::hex(0x2b3038);
    let warnings = model.warnings.into_iter();
    let warnings = warnings.map(|message| Warning { code: "model", object: None, message });
    Opened {
        scene,
        camera: Box::new(camera),
        target,
        viewpoint: None,
        warnings: warnings.collect(),
    }
}

/// The box around everything a scene shows while it moves.
fn bounds_in_motion(scene: &mut Scene) -> Option<Aabb> {
    const LOOKS: usize = 32;

    let playing = scene.animations.iter().filter(|animation| animation.weight > 0.0);
    let duration = playing.map(Animation::duration).fold(0.0, f32::max);
    let looks = if duration > 0.0 { LOOKS } else { 1 };
    let bounds = (0..looks).filter_map(|i| {
        scene.animate(duration * i as f32 / looks as f32);
        scene.bounds()
    });
    let bounds = bounds.reduce(|a, b| a.union(&b));
    scene.animate(0.0);
    bounds
}
