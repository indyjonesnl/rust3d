use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use rust3d_core::{Camera, Scene, report::SceneReport};
use rust3d_render::Renderer;

use crate::Result;

/// A snapshot's files could not be written.
#[derive(Debug, thiserror::Error)]
#[error("cannot write {}: {source}", path.display())]
pub struct SnapshotError {
    /// The file or directory.
    pub path: PathBuf,
    /// Why.
    pub source: io::Error,
}

/// Writes what a camera sees as a picture, `PATH.png`, and as a description,
/// `PATH.json`, and returns the latter. Creates directories as needed.
///
/// The description is what `rust3d inspect` prints for scene files: where every
/// object is, in the world and on screen, and likely mistakes. Together they let a
/// person, a test or an AI agent check a scene that is made by a program.
///
/// ```no_run
/// use rust3d::prelude::*;
///
/// # fn main() -> rust3d::Result<()> {
/// # let scene = Scene::new();
/// let mut renderer = Renderer::new(1280, 720)?;
/// let camera = PerspectiveCamera::new(50.0, 1280.0 / 720.0, 0.1, 100.0).at(0.0, 1.0, 5.0);
/// let report = rust3d::snapshot(&mut renderer, &scene, &camera, "out/front")?;
/// for warning in &report.warnings {
///     eprintln!("{}: {}", warning.code, warning.message);
/// }
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Fails if the scene cannot be drawn or the files cannot be written.
pub fn snapshot(
    renderer: &mut Renderer,
    scene: &Scene,
    camera: &dyn Camera,
    path: impl AsRef<Path>,
) -> Result<SceneReport> {
    let path = path.as_ref();
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)
            .map_err(|source| SnapshotError { path: directory.to_owned(), source })?;
    }
    renderer.render_image(scene, camera)?.save_png(with_suffix(path, ".png"))?;

    let report = SceneReport::new(scene, camera);
    let path = with_suffix(path, ".json");
    let json = serde_json::to_string_pretty(&report).map_err(io::Error::from);
    json.and_then(|json| fs::write(&path, json + "\n"))
        .map_err(|source| SnapshotError { path, source })?;
    Ok(report)
}

/// Unlike `Path::with_extension`, keeps the end of names such as `v1.5`.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(OsStr::new(suffix));
    name.into()
}
