//! Draws a game's screen over a scene, and a menu without one:
//!
//!     cargo run -p rust3d-examples --example overlay -- FONT.ttf
//!
//! Writes out/overlay-game.png, out/overlay-menu.png and out/overlay-text.png.

use rust3d::{
    overlay::{Align, Font, Overlay, Picture, Rect, Shadow, Shape, Text},
    prelude::*,
};

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 720.0;

/// A white star with smooth edges, to give any colour.
fn star(side: u32) -> Texture {
    let pixel = |i: u32| {
        let at = |i: u32| (i as f32 + 0.5) / side as f32 * 2.0 - 1.0;
        let (x, y) = (at(i % side), at(i / side));
        let fifth = std::f32::consts::TAU / 5.0;
        let angle = (x.atan2(-y).rem_euclid(fifth) - fifth / 2.0).abs() / (fifth / 2.0);
        let edge = 0.42 + 0.5 * angle.powf(1.4);
        let alpha = ((edge - x.hypot(y)) * side as f32 / 2.0 + 0.5).clamp(0.0, 1.0);
        [255, 255, 255, (alpha * 255.0) as u8]
    };
    Texture::new(side, side, (0..side * side).map(pixel).collect()).expect("the size matches")
}

fn button(overlay: &mut Overlay, font: &Font, rect: Rect, label: &str, color: u32) {
    let shadow = Shadow::new((0x000000, 0.5), 16.0).offset(0.0, 6.0);
    let shape = Shape::new(color).radius(18.0).border(3.0, (0xffffff, 0.6)).shadow(shadow);
    overlay.shape(rect, shape);
    let text = Text::new(font, 30.0, label).wrap(rect.width - 32.0).max_lines(1);
    let text = text.align(Align::Center).layout();
    overlay.text(&text, rect.x + 16.0, rect.center().1 - text.height() / 2.0, 0xffffff);
}

fn game(font: &Font, star: &Texture) -> Overlay {
    let mut overlay = Overlay::new();
    let panel = Shape::new((0x10202c, 0.7)).radius(20.0).border(2.0, (0xffffff, 0.25));
    overlay.shape(Rect::new(24.0, 24.0, 320.0, 72.0), panel.clone());
    for i in 0..5 {
        let place = Rect::new(40.0 + i as f32 * 36.0, 44.0, 32.0, 32.0);
        let color = if i < 3 { 0xffcc33 } else { 0x55606a };
        overlay.picture(place, Picture::new(star.clone()).tint(color));
    }
    let score = Text::new(font, 34.0, "1,250").layout();
    overlay.text(&score, 324.0 - score.width(), 60.0 - score.height() / 2.0, 0xffffff);

    let hint = Text::new(font, 22.0, "The mill needs flour. Take the path past the well.");
    let hint = hint.wrap(300.0).layout();
    let place = Rect::new(WIDTH - 364.0, 24.0, 340.0, hint.height() + 32.0);
    overlay.shape(place, panel);
    overlay.text(&hint, place.x + 20.0, place.y + 16.0, 0xe8f0f4);
    button(
        &mut overlay,
        font,
        Rect::new(WIDTH - 224.0, HEIGHT - 104.0, 200.0, 72.0),
        "Talk",
        0x2f7d4f,
    );
    overlay
}

