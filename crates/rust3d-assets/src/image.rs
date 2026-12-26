use std::{
    fs::File,
    io::{BufWriter, Cursor},
    path::Path,
};

use rust3d_core::Texture;
use zune_jpeg::{
    JpegDecoder,
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
};

/// An 8-bit sRGB image with alpha, stored row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

/// Reading or writing an image failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ImageError {
    /// The file could not be opened or created.
    #[error("cannot open image: {0}")]
    Io(#[from] std::io::Error),
    /// The file is a damaged PNG.
    #[error("cannot read PNG: {0}")]
    Decode(#[from] png::DecodingError),
    /// The file is a damaged JPEG.
    #[error("cannot read JPEG: {0}")]
    Jpeg(#[from] zune_jpeg::errors::DecodeErrors),
    /// The file is something else.
    #[error("neither a PNG nor a JPEG")]
    Unknown,
    /// Writing failed.
    #[error("cannot write PNG: {0}")]
    Encode(#[from] png::EncodingError),
    /// The PNG has a pixel layout other than 8-bit grey or RGB, with or without
    /// alpha.
    #[error("unsupported PNG pixel format {0:?}")]
    Format(png::ColorType),
}

/// How two images of the same size differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageDiff {
    /// Pixels where some channel differs by more than the threshold.
    pub differing: usize,
    /// All pixels.
    pub total: usize,
    /// Largest difference in any channel of any pixel, whatever the threshold.
    pub max_delta: u8,
}

impl ImageDiff {
    /// Differing pixels as a fraction of all pixels.
    pub fn fraction(&self) -> f64 {
        self.differing as f64 / self.total.max(1) as f64
    }
}

impl Image {
    /// Wraps pixels; `None` unless there are exactly `width * height`, and at
    /// least one.
    pub fn from_pixels(width: u32, height: u32, pixels: Vec<[u8; 4]>) -> Option<Self> {
        let expected = u64::from(width) * u64::from(height);
        (expected > 0 && pixels.len() as u64 == expected).then_some(Self { width, height, pixels })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// All pixels as `[red, green, blue, alpha]`.
    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.pixels
    }

    /// One pixel, or `None` outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let index = y as usize * self.width as usize + x as usize;
        (x < self.width && y < self.height).then(|| self.pixels[index])
    }

    /// Compares with another image, ignoring channel differences of up to
    /// `threshold`. `None` if the sizes differ.
    pub fn diff(&self, other: &Self, threshold: u8) -> Option<ImageDiff> {
        if (self.width, self.height) != (other.width, other.height) {
            return None;
        }
        let mut diff = ImageDiff { differing: 0, total: self.pixels.len(), max_delta: 0 };
        for (a, b) in self.pixels.iter().zip(&other.pixels) {
            let delta = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            diff.differing += usize::from(delta > threshold);
            diff.max_delta = diff.max_delta.max(delta);
        }
        Some(diff)
    }

    /// Writes a PNG.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), ImageError> {
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(self.pixels.as_flattened())?;
        writer.finish()?;
        Ok(())
    }

    /// Reads a PNG or JPEG file; the contents decide which.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or is not an image of either kind.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ImageError> {
        Self::decode(&std::fs::read(path)?)
    }

    /// Decodes the contents of a PNG or JPEG file. Channels of 16 bits are
    /// reduced to 8.
    ///
    /// # Errors
    ///
    /// Fails if the data is not an image of either kind.
    pub fn decode(data: &[u8]) -> Result<Self, ImageError> {
        if data.starts_with(b"\x89PNG") {
            Self::decode_png(data)
        } else if data.starts_with(b"\xff\xd8\xff") {
            Self::decode_jpeg(data)
        } else {
            Err(ImageError::Unknown)
        }
    }

    fn decode_png(data: &[u8]) -> Result<Self, ImageError> {
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut data)?;
        let data = &data[..info.buffer_size()];
        let pixels = match info.color_type {
            png::ColorType::Rgba => data.as_chunks().0.to_vec(),
            png::ColorType::Rgb => {
                data.as_chunks().0.iter().map(|&[r, g, b]| [r, g, b, 255]).collect()
            }
            png::ColorType::Grayscale => data.iter().map(|&v| [v, v, v, 255]).collect(),
            png::ColorType::GrayscaleAlpha => {
                data.as_chunks().0.iter().map(|&[v, a]| [v, v, v, a]).collect()
            }
            other @ png::ColorType::Indexed => return Err(ImageError::Format(other)),
        };
        Ok(Self { width: info.width, height: info.height, pixels })
    }

    fn decode_jpeg(data: &[u8]) -> Result<Self, ImageError> {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut decoder = JpegDecoder::new_with_options(Cursor::new(data), options);
        let data = decoder.decode()?;
        let pixels = data.as_chunks().0.iter().map(|&[r, g, b]| [r, g, b, 255]).collect();
        let size = decoder.info().map_or((0, 0), |i| (i.width.into(), i.height.into()));
        Self::from_pixels(size.0, size.1, pixels).ok_or(ImageError::Unknown)
    }
}

