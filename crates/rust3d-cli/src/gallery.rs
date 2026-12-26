//! `rust3d gallery`: render a directory of scenes, compare them with approved
//! pictures and write a page that shows the result.

use std::{
    error::Error,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use clap::Args;
use rust3d::{
    core::{report::SceneReport, scene_file::SceneFile},
    render::{AdapterPreference, Image, Renderer},
};
use serde_json::{Value, json};

use crate::Size;

#[derive(Args)]
pub struct Gallery {
    /// Directory with scene files (*.json)
    scenes: PathBuf,
    /// Directory for the pictures and index.html
    #[arg(short, long)]
    output: PathBuf,
    /// Directory with approved pictures to compare with
    #[arg(short, long)]
    expected: Option<PathBuf>,
    /// Approve the new pictures: copy them to the expected directory
    #[arg(long, requires = "expected")]
    update: bool,
    /// Ignore channel differences up to this
    #[arg(long, default_value_t = 8)]
    threshold: u8,
    /// Fraction of pixels allowed to differ
    #[arg(long, default_value_t = 0.002)]
    max_fraction: f64,
    #[command(flatten)]
    size: Size,
    /// Graphics driver: auto, software, or part of an adapter's name
    #[arg(long, default_value = "auto")]
    adapter: AdapterPreference,
}

/// What became of one scene.
struct Entry {
    name: String,
    /// `rendered`, `same`, `different`, `new`, `updated` or `failed`.
    status: &'static str,
    /// What there is to say about it, such as how much differs.
    detail: String,
    summary: Option<String>,
    warnings: Vec<String>,
}

impl Entry {
    fn ok(&self) -> bool {
        !matches!(self.status, "different" | "new" | "failed")
    }
}

/// Runs the command, returning whether everything is as expected.
pub fn run(args: &Gallery) -> Result<(bool, Value), Box<dyn Error>> {
    let mut scenes: Vec<PathBuf> = fs::read_dir(&args.scenes)
        .map_err(|e| format!("cannot read {}: {e}", args.scenes.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    scenes.retain(|path| path.extension().is_some_and(|e| e == "json"));
    scenes.sort();
    if scenes.is_empty() {
        return Err(format!("no *.json files in {}", args.scenes.display()).into());
    }
    fs::create_dir_all(&args.output)?;
    if let (true, Some(expected)) = (args.update, &args.expected) {
        fs::create_dir_all(expected)?;
    }

    let mut renderer = Renderer::builder(args.size.width, args.size.height)
        .adapter(args.adapter.clone())
        .build()?;
    let mut entries = Vec::new();
    for path in scenes {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // One broken scene should not hide the state of the others.
        entries.push(process(args, &mut renderer, &path, &name).unwrap_or_else(|error| Entry {
            name,
            status: "failed",
            detail: error.to_string(),
            summary: None,
            warnings: Vec::new(),
        }));
    }

    let ok = entries.iter().all(Entry::ok);
    let adapter = &renderer.adapter().name;
    let index = args.output.join("index.html");
    fs::write(&index, page(&entries, adapter))?;
    let scenes: Vec<Value> = entries
        .iter()
        .map(|e| {
            json!({
                "name": e.name,
                "status": e.status,
                "detail": e.detail,
                "warnings": e.warnings,
            })
        })
        .collect();
    Ok((ok, json!({ "ok": ok, "adapter": adapter, "page": index, "scenes": scenes })))
}

fn process(
    args: &Gallery,
    renderer: &mut Renderer,
    path: &Path,
    name: &str,
) -> Result<Entry, Box<dyn Error>> {
    let file = SceneFile::parse(&fs::read_to_string(path)?)?;
    let (scene, mut camera) = crate::build(path, &file)?;
    camera.set_aspect(args.size.width as f32 / args.size.height as f32);
    let image = renderer.render_image(&scene, camera.as_ref())?;
    let file = format!("{name}.png");
    image.save_png(args.output.join(&file))?;

    // Pictures left by an earlier run would be misleading.
    let (expected_copy, difference) = (
        args.output.join(format!("{name}.expected.png")),
        args.output.join(format!("{name}.diff.png")),
    );
    for old in [&expected_copy, &difference] {
        if old.exists() {
            fs::remove_file(old)?;
        }
    }

    let (status, detail) = match &args.expected {
        None => ("rendered", String::new()),
        Some(directory) => {
            let approved = directory.join(&file);
            if args.update {
                image.save_png(&approved)?;
                ("updated", String::new())
            } else if !approved.exists() {
                ("new", "there is no approved picture yet; approve with --update".to_owned())
            } else {
                let approved = Image::load_png(&approved)?;
                let diff = image.diff(&approved, args.threshold).ok_or_else(|| {
                    format!("the approved picture is {}x{}", approved.width(), approved.height())
                })?;
                let detail = format!("{} of {} pixels differ", diff.differing, diff.total);
                if diff.fraction() <= args.max_fraction {
                    ("same", detail)
                } else {
                    approved.save_png(expected_copy)?;
                    highlight(&image, &approved, args.threshold)?.save_png(difference)?;
                    ("different", detail)
                }
            }
        }
    };

    let report = SceneReport::new(&scene, camera.as_ref());
    Ok(Entry {
        name: name.to_owned(),
        status,
        detail,
        summary: Some(format!(
            "{} objects, {} triangles",
            report.totals.objects, report.totals.triangles
        )),
        warnings: report
            .warnings
            .into_iter()
            .map(|w| match w.object {
                Some(object) => format!("{object}: {}", w.message),
                None => w.message,
            })
            .collect(),
    })
}

/// The picture, faded, with every differing pixel in red.
fn highlight(image: &Image, expected: &Image, threshold: u8) -> Result<Image, Box<dyn Error>> {
    let pixels = image.pixels().iter().zip(expected.pixels()).map(|(a, b)| {
        if a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > threshold) {
            [255, 0, 0, 255]
        } else {
            let [r, g, b, _] = a.map(|c| 191 + c / 4);
            [r, g, b, 255]
        }
    });
    Image::from_pixels(image.width(), image.height(), pixels.collect())
        .ok_or_else(|| "the pictures differ in size".into())
}

const STYLE: &str = "\
:root { color-scheme: light dark; font: 16px/1.5 system-ui, sans-serif }
body { max-width: 1400px; margin: 2rem auto; padding: 0 1rem }
main { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 36rem), 1fr)); gap: 2rem }
figure { margin: 0 }
img { width: 100%; height: auto; border-radius: 8px; display: block }
h2 { margin: .5rem 0 0; font-size: 1.1rem }
p { margin: 0 }
.good { color: light-dark(#17692f, #6fd58b) }
.bad { color: light-dark(#b3261e, #ff8a80); font-weight: 600 }
.compare { display: grid; grid-template-columns: 1fr 1fr; gap: .5rem; margin-top: .5rem }";

fn page(entries: &[Entry], adapter: &str) -> String {
    let failures = entries.iter().filter(|e| !e.ok()).count();
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n<title>rust3d gallery</title>\n\
         <style>\n{STYLE}\n</style>\n<h1>rust3d gallery</h1>\n\
         <p>{} scenes, {failures} need attention. Drawn by {}.</p>\n<main>\n",
        entries.len(),
        escape(adapter)
    );
    for entry in entries {
        let name = escape(&entry.name);
        html += "<figure>\n";
        if entry.summary.is_some() {
            let _ = writeln!(
                html,
                "<a href=\"{name}.png\"><img src=\"{name}.png\" alt=\"{name}\"></a>"
            );
        }
        let class = if entry.ok() { "good" } else { "bad" };
        let _ = writeln!(html, "<figcaption><h2>{name}</h2>");
        let _ = writeln!(
            html,
            "<p class=\"{class}\">{}{}{}</p>",
            entry.status,
            if entry.detail.is_empty() { "" } else { ": " },
            escape(&entry.detail)
        );
        if let Some(summary) = &entry.summary {
            let _ = writeln!(html, "<p>{summary}</p>");
        }
        for warning in &entry.warnings {
            let _ = writeln!(html, "<p>Warning: {}</p>", escape(warning));
        }
        if entry.status == "different" {
            let _ = writeln!(
                html,
                "<div class=\"compare\"><div>Approved<img src=\"{name}.expected.png\" alt=\"\"></div>\
                 <div>Differences<img src=\"{name}.diff.png\" alt=\"\"></div></div>"
            );
        }
        html += "</figcaption>\n</figure>\n";
    }
    html + "</main>\n</html>\n"
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
