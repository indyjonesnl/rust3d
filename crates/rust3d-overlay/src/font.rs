use std::{
    cell::RefCell,
    fmt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use swash::{
    FontRef, Tag,
    scale::{Render, ScaleContext, Source},
    shape::ShapeContext,
    text::cluster::{Boundary, CharCluster, CharInfo, Parser, Token},
    zeno::{Format, Vector},
};

use crate::Rect;

/// A font could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FontError {
    /// It is not in a format that can be read.
    #[error("not a TrueType or OpenType font; WOFF files must be unpacked first")]
    Format,
    /// The collection has fewer fonts.
    #[error("the file has no font number {0}")]
    Index(usize),
}

/// A TrueType or OpenType font, behind a cheap, shareable handle.
#[derive(Clone)]
pub struct Font(Arc<Inner>);

struct Inner {
    data: Arc<[u8]>,
    offset: u32,
    key: swash::CacheKey,
    variations: Vec<(Tag, f32)>,
    /// What those come down to, for every axis.
    coords: Vec<i16>,
    id: u64,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font")
            .field("id", &self.0.id)
            .field("bytes", &self.0.data.len())
            .finish_non_exhaustive()
    }
}

impl PartialEq for Font {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

/// How tall the text of a font is, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// From the baseline up to the highest letters.
    pub ascent: f32,
    /// From the baseline down to the lowest letters. Not negative.
    pub descent: f32,
    /// From one baseline to the next, as the font recommends.
    pub line_height: f32,
    /// Height of capitals, or 0 if the font does not say.
    pub cap_height: f32,
    /// Height of small letters such as x, or 0 if the font does not say.
    pub x_height: f32,
}

/// How much of each pixel a glyph covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphImage {
    /// From the origin to the left side.
    pub left: i32,
    /// From the baseline up to the top side.
    pub top: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Row by row from the top left; 255 is all of the pixel.
    pub coverage: Vec<u8>,
}

/// One or more characters that belong together, as glyphs.
pub(crate) struct Cluster {
    /// First byte in the text.
    pub start: usize,
    /// Last byte plus one.
    pub end: usize,
    pub advance: f32,
    pub glyphs: Vec<ShapedGlyph>,
    pub is_space: bool,
    /// Whether a line can start here.
    pub can_break: bool,
}

/// Position relative to the start of the cluster.
pub(crate) struct ShapedGlyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
}

thread_local! {
    // Caches of what fonts contain.
    static SHAPING: RefCell<ShapeContext> = RefCell::new(ShapeContext::new());
    static SCALING: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
}

impl Font {
    /// Reads a font from the contents of a `.ttf` or `.otf` file, or the first one in a
    /// `.ttc` file.
    ///
    /// # Errors
    ///
    /// Fails if it is something else.
    pub fn new(data: impl Into<Arc<[u8]>>) -> Result<Self, FontError> {
        Self::from_collection(data, 0)
    }

    /// Reads one of the fonts in a `.ttc` file, counted from 0.
    ///
    /// # Errors
    ///
    /// Fails if it is not a font, or if there are not that many.
    pub fn from_collection(data: impl Into<Arc<[u8]>>, index: usize) -> Result<Self, FontError> {
        let data = data.into();
        let file = swash::FontDataRef::new(&data).ok_or(FontError::Format)?;
        let font = file.get(index).ok_or(FontError::Index(index))?;
        let (offset, key) = (font.offset, font.key);
        // swash counts on these tables, and on at least one width.
        let table = |tag| font.table(swash::tag_from_bytes(tag));
        let complete = [b"head", b"hmtx", b"maxp"].into_iter().all(|tag| table(tag).is_some());
        let widths = table(b"hhea").and_then(|table| table.get(34..36));
        let has_widths = widths.is_some_and(|count| count != [0, 0]);
        // Without a size of the em, nothing can be scaled.
        if !complete || !has_widths || font.metrics(&[]).units_per_em == 0 {
            return Err(FontError::Format);
        }
        Ok(Self(Arc::new(Inner {
            data,
            offset,
            key,
            variations: Vec::new(),
            coords: Vec::new(),
            id: next_id(),
        })))
    }

    /// The font with one of its axes at another value, such as `"wght"` at 700 for bold.
    /// Changes nothing if it lacks that axis; most fonts have none.
    ///
    /// Do this once and keep the result: every call makes a font with glyphs of its own.
    #[must_use]
    pub fn variation(&self, axis: &str, value: f32) -> Self {
        let tag = swash::tag_from_str_lossy(axis);
        let mut variations = self.0.variations.clone();
        variations.retain(|(other, _)| *other != tag);
        variations.push((tag, value));
        let axes = self.as_ref().variations();
        let coords = axes.normalized_coords(variations.iter().copied()).collect();
        let Inner { offset, key, .. } = *self.0;
        let data = Arc::clone(&self.0.data);
        Self(Arc::new(Inner { data, offset, key, variations, coords, id: next_id() }))
    }