/// So that materials accept images: `.color_map(Image::load("wood.png")?)`.
impl From<Image> for Texture {
    fn from(image: Image) -> Self {
        Self::new(image.width, image.height, image.pixels).expect("images are never empty")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_counts_pixels_above_the_threshold() {
        let a = Image::from_pixels(3, 1, vec![[10, 10, 10, 255]; 3]).unwrap();
        let b =
            Image::from_pixels(3, 1, vec![[10, 10, 10, 255], [12, 10, 10, 255], [10, 10, 90, 255]])
                .unwrap();
        assert_eq!(a.diff(&b, 2), Some(ImageDiff { differing: 1, total: 3, max_delta: 80 }));
        assert_eq!(a.diff(&b, 0).unwrap().differing, 2);
        assert_eq!(a.diff(&Image::from_pixels(1, 3, vec![[0; 4]; 3]).unwrap(), 0), None);
    }

    #[test]
    fn png_round_trips() {
        let image = Image::from_pixels(2, 1, vec![[1, 2, 3, 255], [4, 5, 6, 7]]).unwrap();
        let path = std::env::temp_dir().join(format!("rust3d-image-{}.png", std::process::id()));
        image.save_png(&path).unwrap();
        let loaded = Image::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded.unwrap(), image);
    }

    #[test]
    fn grey_and_indexed_pngs_become_rgba() {
        let load = |color, data: &[u8]| {
            let name = format!("rust3d-{color:?}-{}.png", std::process::id());
            let path = std::env::temp_dir().join(name);
            let mut encoder = png::Encoder::new(File::create(&path).unwrap(), 1, 1);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_palette(vec![1, 2, 3, 4, 5, 6]);
            encoder.write_header().unwrap().write_image_data(data).unwrap();
            let loaded = Image::load(&path);
            std::fs::remove_file(&path).unwrap();
            loaded.unwrap().pixels()[0]
        };
        assert_eq!(load(png::ColorType::Grayscale, &[7]), [7, 7, 7, 255]);
        assert_eq!(load(png::ColorType::GrayscaleAlpha, &[7, 8]), [7, 7, 7, 8]);
        assert_eq!(load(png::ColorType::Indexed, &[1]), [4, 5, 6, 255]);
    }

    #[test]
    fn jpegs_are_recognised_by_their_contents() {
        // Written by libjpeg at quality 100: 16 x 8, left half red, right half blue.
        let image = Image::decode(include_bytes!("../tests/red-blue.jpg")).unwrap();
        assert_eq!((image.width(), image.height()), (16, 8));
        for (x, expected) in [(2, [255, 0, 0, 255]), (13, [0, 0, 255, 255])] {
            let actual = image.pixel(x, 4).unwrap();
            assert!(actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) < 4), "{actual:?}");
        }
    }

    #[test]
    fn damaged_and_foreign_files_are_errors() {
        let jpeg = include_bytes!("../tests/red-blue.jpg");
        assert!(matches!(Image::decode(b"GIF89a"), Err(ImageError::Unknown)));
        assert!(matches!(Image::decode(b""), Err(ImageError::Unknown)));
        assert!(matches!(Image::decode(&jpeg[..20]), Err(ImageError::Jpeg(_))));
        assert!(matches!(Image::decode(b"\x89PNG\r\n\x1a\n"), Err(ImageError::Decode(_))));
    }

    #[test]
    fn wrong_pixel_counts_are_refused() {
        assert_eq!(Image::from_pixels(2, 2, vec![[0; 4]; 3]), None);
        assert_eq!(Image::from_pixels(0, 2, vec![]), None);
    }
}
