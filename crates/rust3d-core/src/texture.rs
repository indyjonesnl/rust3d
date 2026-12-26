use std::sync::Arc;

#[cfg(feature = "json")]
use serde::{Deserialize, Serialize};

/// An image to put on surfaces, behind a cheap, shareable handle.
///
/// Cloning shares the pixels, on the CPU and on the GPU, even if the clones are
/// repeated or filtered differently.
///
/// Pixels are sRGB, like those of any ordinary image. There is no colour space
/// to set: it follows from what a material uses the texture for.
///
/// ```
/// use rust3d_core::{Filter, StandardMaterial, Texture};
///
/// let (dark, light) = ([40, 40, 40, 255], [220, 220, 220, 255]);
/// let checkers = Texture::new(2, 2, vec![dark, light, light, dark])?
///     .repeat(8.0, 8.0)
///     .filter(Filter::Nearest);
/// let floor = StandardMaterial::new().color_map(checkers);
/// # Ok::<(), rust3d_core::TextureError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Texture {
    data: Arc<TextureData>,
    /// How many times the image fits across texture coordinates from 0 to 1,
    /// counted from the bottom left. Negative numbers mirror it.
    pub repeat: [f32; 2],
    /// How colours between pixels are chosen.
    pub filter: Filter,
    /// What is outside the image: across and up.
    pub wrap: [Wrap; 2],
}

/// How a texture looks when it is larger on screen than in memory. Seen from
/// far away it is always smoothed, because it would flicker otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum Filter {
    /// Blend neighbouring pixels.
    #[default]
    Linear,
    /// Show pixels as sharp squares.
    Nearest,
}

/// What texture coordinates outside the image show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum Wrap {
    /// The image again. Opposite edges blend into each other.
    #[default]
    Repeat,
    /// The image again, but every other copy mirrored, so that edges meet.
    Mirror,
    /// The nearest edge of the image.
    Clamp,
}

/// The pixels of a [`Texture`].
#[derive(Debug, PartialEq, Eq)]
pub struct TextureData {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
    opaque: bool,
}

impl TextureData {
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Red, green, blue and alpha, row by row from the top left.
    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.pixels
    }

    /// Whether every pixel is opaque.
    pub fn is_opaque(&self) -> bool {
        self.opaque
    }
}

/// Pixels do not form an image.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "a {width}x{height} texture needs at least one pixel and exactly width x height, got {pixels}"
)]
pub struct TextureError {
    /// Width asked for.
    pub width: u32,
    /// Height asked for.
    pub height: u32,
    /// Pixels supplied.
    pub pixels: usize,
}

impl Texture {
    /// Makes a texture from sRGB pixels with alpha, row by row from the top left.
    ///
    /// # Errors
    ///
    /// Fails unless there are exactly `width * height` pixels, and at least one.
    pub fn new(width: u32, height: u32, pixels: Vec<[u8; 4]>) -> Result<Self, TextureError> {
        let expected = u64::from(width) * u64::from(height);
        if expected == 0 || pixels.len() as u64 != expected {
            return Err(TextureError { width, height, pixels: pixels.len() });
        }
        let opaque = pixels.iter().all(|pixel| pixel[3] == 255);
        Ok(Self {
            data: Arc::new(TextureData { width, height, pixels, opaque }),
            repeat: [1.0; 2],
            filter: Filter::default(),
            wrap: [Wrap::default(); 2],
        })
    }

    /// Sets how many times the image fits across the surface.
    pub fn repeat(mut self, across: f32, up: f32) -> Self {
        self.repeat = [across, up];
        self
    }

    /// Sets how colours between pixels are chosen.
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filter = filter;
        self
    }

    /// Sets what is outside the image, in both directions.
    pub fn wrap(mut self, wrap: Wrap) -> Self {
        self.wrap = [wrap; 2];
        self
    }

    /// The pixels. Renderers can cache by the identity of the allocation.
    pub fn data(&self) -> &Arc<TextureData> {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_counts_are_checked() {
        assert!(Texture::new(2, 1, vec![[0; 4]; 2]).is_ok());
        for (width, height, pixels) in [(2, 1, 3), (0, 0, 0), (0, 5, 0), (u32::MAX, u32::MAX, 1)] {
            let error = Texture::new(width, height, vec![[0; 4]; pixels]).unwrap_err();
            assert_eq!(error, TextureError { width, height, pixels });
        }
    }

    #[test]
    fn one_translucent_pixel_makes_a_texture_translucent() {
        let opaque = |alpha| {
            let pixels = vec![[9, 9, 9, 255], [9, 9, 9, alpha]];
            Texture::new(2, 1, pixels).unwrap().data().is_opaque()
        };
        assert!(opaque(255) && !opaque(254));
    }
}
