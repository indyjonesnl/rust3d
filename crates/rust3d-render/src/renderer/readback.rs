//! Frames as pixels in main memory.

use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{Output, Renderer, offscreen_texture};
use crate::{Image, RenderError};

/// A picture that is not there yet. It borrows nothing, so it can be awaited anywhere.
pub type ImageFuture = Pin<Box<dyn Future<Output = Result<Image, RenderError>>>>;

/// A copy of a frame on its way to main memory.
struct Reading {
    device: wgpu::Device,
    buffer: wgpu::Buffer,
    size: (u32, u32),
    padded_row: u32,
    /// Whether blue comes first.
    swapped: bool,
    done: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
}

impl Renderer {
    /// Copies the last frame out of graphics memory. Before the first frame the
    /// image is transparent black.
    ///
    /// # Errors
    ///
    /// Fails if this renderer draws to a window or the driver reports an error.
    #[cfg(not(target_family = "wasm"))]
    pub fn read_image(&self) -> Result<Image, RenderError> {
        pollster::block_on(self.read_image_async())
    }

    /// As `read_image`, for browsers, where programs cannot wait. The copy is made now, so the
    /// renderer can draw the next frame before the result is there. Outside browsers, the
    /// result blocks when it is awaited.
    ///
    /// # Errors
    ///
    /// Fails if this renderer draws to a window or the driver reports an error.
    pub fn read_image_async(&self) -> ImageFuture {
        let reading = self.start_reading();
        Box::pin(async move { reading?.finish().await })
    }

    /// Draws a frame into memory instead of the window, and returns it: a screenshot. Also
    /// works while there is no window.
    ///
    /// ```no_run
    /// # use rust3d_core::*;
    /// # use rust3d_render::{Overlay, Renderer};
    /// # let (scene, overlay) = (Scene::new(), Overlay::new());
    /// # let camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 100.0);
    /// # let mut renderer = Renderer::new(64, 64)?;
    /// let picture = renderer.capture(|r| r.render_with_overlay(&scene, &camera, &overlay))?;
    /// picture.save_png("screenshot.png")?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if drawing does or the driver reports an error.
    #[cfg(not(target_family = "wasm"))]
    pub fn capture(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<(), RenderError>,
    ) -> Result<Image, RenderError> {
        pollster::block_on(self.capture_async(draw))
    }

    /// As `capture`, for browsers, where programs cannot wait. Draws now; the renderer can go
    /// on with the next frame before the result is there.
    ///
    /// # Errors
    ///
    /// Fails if drawing does or the driver reports an error.
    pub fn capture_async(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<(), RenderError>,
    ) -> ImageFuture {
        let size = self.size;
        let texture = offscreen_texture(&self.device, self.output.view_format(), size.0, size.1);
        let output = std::mem::replace(&mut self.output, Output::Offscreen(texture));
        let reading = draw(self).and_then(|()| self.start_reading());
        self.output = output;
        // In case it was resized meanwhile, which the window does not know.
        let restored = if self.size == size { Ok(()) } else { self.resize(size.0, size.1) };
        Box::pin(async move {
            restored?;
            reading?.finish().await
        })
    }

    fn start_reading(&self) -> Result<Reading, RenderError> {
        let Output::Offscreen(texture) = &self.output else {
            return Err(RenderError::NotOffscreen);
        };
        let (width, height) = self.size;
        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rust3d readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let done = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&done);
        // `get_mapped_range` in `finish` reports whether mapping worked.
        buffer.map_async(wgpu::MapMode::Read, .., move |_| signal.store(true, Ordering::Release));
        Ok(Reading {
            device: self.device.clone(),
            buffer,
            size: (width, height),
            padded_row,
            swapped: texture.format().remove_srgb_suffix() == wgpu::TextureFormat::Bgra8Unorm,
            done,
            error: Arc::clone(&self.error),
        })
    }
}

impl Reading {
    async fn finish(self) -> Result<Image, RenderError> {
        while !self.done.load(Ordering::Acquire) {
            #[cfg(not(target_family = "wasm"))]
            let how = wgpu::PollType::Wait { submission_index: None, timeout: None };
            #[cfg(target_family = "wasm")]
            let how = wgpu::PollType::Poll;
            self.device.poll(how).map_err(|e| RenderError::Gpu(e.to_string()))?;
            #[cfg(target_family = "wasm")]
            if !self.done.load(Ordering::Acquire) {
                web::pause().await;
            }
        }
        if let Some(message) = self.error.lock().unwrap_or_else(PoisonError::into_inner).take() {
            return Err(RenderError::Gpu(message));
        }
        let data = self.buffer.get_mapped_range(..).map_err(|e| RenderError::Gpu(e.to_string()))?;
        let (width, height) = self.size;
        let pixels: Vec<[u8; 4]> = data
            .chunks_exact(self.padded_row as usize)
            .flat_map(|padded| padded[..width as usize * 4].as_chunks::<4>().0.iter().copied())
            .map(|[r, g, b, a]| if self.swapped { [b, g, r, a] } else { [r, g, b, a] })
            .collect();
        Image::from_pixels(width, height, pixels).ok_or_else(|| {
            RenderError::Gpu("readback returned the wrong amount of data".to_owned())
        })
    }
}

#[cfg(target_family = "wasm")]
mod web {
    use js_sys::{Function, Promise, Reflect, global};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    /// Lets the browser do other things for a moment. WebGL makes no progress before it can.
    pub async fn pause() {
        let promise = Promise::new(&mut |resolve, _| {
            // Pages and workers both have it.
            let timer = Reflect::get(&global(), &"setTimeout".into());
            let timer = timer.and_then(|timer| timer.dyn_into::<Function>());
            // Without a timer, at least go on.
            if timer.and_then(|timer| timer.call2(&JsValue::NULL, &resolve, &2.into())).is_err() {
                let _ = resolve.call0(&JsValue::NULL);
            }
        });
        let _ = JsFuture::from(promise).await;
    }
}