    /// Identifies the font, for caches of glyphs. Clones have the same one.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    fn as_ref(&self) -> FontRef<'_> {
        FontRef { data: &self.0.data, offset: self.0.offset, key: self.0.key }
    }

    /// Whether the font can show a character.
    pub fn has(&self, character: char) -> bool {
        self.as_ref().charmap().map(character) != 0
    }

    /// How tall text of this size is. The size is that of the em, as in CSS.
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let metrics = self.as_ref().metrics(&self.0.coords).scale(usable(size));
        FontMetrics {
            ascent: metrics.ascent,
            descent: metrics.descent,
            line_height: metrics.ascent + metrics.descent + metrics.leading,
            cap_height: metrics.cap_height,
            x_height: metrics.x_height,
        }
    }

    /// Width of a line of text, with kerning.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.shape(text, size).iter().map(|cluster| cluster.advance).sum()
    }

    /// Chooses and places the glyphs of a line of text.
    pub(crate) fn shape(&self, text: &str, size: f32) -> Vec<Cluster> {
        let font = self.as_ref();
        let charmap = font.charmap();
        let boundaries = swash::text::analyze(text.chars());
        let tokens =
            text.char_indices().zip(boundaries).map(|((offset, ch), (properties, boundary))| {
                Token {
                    // Fonts have no picture of tabs and the like.
                    ch: if ch.is_control() { ' ' } else { ch },
                    offset: offset as u32,
                    len: ch.len_utf8() as u8,
                    info: CharInfo::new(properties, boundary),
                    data: 0,
                }
            });
        let mut parser = Parser::new(swash::text::Script::Latin, tokens);
        let mut cluster = CharCluster::new();
        let mut clusters = Vec::new();
        SHAPING.with_borrow_mut(|context| {
            let builder = context.builder(font).size(usable(size));
            let mut shaper = builder.normalized_coords(&self.0.coords).build();
            while parser.next(&mut cluster) {
                cluster.map(|ch| charmap.map(ch));
                shaper.add_cluster(&cluster);
            }
            shaper.shape_with(|cluster| {
                let source = cluster.source.to_range();
                let characters = text.get(source.clone()).unwrap_or_default();
                let mut advance = 0.0;
                let mut glyphs = Vec::with_capacity(cluster.glyphs.len());
                for glyph in cluster.glyphs {
                    glyphs.push(ShapedGlyph { id: glyph.id, x: advance + glyph.x, y: glyph.y });
                    advance += glyph.advance;
                }
                let boundary = cluster.info.boundary();
                clusters.push(Cluster {
                    start: source.start,
                    end: source.end,
                    advance,
                    glyphs,
                    is_space: characters.chars().all(char::is_whitespace),
                    can_break: matches!(boundary, Boundary::Line | Boundary::Mandatory),
                });
            });
        });
        clusters
    }

    /// Draws a glyph, moved to the right by `shift`, a part of a pixel. `None` if there is
    /// nothing to see, as for a space.
    pub fn rasterize(&self, glyph: u16, size: f32, shift: f32) -> Option<GlyphImage> {
        let image = self.with_scaler(size, |scaler| {
            Render::new(&[Source::Outline])
                .format(Format::Alpha)
                .offset(Vector::new(shift, 0.0))
                .render(scaler, glyph)
        })?;
        let place = image.placement;
        (place.width > 0 && place.height > 0).then_some(GlyphImage {
            left: place.left,
            top: place.top,
            width: place.width,
            height: place.height,
            coverage: image.data,
        })
    }

    /// The box around a glyph's outline, relative to its origin on the baseline.
    pub fn glyph_bounds(&self, glyph: u16, size: f32) -> Option<Rect> {
        let outline = self.with_scaler(size, |scaler| scaler.scale_outline(glyph))?;
        let bounds = outline.bounds();
        let rect = Rect::new(bounds.min.x, -bounds.max.y, bounds.width(), bounds.height());
        (!rect.is_empty()).then_some(rect)
    }

    fn with_scaler<R>(&self, size: f32, f: impl FnOnce(&mut swash::scale::Scaler<'_>) -> R) -> R {
        SCALING.with_borrow_mut(|context| {
            let builder = context.builder(self.as_ref()).size(usable(size));
            // Always, because the context remembers those of the font before.
            f(&mut builder.normalized_coords(&self.0.coords).build())
        })
    }
}

