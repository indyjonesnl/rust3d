//! `rust3d`: work with scene files from the command line.
//!
//! Results are printed to stdout as JSON and errors to stderr as text. The exit
//! status is 0 on success, 1 if the answer is "no" or something failed, and 2 if
//! the arguments make no sense.

mod gallery;
mod open;
mod view;

use std::{
    error::Error,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand};
use rust3d::{
    core::{
        Camera, Scene,
        report::{SceneReport, Warning},
        scene_file::SceneFileError,
    },
    render::{AdapterPreference, Image, Quality, Renderer, list_adapters},
};
use serde_json::{Value, json};

use crate::open::{Opened, is_model, open};

/// Render, inspect, validate and compare 3D scenes. No window or GPU needed.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a scene file or glTF model to a PNG
    Render {
        /// Scene file (- for stdin), or glTF model
        scene: PathBuf,
        /// PNG to write
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        shot: Shot,
        /// How good it looks and how long that takes: fast, standard or high
        #[arg(long, default_value = "standard")]
        quality: Quality,
        /// Samples per pixel, instead of those of the quality: 1 or 4
        #[arg(long)]
        samples: Option<u32>,
        /// Take a photo: the average of this many pictures, such as 200. Slow, but blurs what the
        /// scene's lens has out of focus as in reality, and smooths edges and soft shadows
        #[arg(long, value_name = "PICTURES", value_parser = clap::value_parser!(u32).range(1..))]
        photo: Option<u32>,
        /// Graphics driver: auto, software, or part of an adapter's name
        #[arg(long, default_value = "auto")]
        adapter: AdapterPreference,
    },
    /// Show a scene file or glTF model in a window and follow its changes. Drag with the left
    /// button to turn, with the right one to move; use the wheel to zoom.
    /// Click an object to print its name
    View(view::View),
    /// Describe a scene: transforms, bounds, position on screen, likely mistakes
    Inspect {
        /// Scene file (- for stdin), or glTF model
        scene: PathBuf,
        #[command(flatten)]
        shot: Shot,
    },
    /// Tell which meshes are at a pixel of the picture, nearest first
    Pick {
        /// Scene file (- for stdin), or glTF model
        scene: PathBuf,
        /// Pixels from the left
        x: u32,
        /// Pixels from the top
        y: u32,
        #[command(flatten)]
        shot: Shot,
    },
    /// Check a scene file and list every problem
    Validate {
        /// Scene file (- for stdin), or glTF model
        scene: PathBuf,
    },
    /// Compare two PNGs; exits with 1 if they differ too much
    Diff {
        /// First image
        a: PathBuf,
        /// Second image
        b: PathBuf,
        /// Ignore channel differences up to this
        #[arg(long, default_value_t = 0)]
        threshold: u8,
        /// Fraction of pixels allowed to differ
        #[arg(long, default_value_t = 0.0)]
        max_fraction: f64,
    },
    /// Render every scene in a directory, compare with approved pictures, and
    /// write a page showing them; exits with 1 if any is not as expected
    Gallery(gallery::Gallery),
    /// List graphics drivers
    Adapters,
}

#[derive(Args)]
struct Shot {
    /// Image width in pixels
    #[arg(long, default_value_t = 1280)]
    width: u32,
    /// Image height in pixels
    #[arg(long, default_value_t = 720)]
    height: u32,
    /// Seconds from the start, for scenes that move
    #[arg(long, default_value_t = 0.0)]
    time: f32,
}

