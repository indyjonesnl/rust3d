use std::sync::Arc;

use crate::{Font, font::Cluster};

/// Which side lines of text keep to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// The left side.
    #[default]
    Left,
    /// The middle.
    Center,
    /// The right side.
    Right,
}

/// Text to lay out. Written from left to right; Arabic, Hebrew and the like come out in the
/// wrong order.
///
/// ```
/// use rust3d_overlay::{Align, Font, Text};
///
/// # let bytes = include_bytes!("../tests/boxes.ttf").to_vec();
/// let font = Font::new(bytes)?;
/// let text = Text::new(&font, 24.0, "To go").wrap(300.0).align(Align::Center).max_lines(2);
/// let block = text.layout();
/// assert_eq!(block.lines().len(), 1);
/// # Ok::<(), rust3d_overlay::FontError>(())
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct Text {
    font: Font,
    size: f32,
    text: String,
    width: Option<f32>,
    align: Align,
    line_height: Option<f32>,
    max_lines: usize,
}

impl Text {
    /// Text in a font. The size is that of the em in pixels, as in CSS. Every line feed in
    /// the text starts a new line.
    pub fn new(font: &Font, size: f32, text: impl Into<String>) -> Self {
        Self {
            font: font.clone(),
            size,
            text: text.into(),
            width: None,
            align: Align::default(),
            line_height: None,
            max_lines: usize::MAX,
        }
    }

    /// Breaks lines that are wider than this, between words if possible.
    pub fn wrap(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets which side lines keep to: of the width given to [`wrap`](Self::wrap), or else of
    /// the widest line.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Sets the distance between lines, as a multiple of the size. Without this, the font
    /// decides.
    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = Some(line_height);
        self
    }

    /// Leaves out what does not fit on this many lines, and ends with "…" if that is
    /// anything. With [`wrap`](Self::wrap) and 1, shortens text to a width.
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = lines.max(1);
        self
    }

    /// Chooses the place of every glyph. Keep the result if the text stays the same: this is
    /// most of the work of showing it.
    pub fn layout(&self) -> TextBlock {
        let (font, size) = (&self.font, self.size);
        // Text must fit in the width that was measured for it, in spite of rounding.
        let limit = self.width.map_or(f32::INFINITY, |width| width + 0.01);
        let paragraphs: Vec<(&str, Vec<Cluster>)> = self
            .text
            .split('\n')
            .map(|text| text.strip_suffix('\r').unwrap_or(text))
            .map(|text| (text, font.shape(text, size)))
            .collect();
        let mut ranges = Vec::new();
        for (text, clusters) in &paragraphs {
            for (start, end) in break_lines(clusters, limit) {
                ranges.push((*text, &clusters[start..], end - start));
            }
        }
        let truncated = ranges.len() > self.max_lines;
        ranges.truncate(self.max_lines);

        let last = ranges.len() - 1;
        let shown = ranges.into_iter().enumerate().map(|(i, (text, clusters, length))| {
            if truncated && i == last {
                self.shortened(text, clusters, limit)
            } else {
                Line::new(text, trimmed(&clusters[..length]))
            }
        });
        let mut lines: Vec<Line> = shown.collect();

        let metrics = font.metrics(size);
        let line_height = self.line_height.map_or(metrics.line_height, |factor| factor * size);
        let width = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        let available = self.width.unwrap_or(width);
        // As in CSS, extra height is divided between above and below.
        let first = (line_height - metrics.ascent - metrics.descent) / 2.0 + metrics.ascent;
        for (i, line) in lines.iter_mut().enumerate() {
            line.baseline = first + i as f32 * line_height;
            line.x = match self.align {
                Align::Left => 0.0,
                Align::Center => (available - line.width) / 2.0,
                Align::Right => available - line.width,
            };
        }
        TextBlock(Arc::new(Block {
            font: font.clone(),
            size,
            width,
            height: line_height * lines.len() as f32,
            truncated,
            lines,
        }))
    }

    /// As much of the clusters as fits together with an ellipsis.
    fn shortened(&self, text: &str, clusters: &[Cluster], limit: f32) -> Line {
        let dots = if self.font.has('…') { "…" } else { "..." };
        let ellipsis = Line::new(dots, &self.font.shape(dots, self.size));
        let mut width = ellipsis.width;
        let fitting = clusters.iter().take_while(|cluster| {
            width += cluster.advance;
            width <= limit
        });
        let mut line = Line::new(text, trimmed(&clusters[..fitting.count()]));
        let start = line.width;
        line.glyphs.extend(ellipsis.glyphs.iter().map(|g| Glyph { x: g.x + start, ..*g }));
        line.width += ellipsis.width;
        line.text += dots;
        line
    }
}

