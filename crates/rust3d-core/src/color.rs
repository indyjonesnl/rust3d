use std::{fmt, str::FromStr};

/// An opaque colour, stored as linear RGB.
///
/// Hex codes and [`Color::srgb`] are what designers and three.js use: values in
/// the sRGB colour space. They are converted once, here, because lighting maths
/// is only correct on linear values.
///
/// ```
/// use rust3d_core::Color;
///
/// let teal = Color::hex(0x44aa88);
/// assert_eq!(teal, "#44aa88".parse()?);
/// assert_eq!(teal.to_string(), "#44aa88");
/// # Ok::<(), rust3d_core::ParseColorError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Linear red.
    pub r: f32,
    /// Linear green.
    pub g: f32,
    /// Linear blue.
    pub b: f32,
}

impl Color {
    /// Black.
    pub const BLACK: Self = Self::linear(0.0, 0.0, 0.0);
    /// White.
    pub const WHITE: Self = Self::linear(1.0, 1.0, 1.0);

    /// A colour from linear components.
    pub const fn linear(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    /// A colour from sRGB components in `0.0..=1.0`.
    pub fn srgb(r: f32, g: f32, b: f32) -> Self {
        Self::linear(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b))
    }

    /// A colour from a `0xRRGGBB` sRGB code. Bits above the low 24 are ignored.
    pub fn hex(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes();
        Self::srgb(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0)
    }

    /// The nearest 8-bit sRGB value, clamping out-of-range components.
    pub fn to_srgb8(self) -> [u8; 3] {
        [self.r, self.g, self.b].map(|c| (linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0).round() as u8)
    }

    /// Whether every component is a finite, non-negative number.
    pub fn is_valid(self) -> bool {
        [self.r, self.g, self.b].iter().all(|c| c.is_finite() && *c >= 0.0)
    }
}

impl From<u32> for Color {
    fn from(rgb: u32) -> Self {
        Self::hex(rgb)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.to_srgb8();
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

/// A string was not a `#rrggbb` or `#rgb` colour.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid colour {input:?}: expected \"#rrggbb\" or \"#rgb\"")]
pub struct ParseColorError {
    input: String,
}

impl FromStr for Color {
    type Err = ParseColorError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let error = || ParseColorError { input: input.to_owned() };
        let digits = input.strip_prefix('#').ok_or_else(error)?;
        // `from_str_radix` accepts a leading `+`, which is not a hex digit.
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(error());
        }
        let value = u32::from_str_radix(digits, 16).map_err(|_| error())?;
        match digits.len() {
            6 => Ok(Self::hex(value)),
            3 => {
                let [r, g, b] = [value >> 8, (value >> 4) & 0xf, value & 0xf].map(|n| n * 0x11);
                Ok(Self::hex(r << 16 | g << 8 | b))
            }
            _ => Err(error()),
        }
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_8_bit_level_survives_the_round_trip() {
        for level in 0..=255u32 {
            let rgb = level << 16 | level << 8 | level;
            assert_eq!(Color::hex(rgb).to_srgb8(), [level as u8; 3]);
        }
    }

    #[test]
    fn mid_grey_is_darker_in_linear_space() {
        assert!((Color::hex(0x808080).r - 0.2159).abs() < 1e-3);
    }

    #[test]
    fn short_hex_doubles_each_digit() {
        assert_eq!("#4a8".parse::<Color>().unwrap(), Color::hex(0x44aa88));
    }

    #[test]
    fn malformed_strings_are_rejected() {
        for bad in ["", "#", "44aa88", "#44aa8", "#gg0000", "#+4aa88", "#44aa88ff", "red"] {
            assert!(bad.parse::<Color>().is_err(), "{bad:?} was accepted");
        }
    }
}
