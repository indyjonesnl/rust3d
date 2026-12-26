use std::path::{Path, PathBuf};

use rust3d_core::{Scene, Texture, report::Warning, scene_file::Loader};

use crate::Image;

/// Loads what a scene file mentions from the directory that the file is in.
///
/// ```no_run
/// use rust3d_assets::FileLoader;
/// use rust3d_core::scene_file::SceneFile;
///
/// let path = "scenes/castle.json";
/// let file = SceneFile::parse(&std::fs::read_to_string(path)?)?;
/// let (scene, camera) = file.build_with(&mut FileLoader::beside(path))?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct FileLoader {
    directory: PathBuf,
    /// What loaded models contain that is not shown as intended.
    pub warnings: Vec<Warning>,
}

impl FileLoader {
    /// Resolves paths relative to a scene file.
    pub fn beside(scene_file: impl AsRef<Path>) -> Self {
        let directory = scene_file.as_ref().parent().unwrap_or(Path::new("")).to_owned();
        Self { directory, warnings: Vec::new() }
    }

    /// Where a file is that the scene file mentions.
    pub fn resolve(&self, path: &str) -> PathBuf {
        self.directory.join(path)
    }
}

impl Loader for FileLoader {
    fn image(&mut self, path: &str) -> Result<Texture, String> {
        Image::load(self.resolve(path)).map(Texture::from).map_err(|e| e.to_string())
    }

    #[cfg(feature = "gltf")]
    fn model(&mut self, path: &str) -> Result<Scene, String> {
        let model = crate::Gltf::load(self.resolve(path)).map_err(|e| e.to_string())?;
        self.warnings.extend(model.warnings.into_iter().map(|warning| Warning {
            code: "model",
            object: None,
            message: format!("{path}: {warning}"),
        }));
        Ok(model.scene)
    }

    #[cfg(not(feature = "gltf"))]
    fn model(&mut self, _: &str) -> Result<Scene, String> {
        Err("this program was built without the `gltf` feature".to_owned())
    }
}
