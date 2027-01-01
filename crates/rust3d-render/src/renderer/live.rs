//! Scenes in pictures of an overlay.

use std::sync::atomic::Ordering;

use rust3d_core::{Camera, Scene};
use rust3d_overlay::LivePicture;

use super::{Effects, FrameData, Renderer, Target, check_size};
use crate::{Quality, RenderError, View};

impl Renderer {
    /// Draws a scene into a picture that overlays can show: a character in a menu, for example.
    /// Call this before the frame that shows it, once for each picture that has to change.
    /// Everything stays on the GPU.
    ///
    /// ```no_run
    /// use rust3d_core::*;
    /// use rust3d_overlay::{LivePicture, Overlay, Rect};
    /// use rust3d_render::Renderer;
    ///
    /// # let mut renderer = Renderer::new(640, 480)?;
    /// # let hero = Scene::new();
    /// let portrait = LivePicture::new(200, 300);
    /// let camera = PerspectiveCamera::new(30.0, 200.0 / 300.0, 0.1, 100.0).at(0.0, 1.0, 5.0);
    /// renderer.render_live(&portrait, &hero, &camera)?;
    ///
    /// let mut overlay = Overlay::new();
    /// overlay.picture(Rect::new(40.0, 40.0, 200.0, 300.0), &portrait);
    /// renderer.render_overlay(0x203040, &overlay)?;
    /// # Ok::<(), rust3d_render::RenderError>(())
    /// ```
    ///
    /// Where there are no objects, the picture is transparent, whatever the background of the
    /// scene. Edges are as smooth as [`Quality::samples`] says. Lights, shadows, environments,
    /// fog, exposure and tone mapping work as in [`render`](Self::render). Bloom, vignette,
    /// grain, [occlusion](Quality::occlusion_samples), [lit fog](Quality::fog_samples) and the blur of a
    /// [lens](Quality::lens_samples) are left out.
    ///
    /// Scenes do not get in each other's way: what one uploaded stays until the program drops
    /// it. The picture's memory is freed after its last handle is dropped, also those in
    /// overlays.
    ///
    /// # Errors
    ///
    /// As `render`, and if the size of the picture is unusable.
    pub fn render_live(
        &mut self,
        live: &LivePicture,
        scene: &Scene,
        camera: &dyn Camera,
    ) -> Result<(), RenderError> {
        let size = live.size();
        check_size(size.0, size.1, self.max_size)?;
        let quality =
            Quality { occlusion_samples: 0, lens_samples: 0, fog_samples: 0, ..self.quality };
        let views = [View::new(camera)];
        let mut frame = FrameData::collect(scene, &views, self.max_size, &quality, false)?;
        if let Some(environment) = &scene.environment {
            let layout = &self.pipelines.surroundings_layout;
            self.surroundings.set_environment(&self.device, &self.queue, layout, environment);
            frame.set_environment(environment.intensity, &self.surroundings.soft_light);
        }
        self.start_painter();
        let Some(painter) = &mut self.painter else { return Ok(()) };
        let (format, samples) = (self.output.view_format(), self.quality.samples);
        let target = painter.live_target(&self.device, format, live, samples);
        let target = Target {
            view: &target.view,
            attachments: target.attachments,
            size,
            clear: wgpu::Color::TRANSPARENT,
        };
        // Those of the last frame, which this is not.
        let draw_calls = self.draw_calls.load(Ordering::Relaxed);
        self.draw(&frame, &Effects::default(), &target);
        self.draw_calls.store(draw_calls, Ordering::Relaxed);
        self.finish(None)
    }
}

#[cfg(test)]
mod tests {
    use rust3d_core::{
        BasicMaterial, Environment, Mesh, OrthographicCamera, PlaneGeometry, StandardMaterial,
        Texture,
    };
    use rust3d_overlay::{Overlay, Rect};

    use super::*;

    fn scene(sky: u32) -> Scene {
        let mut scene = Scene::new();
        scene.environment = Some(Environment::sky(sky, 0xffffff, 0x334422));
        let map = Texture::new(1, 1, vec![[255; 4]]).unwrap();
        let material = StandardMaterial::new().color_map(map);
        scene.add(Mesh::new(PlaneGeometry::new(1.0, 1.0), material));
        scene
    }

    fn sizes(renderer: &Renderer) -> Vec<(u32, u32)> {
        let mut sizes = renderer.painter.as_ref().unwrap().live_sizes();
        sizes.sort_unstable();
        sizes
    }

    #[test]
    fn uploads_of_other_scenes_stay() {
        let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let mut renderer = Renderer::new(8, 8).unwrap();
        let (main, live) = (scene(0x4488cc), LivePicture::new(8, 8));
        renderer.render(&main, &camera).unwrap();
        let (address, buffer) =
            renderer.geometries.iter().map(|(k, g)| (*k, g.vertices.clone())).next().unwrap();
        let reflections = renderer.surroundings.reflections.clone();
        let fixed = scene(0xcc6622);
        for i in 0..3 {
            // One that stays, and one with a new geometry each time.
            renderer.render_live(&live, &fixed, &camera).unwrap();
            assert_ne!(renderer.surroundings.reflections, reflections);
            let mut changing = Scene::new();
            let plane = PlaneGeometry::new(1.0 + i as f32, 1.0);
            changing.add(Mesh::new(plane, BasicMaterial::new()));
            renderer.render_live(&live, &changing, &camera).unwrap();
            drop(changing);
            renderer.render(&main, &camera).unwrap();
            assert_eq!(renderer.geometries[&address].vertices, buffer);
            assert_eq!(renderer.surroundings.reflections, reflections);
            assert_eq!((renderer.geometries.len(), renderer.textures.len()), (2, 2));
            assert_eq!(renderer.surroundings.prepared.len(), 2);
        }
    }

    #[test]
    fn memory_is_shared_and_freed_with_the_last_handle() {
        let camera = OrthographicCamera::new(2.0, 1.0, 0.1, 10.0).at(0.0, 0.0, 5.0);
        let mut renderer = Renderer::new(8, 8).unwrap();
        let (a, b) = (LivePicture::new(8, 8), LivePicture::new(8, 8));
        for live in [&a, &b, &a] {
            renderer.render_live(live, &Scene::new(), &camera).unwrap();
        }
        assert_eq!(sizes(&renderer), [(8, 8), (8, 8)]);
        let samples = renderer.quality.samples;
        let format = renderer.output.view_format();
        let painter = renderer.painter.as_mut().unwrap();
        let depths = [&a, &b]
            .map(|live| painter.live_target(&renderer.device, format, live, samples))
            .map(|target| target.attachments.depth);
        assert_eq!(depths[0], depths[1]);

        // The old size does not stay.
        a.resize(9, 9);
        renderer.render_live(&a, &Scene::new(), &camera).unwrap();
        assert_eq!(sizes(&renderer), [(8, 8), (9, 9)]);

        // An overlay counts as a user.
        let mut overlay = Overlay::new();
        overlay.picture(Rect::new(0.0, 0.0, 8.0, 8.0), &a);
        drop((a, b));
        renderer.render_overlay(0, &overlay).unwrap();
        assert_eq!(sizes(&renderer), [(9, 9)]);
        drop(overlay);
        renderer.render(&Scene::new(), &camera).unwrap();
        assert!(sizes(&renderer).is_empty());
    }
}
