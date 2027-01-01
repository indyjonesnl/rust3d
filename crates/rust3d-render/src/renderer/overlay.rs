//! Overlays: over a scene, or alone.

use rust3d_core::{Camera, Color, Scene};
use rust3d_overlay::Overlay;

use super::Renderer;
use crate::{RenderError, View, overlay::Painter};

impl Renderer {
    /// Draws a frame as [`render`](Self::render) does, and an overlay over it.
    ///
    /// # Errors
    ///
    /// As [`render`](Self::render), or if the overlay has too large text or images, or too
    /// many different ones for the space there is.
    pub fn render_with_overlay(
        &mut self,
        scene: &Scene,
        camera: &dyn Camera,
        overlay: &Overlay,
    ) -> Result<(), RenderError> {
        self.render_views_with_overlay(scene, &[View::new(camera)], overlay)
    }

    /// As [`render_views`](Self::render_views), with an overlay in front of all of them.
    ///
    /// # Errors
    ///
    /// As `render_views` and [`render_overlay`](Self::render_overlay).
    pub fn render_views_with_overlay(
        &mut self,
        scene: &Scene,
        views: &[View<'_>],
        overlay: &Overlay,
    ) -> Result<(), RenderError> {
        self.prepare_overlay(overlay)?;
        self.render_layers(scene, views, |renderer, view| {
            renderer.draw_overlay(view, wgpu::LoadOp::Load);
        })
    }

    /// Draws a frame with only an overlay on a background, such as a menu. This costs
    /// nothing of what a scene does.
    ///
    /// # Errors
    ///
    /// Fails if the overlay has too large text or images, or too many different ones for the
    /// space there is, or if the driver reports an error.
    pub fn render_overlay(
        &mut self,
        background: impl Into<Color>,
        overlay: &Overlay,
    ) -> Result<(), RenderError> {
        let Color { r, g, b } = background.into();
        self.prepare_overlay(overlay)?;
        let Some((surface_texture, view)) = self.acquire()? else { return self.check() };
        let background = wgpu::Color { r: r.into(), g: g.into(), b: b.into(), a: 1.0 };
        self.draw_overlay(&view, wgpu::LoadOp::Clear(background));
        self.finish(surface_texture)
    }

    /// Makes sure that there is a painter.
    pub(super) fn start_painter(&mut self) {
        let format = self.output.view_format();
        self.painter.get_or_insert_with(|| Painter::new(&self.device, &self.queue, format));
    }

    pub(super) fn prepare_overlay(&mut self, overlay: &Overlay) -> Result<(), RenderError> {
        self.start_painter();
        let Some(painter) = &mut self.painter else { return Ok(()) };
        painter.prepare(&self.device, &self.queue, overlay, self.size, self.max_size)
    }

    /// Draws the overlay that was prepared.
    pub(super) fn draw_overlay(&self, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) {
        if let Some(painter) = &self.painter {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            painter.draw(&mut encoder, view, load);
            self.queue.submit([encoder.finish()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use rust3d_core::Texture;
    use rust3d_overlay::{Font, Rect, Shape, Text};

    use super::*;

    fn icon(side: u32, shade: u8) -> Texture {
        Texture::new(side, side, vec![[shade, 0, 0, 255]; (side * side) as usize]).unwrap()
    }

    #[test]
    fn hundreds_of_items_are_one_draw_call() {
        let font = Font::new(include_bytes!("../../../rust3d-overlay/tests/boxes.ttf").to_vec());
        let label = Text::new(&font.unwrap(), 12.0, "AVgio").layout();
        let icons: Vec<Texture> = (0..60).map(|i| icon(128 + i % 3 * 64, i as u8)).collect();
        let large = icon(600, 9);
        let mut overlay = Overlay::new();
        for i in 0..600 {
            let (x, y) = ((i % 30 * 10) as f32, (i / 30 * 10) as f32);
            let rect = Rect::new(x, y, 9.0, 9.0);
            overlay.shape(rect, Shape::new(0x336699).radius(2.0));
            overlay.picture(rect, icons[i % icons.len()].clone());
            overlay.push_clip(rect);
            overlay.text(&label, x, y, 0xffffff);
            overlay.pop_clip();
        }
        let mut renderer = Renderer::new(320, 240).unwrap();
        renderer.render_overlay(0, &overlay).unwrap();
        let painter = renderer.painter.as_ref().unwrap();
        assert_eq!(painter.draw_calls(), 1);
        // A shape, an icon and the one letter that is within the clip, 600 times.
        assert_eq!(painter.instances(), 1800);
        assert_eq!(painter.stored()[1..], [60, 0]);

        // One image of its own needs no other draw call; what surrounds it does not mind.
        overlay.picture(Rect::new(0.0, 0.0, 50.0, 50.0), large.clone());
        overlay.shape(Rect::new(0.0, 0.0, 5.0, 5.0), Shape::new(0));
        renderer.render_overlay(0, &overlay).unwrap();
        let painter = renderer.painter.as_ref().unwrap();
        assert_eq!((painter.draw_calls(), painter.stored()[2]), (1, 1));

        // Images are freed with the last handle.
        drop((overlay, icons, large));
        renderer.render_overlay(0, &Overlay::new()).unwrap();
        let painter = renderer.painter.as_ref().unwrap();
        assert_eq!((painter.draw_calls(), &painter.stored()[1..]), (0, &[0, 0][..]));
    }
}