fn menu(font: &Font, star: &Texture) -> Overlay {
    let mut overlay = Overlay::new();
    let title = Text::new(font, 110.0, "AVAILABLE Toys").layout();
    overlay.text(&title, (WIDTH - title.width()) / 2.0, 20.0, 0x2b1d12);
    // A list that is partly scrolled out of sight.
    let list = Rect::new(80.0, 180.0, 520.0, 460.0);
    let shadow = Shadow::new((0x2b1d12, 0.45), 40.0).offset(0.0, 12.0);
    overlay.shape(list, Shape::new(0xfffaf0).radius(28.0).shadow(shadow));
    overlay.push_clip(list.grown(-12.0));
    for i in 0..9 {
        let row = Rect::new(list.x + 20.0, list.y - 22.0 + i as f32 * 76.0, 480.0, 64.0);
        let color = if i == 3 { 0xf2b84b } else { 0xf1e3c8 };
        overlay.shape(row, Shape::new(color).radius(14.0));
        overlay.picture(
            Rect::new(row.x + 12.0, row.y + 10.0, 44.0, 44.0),
            Picture::new(star.clone()).tint(Color::srgb(i as f32 / 9.0, 0.35, 0.5)),
        );
        let name = format!("Wooden toy number {} with a name that is far too long", i + 1);
        let name = Text::new(font, 24.0, name).wrap(380.0).max_lines(1).layout();
        overlay.text(&name, row.x + 72.0, row.center().1 - name.height() / 2.0, 0x2b1d12);
    }
    overlay.pop_clip();
    for (i, (label, color)) in
        [("Continue", 0x2f7d4f), ("Settings", 0x35618e), ("Leave the village", 0xa23b3b)]
            .into_iter()
            .enumerate()
    {
        let rect = Rect::new(700.0, 200.0 + i as f32 * 110.0, 420.0, 80.0);
        overlay.push_opacity(if i == 1 { 0.4 } else { 1.0 });
        button(&mut overlay, font, rect, label, color);
        overlay.pop_opacity();
    }
    for i in 0..4 {
        let shape = Shape::new(0xffffff).border(i as f32 * 4.0, 0x35618e);
        overlay.circle(740.0 + i as f32 * 110.0, 590.0, 40.0, shape);
    }
    overlay
}

/// The same text at many sizes, dark on light and light on dark.
fn sizes(font: &Font) -> Overlay {
    let mut overlay = Overlay::new();
    overlay.shape(Rect::new(WIDTH / 2.0, 0.0, WIDTH / 2.0, HEIGHT), Shape::new(0x101820));
    for (left, color) in [(24.0, 0x101820), (WIDTH / 2.0 + 24.0, 0xffffff)] {
        let mut y = 12.0;
        for size in [12.0, 14.0, 16.0, 20.0, 26.0, 36.0, 54.0, 90.0, 200.0] {
            let text = Text::new(font, size, format!("{size} Hamburgefonstiv AV To"));
            let text = text.wrap(WIDTH / 2.0 - 48.0).max_lines(1).layout();
            overlay.text(&text, left, y, color);
            y += text.height() + 6.0;
        }
    }
    overlay
}

fn main() -> rust3d::Result<()> {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: overlay FONT.ttf");
        std::process::exit(2);
    };
    let font = Font::new(std::fs::read(path).map_err(rust3d::assets::ImageError::Io)?)?;
    let star = star(256);
    std::fs::create_dir_all("out").map_err(rust3d::assets::ImageError::Io)?;

    let mut scene = Scene::new();
    scene.background = Color::hex(0x8fc4e8);
    scene.add(
        Mesh::new(PlaneGeometry::new(40.0, 40.0), StandardMaterial::new().color(0x6da35a))
            .rotated(-90.0, 0.0, 0.0),
    );
    for (x, z, color) in [(-2.5, 0.0, 0xd9b38c), (0.5, -2.0, 0xc97b63), (3.0, 0.5, 0xe6d9b8)] {
        let wall = Mesh::new(BoxGeometry::new(1.8, 1.4, 1.8), StandardMaterial::new().color(color));
        scene.add(wall.at(x, 0.7, z));
        let roof = Mesh::new(ConeGeometry::new(1.5, 1.0), StandardMaterial::new().color(0x8c3b2e));
        scene.add(roof.at(x, 1.9, z));
    }
    scene.add(AmbientLight::new(0xffffff, 1.0));
    let sun = DirectionalLight::new(0xfff0d8, 2.5).cast_shadow(true);
    scene.add(sun.at(4.0, 8.0, 5.0).looking_at(0.0, 0.0, 0.0));
    let camera = PerspectiveCamera::new(45.0, WIDTH / HEIGHT, 0.1, 100.0)
        .at(0.0, 4.0, 9.0)
        .looking_at(0.0, 0.8, 0.0);

    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    renderer.render_with_overlay(&scene, &camera, &game(&font, &star))?;
    renderer.read_image()?.save_png("out/overlay-game.png")?;
    renderer.render_overlay(0xe9d3a8, &menu(&font, &star))?;
    renderer.read_image()?.save_png("out/overlay-menu.png")?;
    renderer.render_overlay(0xffffff, &sizes(&font))?;
    renderer.read_image()?.save_png("out/overlay-text.png")?;
    println!("Wrote out/overlay-game.png, out/overlay-menu.png and out/overlay-text.png");
    Ok(())
}