/// Divides clusters into lines, as first and last plus one. There is always at least one.
fn break_lines(clusters: &[Cluster], limit: f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let (mut start, mut width, mut opportunity) = (0, 0.0, None);
    let mut i = 0;
    while let Some(cluster) = clusters.get(i) {
        if cluster.can_break && i > start {
            opportunity = Some(i);
        }
        // Spaces may stick out: they are not visible.
        if !cluster.is_space && i > start && width + cluster.advance > limit {
            // Within a word if it does not fit on a line of its own.
            let end = opportunity.take().unwrap_or(i);
            lines.push((start, end));
            (start, width, i) = (end, 0.0, end);
            continue;
        }
        width += cluster.advance;
        i += 1;
    }
    lines.push((start, clusters.len()));
    lines
}

/// Without spaces at the end.
fn trimmed(clusters: &[Cluster]) -> &[Cluster] {
    let end = clusters.iter().rposition(|cluster| !cluster.is_space).map_or(0, |last| last + 1);
    &clusters[..end]
}

/// Text with a place for every glyph, behind a cheap, shareable handle.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBlock(Arc<Block>);

#[derive(Debug, PartialEq)]
struct Block {
    font: Font,
    size: f32,
    width: f32,
    height: f32,
    truncated: bool,
    lines: Vec<Line>,
}

impl TextBlock {
    /// Width of the widest line.
    pub fn width(&self) -> f32 {
        self.0.width
    }

    /// Height of all lines, including the distance between them.
    pub fn height(&self) -> f32 {
        self.0.height
    }

    /// The lines from top to bottom. There is at least one, if an empty one.
    pub fn lines(&self) -> &[Line] {
        &self.0.lines
    }

    /// Whether something was left out because of [`Text::max_lines`].
    pub fn is_truncated(&self) -> bool {
        self.0.truncated
    }

    /// The font.
    pub fn font(&self) -> &Font {
        &self.0.font
    }

    /// Size of the em in pixels.
    pub fn size(&self) -> f32 {
        self.0.size
    }
}

/// A line of a [`TextBlock`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// The characters shown, with the ellipsis if there is one.
    pub text: String,
    /// Where it starts, from the left side of the block.
    pub x: f32,
    /// Where letters stand, from the top of the block.
    pub baseline: f32,
    /// Width, without spaces at the end.
    pub width: f32,
    /// What to draw.
    pub glyphs: Vec<Glyph>,
}

/// A picture of one or more letters, and its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// Number in the font.
    pub id: u16,
    /// From the start of the line.
    pub x: f32,
    /// Above the baseline.
    pub y: f32,
}