fn main() -> ExitCode {
    let result = run(Cli::parse().command).and_then(|(ok, value)| {
        writeln!(io::stdout(), "{value:#}")?;
        Ok(ok)
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs a command, returning whether the answer is good and what to print.
fn run(command: Command) -> Result<(bool, Value), Box<dyn Error>> {
    Ok(match command {
        Command::Render { scene, output, shot, quality, samples, photo, adapter } => {
            let quality = Quality { samples: samples.unwrap_or(quality.samples), ..quality };
            let Opened { scene, camera, warnings, .. } = load(&scene, &shot)?;
            let mut renderer = Renderer::builder(shot.width, shot.height)
                .quality(quality)
                .adapter(adapter)
                .build()?;
            match photo {
                Some(pictures) => renderer.render_photo(&scene, camera.as_ref(), pictures)?,
                None => renderer.render(&scene, camera.as_ref())?,
            }
            renderer.read_image()?.save_png(&output)?;
            let mut warnings = report(&scene, camera.as_ref(), warnings).warnings;
            let used = renderer.quality();
            if used != quality {
                let message =
                    format!("the driver cannot do all of {quality:?}, so it did {used:?}");
                warnings.push(Warning { code: "quality", object: None, message });
            }
            let adapter = renderer.adapter();
            (
                true,
                json!({
                    "output": output,
                    "width": shot.width,
                    "height": shot.height,
                    "adapter": adapter.name,
                    "software": adapter.software,
                    "conformant": adapter.conformant,
                    "quality": {
                        "samples": used.samples,
                        "anisotropy": used.anisotropy,
                        "shadow_size": used.shadow_size,
                        "shadow_samples": used.shadow_samples,
                        "lamp_shadow_size": used.lamp_shadow_size,
                        "relief_samples": used.relief_samples,
                        "occlusion_samples": used.occlusion_samples,
                        "film": used.film,
                        "lens_samples": used.lens_samples,
                        "fog_samples": used.fog_samples,
                    },
                    "warnings": warnings,
                }),
            )
        }
        Command::View(args) => view::run(&args)?,
        Command::Inspect { scene, shot } => {
            let Opened { scene, camera, warnings, .. } = load(&scene, &shot)?;
            (true, serde_json::to_value(report(&scene, camera.as_ref(), warnings))?)
        }
        Command::Pick { scene, x, y, shot } => {
            if x >= shot.width || y >= shot.height {
                let Shot { width, height, .. } = shot;
                return Err(format!("({x}, {y}) is outside a picture of {width}x{height}").into());
            }
            let Opened { scene, camera, .. } = load(&scene, &shot)?;
            let centre = |pixel, size| (pixel as f32 + 0.5) / size as f32;
            let ray = camera.ray(centre(x, shot.width), centre(y, shot.height));
            let hits = scene.raycast(&ray);
            let hits = hits.iter().map(|hit| {
                json!({
                    "object": scene.path(hit.object),
                    "distance": hit.distance,
                    "point": hit.point.to_array(),
                    "normal": hit.normal.to_array(),
                    "uv": hit.uv.to_array(),
                })
            });
            (true, json!({ "hits": hits.collect::<Vec<_>>() }))
        }
        Command::Validate { scene } => {
            let problems = match open(&scene, &mut Vec::new()) {
                Ok(_) => json!([]),
                Err(error) => match error.downcast_ref::<SceneFileError>() {
                    Some(SceneFileError::Invalid(problems)) => serde_json::to_value(problems)?,
                    Some(SceneFileError::Parse(_)) => problem(&error),
                    _ if is_model(&scene) && scene.exists() => problem(&error),
                    _ => return Err(error),
                },
            };
            let valid = problems.as_array().is_some_and(Vec::is_empty);
            (valid, json!({ "valid": valid, "problems": problems }))
        }
        Command::Diff { a, b, threshold, max_fraction } => {
            let (a, b) = (Image::load(a)?, Image::load(b)?);
            let Some(diff) = a.diff(&b, threshold) else {
                return Err(format!(
                    "images differ in size: {}x{} and {}x{}",
                    a.width(),
                    a.height(),
                    b.width(),
                    b.height()
                )
                .into());
            };
            let same = diff.fraction() <= max_fraction;
            (
                same,
                json!({
                    "same": same,
                    "differing_pixels": diff.differing,
                    "total_pixels": diff.total,
                    "fraction": diff.fraction(),
                    "max_delta": diff.max_delta,
                }),
            )
        }
        Command::Gallery(args) => gallery::run(&args)?,
        Command::Adapters => {
            let adapters = list_adapters();
            let list: Vec<_> = adapters
                .iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "backend": a.backend,
                        "driver": a.driver,
                        "software": a.software,
                        "conformant": a.conformant,
                    })
                })
                .collect();
            (!list.is_empty(), Value::Array(list))
        }
    })
}

fn read(path: &Path) -> Result<String, Box<dyn Error>> {
    let mut text = String::new();
    if path == Path::new("-") {
        io::stdin().read_to_string(&mut text)?;
    } else {
        text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    }
    Ok(text)
}

/// Something wrong with a file as a whole.
fn problem(error: &dyn std::fmt::Display) -> Value {
    json!([{ "path": null, "message": error.to_string() }])
}

/// Describes a scene, with what was noticed while loading it.
fn report(scene: &Scene, camera: &dyn Camera, warnings: Vec<Warning>) -> SceneReport {
    let mut report = SceneReport::new(scene, camera);
    report.warnings.extend(warnings);
    report
}

fn load(path: &Path, shot: &Shot) -> Result<Opened, Box<dyn Error>> {
    if shot.width == 0 || shot.height == 0 {
        return Err("width and height must be at least 1".into());
    }
    let mut opened = open(path, &mut Vec::new())?;
    opened.camera.set_aspect(shot.width as f32 / shot.height as f32);
    opened.scene.animate(shot.time);
    Ok(opened)
}
