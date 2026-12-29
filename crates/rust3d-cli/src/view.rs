//! `rust3d view`: a window that shows a scene file and follows its changes.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use clap::Args;
use rust3d::{
    core::{Camera, OrbitControls, Scene, report::Warning, scene_file::CameraSpec},
    render::Quality,
    window::{self, Frame},
};
use serde_json::{Value, json};

use crate::open::{Opened, open};

/// Seconds between looks at the file.
const INTERVAL: f32 = 0.1;

#[derive(Args)]
pub struct View {
    /// Scene file or glTF model; the window follows changes to it and the files
    /// it mentions
    scene: PathBuf,
    /// Close after this many frames, to test that windows work
    #[arg(long)]
    frames: Option<u32>,
    /// How good it looks and how long that takes: fast, standard or high
    #[arg(long, default_value = "standard")]
    quality: Quality,
}

pub fn run(args: &View) -> Result<(bool, Value), Box<dyn Error>> {
    let (mut viewer, (scene, camera)) = Viewer::open(&args.scene)?;
    let title = format!("{} - rust3d", args.scene.display());
    let mut frames = 0;
    window::run_with_quality(&title, args.quality, scene, camera, |scene, camera, frame| {
        viewer.update(scene, camera, frame);
        frames += 1;
        if args.frames.is_some_and(|limit| frames >= limit) {
            frame.exit();
        }
    })?;
    Ok((true, json!({ "frames": frames })))
}

/// Identifies a version of each file without reading it; `None` if missing.
type Stamp = Vec<Option<(SystemTime, u64)>>;

fn stamp(files: &[PathBuf]) -> Stamp {
    let stamp = |path| {
        let metadata = fs::metadata(path).ok()?;
        Some((metadata.modified().ok()?, metadata.len()))
    };
    files.iter().map(stamp).collect()
}

fn warn(warnings: &[Warning]) {
    for warning in warnings {
        eprintln!("warning: {}", warning.message);
    }
}

/// A scene and the camera to view it with.
type Shown = (Scene, Box<dyn Camera>);

struct Viewer {
    /// The file to show, followed by those it mentions.
    files: Vec<PathBuf>,
    controls: OrbitControls,
    /// The viewpoint in the file, as opposed to where the user has gone.
    viewpoint: Option<CameraSpec>,
    /// The version on display, or the last one that could not be shown.
    loaded: Stamp,
    /// The version seen at the previous look.
    seen: Stamp,
    next_look: f32,
}

impl Viewer {
    fn open(path: &Path) -> Result<(Self, Shown), Box<dyn Error>> {
        let mut files = Vec::new();
        let Opened { scene, camera, target, viewpoint, warnings } = open(path, &mut files)?;
        warn(&warnings);
        let loaded = stamp(&files);
        let viewer = Self {
            files,
            controls: OrbitControls::new(target),
            viewpoint,
            seen: loaded.clone(),
            loaded,
            next_look: INTERVAL,
        };
        Ok((viewer, (scene, camera)))
    }

    fn update(&mut self, scene: &mut Scene, camera: &mut Box<dyn Camera>, frame: &Frame) {
        if frame.time >= self.next_look {
            self.next_look = frame.time + INTERVAL;
            match self.look(scene, camera) {
                Ok(false) => {}
                Ok(true) => eprintln!("reloaded {}", self.files[0].display()),
                // Keep showing the last good version while the file is edited.
                Err(error) => eprintln!("error: {error}"),
            }
        }
        scene.animate(frame.time);
        frame.input.orbit(&mut self.controls, camera);
        if let Some(at) = frame.input.click {
            let hits = scene.raycast(&camera.ray(at.x, at.y));
            let path = hits.first().and_then(|hit| scene.path(hit.object));
            eprintln!("clicked {}", path.as_deref().unwrap_or("nothing"));
        }
    }

    /// Shows the file if it or one it mentions has changed, and returns whether it did.
    fn look(
        &mut self,
        scene: &mut Scene,
        camera: &mut Box<dyn Camera>,
    ) -> Result<bool, Box<dyn Error>> {
        let now = stamp(&self.files);
        // A file that is still being written changes again before the next look.
        // One that is missing is probably being replaced.
        let settled = now == self.seen;
        self.seen = now.clone();
        if now[0].is_none() || now == self.loaded || !settled {
            return Ok(false);
        }
        self.loaded = now;
        let path = self.files[0].clone();
        let known = self.files.clone();
        let opened = open(&path, &mut self.files);
        // Follow new files even if one is unusable, to notice when it is not.
        if self.files != known {
            self.loaded = stamp(&self.files);
            self.seen = self.loaded.clone();
        }
        let Opened { scene: new_scene, camera: new_camera, target, viewpoint, warnings } = opened?;
        warn(&warnings);
        *scene = new_scene;
        // Stay where the user went, unless the file's viewpoint was edited.
        if viewpoint != self.viewpoint {
            *camera = new_camera;
            self.controls = OrbitControls::new(target);
            self.viewpoint = viewpoint;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust3d::{
        core::{Color, MapSlot, math::Vec3},
        render::Image,
    };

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

    #[test]
    fn follows_images() {
        let name = |extension| format!("rust3d-view-image-{}.{extension}", std::process::id());
        let (path, png) =
            (std::env::temp_dir().join(name("json")), std::env::temp_dir().join(name("png")));
        let save = |width: u32| {
            let pixels = vec![[1, 2, 3, 255]; width as usize];
            Image::from_pixels(width, 1, pixels).unwrap().save_png(&png).unwrap();
        };
        let scene = format!(
            r#"{{"version": 1, "camera": {{"type": "perspective", "position": [0, 0, 5]}},
                 "objects": [{{"mesh": {{"geometry": {{"type": "plane", "size": [1, 1]}},
                 "material": {{"type": "basic", "color_map": {{"image": "{}"}}}}}}}}]}}"#,
            name("png")
        );
        let width = |scene: &Scene| {
            let mesh = scene[scene.roots()[0]].mesh().unwrap();
            mesh.material.map(MapSlot::Color).unwrap().data().width()
        };
        fs::write(&path, scene).unwrap();
        save(1);
        let (mut viewer, (mut scene, mut camera)) = Viewer::open(&path).unwrap();
        assert_eq!(width(&scene), 1);

        fs::write(&png, "not a picture").unwrap();
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
        assert!(viewer.look(&mut scene, &mut camera).is_err());
        assert!(!viewer.look(&mut scene, &mut camera).unwrap(), "must complain only once");
        assert_eq!(width(&scene), 1);

        save(300);
        assert!(!viewer.look(&mut scene, &mut camera).unwrap());
        assert!(viewer.look(&mut scene, &mut camera).unwrap());
        assert_eq!(width(&scene), 300);
        fs::remove_file(&path).unwrap();
        fs::remove_file(&png).unwrap();
    }
}