impl Line {
    fn new(text: &str, clusters: &[Cluster]) -> Self {
        let mut line = Self::default();
        for cluster in clusters {
            let glyphs = cluster.glyphs.iter();
            line.glyphs.extend(glyphs.map(|g| Glyph { id: g.id, x: line.width + g.x, y: g.y }));
            line.width += cluster.advance;
        }
        if let (Some(first), Some(last)) = (clusters.first(), clusters.last()) {
            line.text = text.get(first.start..last.end).unwrap_or_default().to_owned();
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::tests::boxes;

    // At 10 pixels: A is 10 wide, g and V are 6, o is 5, i is 2, a space 3, "…" 9, "-" 4.
    fn text(text: &str) -> Text {
        Text::new(&boxes(), 10.0, text)
    }

    fn lines(text: &Text) -> Vec<String> {
        text.layout().lines().iter().map(|line| line.text.clone()).collect()
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "got {actual}, expected {expected}");
    }

    #[test]
    fn words_go_to_the_next_line_when_they_do_not_fit() {
        // "oo oo" is 10 + 3 + 10 wide.
        assert_eq!(lines(&text("oo oo oo").wrap(23.0)), ["oo oo", "oo"]);
        assert_eq!(lines(&text("oo oo oo").wrap(22.9)), ["oo", "oo", "oo"]);
        assert_eq!(lines(&text("oo oo oo").wrap(100.0)), ["oo oo oo"]);
        assert_eq!(lines(&text("oo oo oo")), ["oo oo oo"]);
        // The width does not count the spaces around the break.
        let block = text("oo   oo").wrap(10.0).layout();
        assert_near(block.width(), 10.0);
        assert_eq!(block.lines().len(), 2);
    }

    #[test]
    fn text_fits_in_the_width_measured_for_it() {
        let font = boxes();
        for size in [7.3, 12.1, 33.3, 199.9] {
            let measured = font.width("AV To go i AV", size);
            let block = Text::new(&font, size, "AV To go i AV").wrap(measured).layout();
            assert_eq!(block.lines().len(), 1, "{size}");
        }
    }

    #[test]
    fn long_words_break_anywhere_and_hyphens_invite_it() {
        assert_eq!(lines(&text("ooooo").wrap(11.0)), ["oo", "oo", "o"]);
        assert_eq!(lines(&text("oo-oo").wrap(15.0)), ["oo-", "oo"]);
        // Every glyph gets a line if none fits.
        assert_eq!(lines(&text("AA").wrap(1.0)), ["A", "A"]);
    }

    #[test]
    fn newlines_always_break() {
        assert_eq!(lines(&text("oo\n\no\r\ni")), ["oo", "", "o", "i"]);
        let empty = text("").layout();
        assert_eq!((empty.lines().len(), empty.width()), (1, 0.0));
        assert_near(empty.height(), 10.0);
    }

    #[test]
    fn lines_keep_to_their_side() {
        let xs = |text: Text| -> Vec<f32> { text.layout().lines().iter().map(|l| l.x).collect() };
        let two = || text("oooo oo").wrap(24.0);
        assert_eq!(xs(two()), [0.0, 0.0]);
        // Lines of 20 and 10 in 24.
        assert_eq!(xs(two().align(Align::Center)), [2.0, 7.0]);
        assert_eq!(xs(two().align(Align::Right)), [4.0, 14.0]);
        // Without a width, relative to the widest.
        assert_eq!(xs(text("oooo\noo").align(Align::Right)), [0.0, 10.0]);
    }

    #[test]
    fn baselines_follow_the_line_height() {
        // Ascent 8 and descent 2. With 5 more, half of that is above.
        for (text, expected) in
            [(text("o\no"), [8.0, 18.0]), (text("o\no").line_height(1.5), [10.5, 25.5])]
        {
            let block = text.layout();
            assert_near(block.height(), 2.0 * (expected[1] - expected[0]));
            for (line, expected) in block.lines().iter().zip(expected) {
                assert_near(line.baseline, expected);
            }
        }
    }

    #[test]
    fn what_does_not_fit_becomes_an_ellipsis() {
        // 5 + 5 + 9 fits in 19, but one more does not.
        let block = text("ooooo").wrap(19.0).max_lines(1).layout();
        assert_eq!(block.lines()[0].text, "oo…");
        assert!(block.is_truncated());
        assert_near(block.width(), 19.0);
        assert_near(block.lines()[0].glyphs.last().unwrap().x, 10.0);
        // No space before it.
        assert_eq!(lines(&text("oo oooo").wrap(23.0).max_lines(1)), ["oo…"]);
        // The second line has room for 5 + 5 + 9, but not for 3 + 5 more.
        assert_eq!(lines(&text("oo oo oo oo oo").wrap(24.0).max_lines(2)), ["oo oo", "oo…"]);
        // It also shows that whole lines are missing, even where it does not fit itself.
        assert_eq!(lines(&text("oo\noo").max_lines(1)), ["oo…"]);
        assert_eq!(lines(&text("oo").wrap(3.0).max_lines(1)), ["…"]);
        let all = text("oo").wrap(10.0).max_lines(1).layout();
        assert!(!all.is_truncated());
        assert_eq!(all.lines()[0].text, "oo");
    }

    #[test]
    fn kerning_moves_glyphs() {
        let block = text("AV").layout();
        let xs: Vec<f32> = block.lines()[0].glyphs.iter().map(|glyph| glyph.x).collect();
        assert_eq!(xs, [0.0, 8.0]);
    }
}