/// Zero means "do not scale" to swash, and other odd sizes would not end well either.
fn usable(size: f32) -> f32 {
    if size.is_nan() { 0.001 } else { size.clamp(0.001, 10_000.0) }
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Written by `scripts/make-font.py`, which lists the sizes of its glyphs.
    pub(crate) fn boxes() -> Font {
        Font::new(include_bytes!("../tests/boxes.ttf").to_vec()).unwrap()
    }

    #[test]
    fn metrics_are_those_in_the_file() {
        let metrics = boxes().metrics(20.0);
        for (actual, expected) in [
            (metrics.ascent, 16.0),
            (metrics.descent, 4.0),
            (metrics.line_height, 20.0),
            (metrics.cap_height, 14.0),
            (metrics.x_height, 10.0),
        ] {
            assert!((actual - expected).abs() < 1e-4, "{metrics:?}");
        }
    }

    #[test]
    fn widths_add_up_with_kerning() {
        let font = boxes();
        // At 10 pixels, a unit is a hundredth of a pixel.
        for (text, width) in [
            ("", 0.0),
            ("A", 10.0),
            ("VA", 16.0),
            // A and V are 2 closer together, T and o are 1.
            ("AV", 14.0),
            ("To", 10.0),
            ("T o", 14.0),
            ("AVAV", 28.0),
        ] {
            let actual = font.width(text, 10.0);
            assert!((actual - width).abs() < 1e-3, "{text}: {actual}");
        }
    }

    #[test]
    fn glyphs_cover_the_pixels_their_outline_says() {
        let font = boxes();
        let glyph = |c| font.as_ref().charmap().map(c);
        let g = font.rasterize(glyph('g'), 10.0, 0.0).unwrap();
        // From 2 below the baseline to 5 above it.
        assert_eq!((g.left, g.top, g.width, g.height), (0, 5, 5, 7));
        assert!(g.coverage.iter().all(|c| *c == 255));
        // From 0.5 to 1.5, so half of two pixels, or all of one when moved by a half.
        let i = font.rasterize(glyph('i'), 10.0, 0.0).unwrap();
        assert_eq!((i.left, i.top, i.width, i.height), (0, 7, 2, 7));
        assert!(i.coverage.iter().all(|c| c.abs_diff(128) <= 1), "{:?}", i.coverage);
        let i = font.rasterize(glyph('i'), 10.0, 0.5).unwrap();
        assert_eq!((i.left, i.width), (1, 1));
        assert!(i.coverage.iter().all(|c| *c == 255));
        assert_eq!(font.rasterize(glyph(' '), 10.0, 0.0), None);
        let bounds = font.glyph_bounds(glyph('g'), 10.0).unwrap();
        assert_eq!(bounds, Rect::new(0.0, -5.0, 5.0, 7.0));
    }

    #[test]
    fn other_files_are_refused() {
        assert_eq!(Font::new(b"wOF2".to_vec()).unwrap_err(), FontError::Format);
        assert_eq!(Font::new(Vec::new()).unwrap_err(), FontError::Format);
        let data = include_bytes!("../tests/boxes.ttf").to_vec();
        assert_eq!(Font::from_collection(data, 1).unwrap_err(), FontError::Index(1));
    }

    #[test]
    fn damaged_files_cause_no_panic() {
        let original = include_bytes!("../tests/boxes.ttf");
        // A simple generator of numbers, so that failures can be repeated.
        let mut state = 1u32;
        let mut random = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % below
        };
        for round in 0..5000 {
            let mut data = original.to_vec();
            for _ in 0..1 + round % 4 {
                let at = random(data.len());
                data[at] = random(256) as u8;
            }
            if round % 5 == 0 {
                data.truncate(random(original.len()));
            }
            let Ok(font) = Font::new(data) else { continue };
            font.metrics(12.0);
            font.width("AVTo gi…?", 12.0);
            for glyph in 0..12 {
                font.glyph_bounds(glyph, 1.0);
                font.rasterize(glyph, 1.0, 0.25);
            }
        }
    }

    #[test]
    fn odd_sizes_cause_no_panic() {
        let font = boxes();
        for size in [0.0, -1.0, f32::NAN, 1e-9] {
            assert!(font.width("AV", size) < 0.1);
            font.rasterize(3, size, 0.0);
        }
    }

    #[test]
    fn variations_change_only_their_own_font() {
        let (font, bold) = (boxes(), boxes().variation("wght", 800.0));
        let half = font.variation("wght", 600.0);
        let o = font.as_ref().charmap().map('o');
        // In turns, because glyphs are drawn in any order. "o" gets a fifth wider.
        for _ in 0..2 {
            for (font, width) in [(&font, 10.0), (&bold, 12.0), (&half, 11.0)] {
                assert_eq!(font.glyph_bounds(o, 20.0).unwrap().width, width);
                assert_eq!(font.rasterize(o, 20.0, 0.0).unwrap().width, width as u32);
            }
        }
    }

    #[test]
    fn unknown_axes_change_nothing_but_the_identity() {
        let (font, bold) = (boxes(), boxes().variation("wdth", 70.0));
        assert_eq!(font.width("AV", 10.0), bold.width("AV", 10.0));
        assert_ne!(font, bold);
        assert_eq!(font, font.clone());
    }
}
