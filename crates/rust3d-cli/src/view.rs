//! `rust3d view`: a window that shows a scene file and follows its changes.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use clap::Args;
use rust3d::{
    core::{
        Camera, OrbitControls, Scene,
        scene_file::{CameraSpec, SceneFile},
    },
    window::{self, Frame},
};
use serde_json::{Value, json};

/// Seconds between looks at the file.
const INTERVAL: f32 = 0.1;

#[derive(Args)]
pub struct View {
    /// Scene file; the window follows its changes
    scene: PathBuf,
    /// Close after this many frames, to test that windows work
    #[arg(long)]
    frames: Option<u32>,
}

pub fn run(args: &View) -> Result<(bool, Value), Box<dyn Error>> {
    let (mut viewer, (scene, camera)) = Viewer::open(&args.scene)?;
    let title = format!("{} - rust3d", args.scene.display());
    let mut frames = 0;
    window::run(&title, scene, camera, |scene, camera, frame| {
        viewer.update(scene, camera, frame);
        frames += 1;
        if args.frames.is_some_and(|limit| frames >= limit) {
            frame.exit();
        }
    })?;
    Ok((true, json!({ "frames": frames })))
}

/// A scene and the camera to view it with.
type Shown = (Scene, Box<dyn Camera>);

/// Identifies a version of a file without reading it.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

struct Viewer {
    path: PathBuf,
    controls: OrbitControls,
    /// The viewpoint in the file, as opposed to where the user has gone.
    viewpoint: CameraSpec,
    /// The version on display, or the last one that could not be shown.
    loaded: Stamp,
    /// The version seen at the previous look.
    seen: Stamp,
    next_look: f32,
}

impl Viewer {
    fn open(path: &Path) -> Result<(Self, Shown), Box<dyn Error>> {
        let loaded = stamp(path);
        let file = SceneFile::parse(&crate::read(path)?)?;
        let (scene, camera) = file.build()?;
        let viewer = Self {
            path: path.to_owned(),
            controls: OrbitControls::new(file.camera.look_at()),
            viewpoint: file.camera,
            loaded,
            seen: loaded,
            next_look: INTERVAL,
        };
        Ok((viewer, (scene, camera)))
    }

    fn update(&mut self, scene: &mut Scene, camera: &mut Box<dyn Camera>, frame: &Frame) {
        if frame.time >= self.next_look {
            self.next_look = frame.time + INTERVAL;
            match self.look(scene, camera) {
                Ok(false) => {}
                Ok(true) => eprintln!("reloaded {}", self.path.display()),
                // Keep showing the last good version while the file is edited.
                Err(error) => eprintln!("error: {error}"),
            }
        }
        frame.input.orbit(&mut self.controls, camera);
    }

    /// Shows the file if it has changed, and returns whether it did.
    fn look(
        &mut self,
        scene: &mut Scene,
        camera: &mut Box<dyn Camera>,
    ) -> Result<bool, Box<dyn Error>> {
        let now = stamp(&self.path);
        // A file that is still being written changes again before the next look.
        // One that is missing is probably being replaced.
        let settled = now == self.seen;
        self.seen = now;
        if now.is_none() || now == self.loaded || !settled {
            return Ok(false);
        }
        self.loaded = now;
        let file = SceneFile::parse(&crate::read(&self.path)?)?;
        let (new_scene, new_camera) = file.build()?;
        *scene = new_scene;
        // Stay where the user went, unless the file's viewpoint was edited.
        if file.camera != self.viewpoint {
            *camera = new_camera;
            self.controls = OrbitControls::new(file.camera.look_at());
            self.viewpoint = file.camera;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust3d::core::{Color, math::Vec3};

    fn text(background: &str, camera_x: f32) -> String {
        format!(
            r##"{{"version": 1, "background": "{background}",
                 "camera": {{"type": "perspective", "position": [{camera_x}, 0, 5]}}}}"##
        )
    }

    #[test]
    fn follows_the_file_and_survives_mistakes() {
        let path = std::env::temp_dir().join(format!("rust3d-view-{}.json", std::process::id()));
        fs::write(&path, text("#ff0000", 0.0)).unwrap();
        let (mut viewer, (mut scene, mut camera)) = Viewer::open(&path).unwrap();
        let red = Color::hex(0xff0000);
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());

        // The user looks from elsewhere. Lengths differ below, because clocks
        // of file systems are coarse.
        viewer.controls.rotate(&mut camera, 0.25, 0.0);
        let moved = camera.transform().position;

        fs::write(&path, "{ oops").unwrap();
        assert!(!viewer.look(&mut scene, &mut camera).unwrap(), "must wait until it settles");
        assert!(viewer.look(&mut scene, &mut camera).is_err());
        assert!(!viewer.look(&mut scene, &mut camera).unwrap(), "must complain only once");
        assert_eq!(scene.background, red);

        fs::write(&path, text("#0f0", 0.0)).unwrap();
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
        assert!(viewer.look(&mut scene, &mut camera).unwrap());
        assert_eq!(scene.background, Color::hex(0x00ff00));
        assert_eq!(camera.transform().position, moved);

        fs::write(&path, text("#0f0", 12.5)).unwrap();
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
        assert!(viewer.look(&mut scene, &mut camera).unwrap());
        assert_eq!(camera.transform().position, Vec3::new(12.5, 0.0, 5.0));

        fs::remove_file(&path).unwrap();
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
    }
}
