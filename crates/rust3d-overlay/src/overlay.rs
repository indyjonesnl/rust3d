use crate::{Font, Line, Paint, Picture, Rect, Shape, TextBlock};

/// Things to draw over a scene or on their own, from back to front, in pixels of the output
/// counted from the top left.
///
/// Make a new one for every frame, or [`clear`](Self::clear) and refill one: it is only a
/// list. Images and laid out text are shared, so keep those.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    items: Vec<Item>,
    /// Those in use, each within the one before.
    clips: Vec<Rect>,
    /// Those in use, each multiplied by the one before.
    opacities: Vec<f32>,
}

/// Something in an [`Overlay`].
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Its place. For text, that of the whole block.
    pub rect: Rect,
    /// Nothing outside this is visible.
    pub clip: Option<Rect>,
    /// Multiplies every other opacity.
    pub opacity: f32,
    /// What it is.
    pub kind: ItemKind,
}

/// Kinds of [`Item`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ItemKind {
    /// A rectangle or circle.
    Shape(Shape),
    /// An image.
    Picture(Picture),
    /// Text, and its colour.
    Text(TextBlock, Paint),
}

impl Overlay {
    /// An empty overlay.
    pub fn new() -> Self {
        Self::default()
    }

    /// Removes everything, but keeps the memory.
    pub fn clear(&mut self) {
        self.items.clear();
        self.clips.clear();
        self.opacities.clear();
    }

    /// Draws a rectangle.
    pub fn shape(&mut self, rect: Rect, shape: Shape) {
        self.push(rect, ItemKind::Shape(shape));
    }

    /// Draws a circle around a point. The radii of the shape do not matter.
    pub fn circle(&mut self, x: f32, y: f32, radius: f32, shape: Shape) {
        let rect = Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius);
        self.shape(rect, shape.radius(radius));
    }

    /// Draws an image that fills a rectangle. Pass a clone of a texture, or a [`Picture`],
    /// which can be tinted and more.
    pub fn picture(&mut self, rect: Rect, picture: impl Into<Picture>) {
        self.push(rect, ItemKind::Picture(picture.into()));
    }

    /// Draws text with its top left corner at a point.
    pub fn text(&mut self, text: &TextBlock, x: f32, y: f32, paint: impl Into<Paint>) {
        let rect = Rect::new(x, y, text.width(), text.height());
        self.push(rect, ItemKind::Text(text.clone(), paint.into()));
    }

    fn push(&mut self, rect: Rect, kind: ItemKind) {
        let opacity = self.opacities.last().copied().unwrap_or(1.0);
        self.items.push(Item { rect, clip: self.clips.last().copied(), opacity, kind });
    }

    /// From here on, hides everything outside a rectangle, and outside those still in use.
    pub fn push_clip(&mut self, rect: Rect) {
        let rect = self.clips.last().map_or(rect, |outer| outer.intersection(rect));
        self.clips.push(rect);
    }

    /// Ends the effect of the latest [`push_clip`](Self::push_clip).
    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    /// From here on, makes everything more transparent, on top of those still in use.
    ///
    /// This applies to each item by itself, so what is behind a button shows through it while
    /// both fade.
    pub fn push_opacity(&mut self, opacity: f32) {
        let outer = self.opacities.last().copied().unwrap_or(1.0);
        self.opacities.push(outer * opacity.clamp(0.0, 1.0));
    }

    /// Ends the effect of the latest [`push_opacity`](Self::push_opacity).
    pub fn pop_opacity(&mut self) {
        self.opacities.pop();
    }

    /// Everything to draw, from back to front.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every line of text, for tests that check sizes and places.
    pub fn text_runs(&self) -> impl Iterator<Item = TextRun<'_>> {
        self.items.iter().flat_map(Item::text_runs)
    }
}

impl Item {
    /// The lines, if this is text.
    pub fn text_runs(&self) -> impl Iterator<Item = TextRun<'_>> {
        let text = match &self.kind {
            ItemKind::Text(block, paint) => Some((block, *paint)),
            _ => None,
        };
        text.into_iter().flat_map(move |(block, paint)| {
            block.lines().iter().map(move |line| TextRun { item: self, block, line, paint })
        })
    }
}

/// A line of text in an [`Overlay`], as it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct TextRun<'a> {
    item: &'a Item,
    block: &'a TextBlock,
    line: &'a Line,
    /// Its colour, without the opacity of groups.
    pub paint: Paint,
}

impl<'a> TextRun<'a> {
    /// The characters shown.
    pub fn text(&self) -> &'a str {
        &self.line.text
    }

    /// The line within its block.
    pub fn line(&self) -> &'a Line {
        self.line
    }

    /// The font.
    pub fn font(&self) -> &'a Font {
        self.block.font()
    }

    /// Size of the em in pixels.
    pub fn size(&self) -> f32 {
        self.block.size()
    }

    /// The point on the baseline where the text starts. The baseline is between two rows of
    /// pixels, so that letters stand on a sharp edge.
    pub fn origin(&self) -> (f32, f32) {
        (self.item.rect.x + self.line.x, (self.item.rect.y + self.line.baseline).round())
    }

    /// The box around the text: as wide as the line, and from the font's highest ascender to
    /// its lowest descender, whichever letters are in it.
    pub fn bounds(&self) -> Rect {
        let metrics = self.font().metrics(self.size());
        let (x, y) = self.origin();
        Rect::new(x, y - metrics.ascent, self.line.width, metrics.ascent + metrics.descent)
    }

    /// The box around what these letters cover, or `None` if there are only spaces. Follows
    /// all outlines, so this is for tests rather than for every frame.
    pub fn ink(&self) -> Option<Rect> {
        let (x, y) = self.origin();
        let glyphs = self.line.glyphs.iter().filter_map(|glyph| {
            let rect = self.font().glyph_bounds(glyph.id, self.size())?;
            Some(Rect { x: rect.x + x + glyph.x, y: rect.y + y - glyph.y, ..rect })
        });
        glyphs.reduce(Rect::union)
    }

    /// Nothing outside this is visible.
    pub fn clip(&self) -> Option<Rect> {
        self.item.clip
    }

    /// How opaque it is, all things considered.
    pub fn opacity(&self) -> f32 {
        self.item.opacity * self.paint.opacity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Text, font::tests::boxes};

    #[test]
    fn clips_and_opacities_nest() {
        let mut overlay = Overlay::new();
        let rect = Rect::new(0.0, 0.0, 4.0, 4.0);
        overlay.shape(rect, Shape::new(0xffffff));
        overlay.push_clip(Rect::new(10.0, 10.0, 20.0, 20.0));
        overlay.push_opacity(0.5);
        overlay.push_clip(Rect::new(0.0, 0.0, 15.0, 100.0));
        overlay.push_opacity(0.5);
        overlay.shape(rect, Shape::new(0xffffff));
        overlay.pop_clip();
        overlay.pop_opacity();
        overlay.shape(rect, Shape::new(0xffffff));
        overlay.pop_clip();
        overlay.pop_opacity();
        // One too many does no harm.
        overlay.pop_clip();
        overlay.shape(rect, Shape::new(0xffffff));
        let seen: Vec<_> = overlay.items().iter().map(|item| (item.clip, item.opacity)).collect();
        let outer = Rect::new(10.0, 10.0, 20.0, 20.0);
        let inner = Rect::new(10.0, 10.0, 5.0, 20.0);
        assert_eq!(seen, [(None, 1.0), (Some(inner), 0.25), (Some(outer), 0.5), (None, 1.0)]);
    }

    #[test]
    fn a_circle_is_a_very_round_rectangle() {
        let mut overlay = Overlay::new();
        overlay.circle(10.0, 20.0, 5.0, Shape::new(0xffffff));
        assert_eq!(overlay.items()[0].rect, Rect::new(5.0, 15.0, 10.0, 10.0));
        assert_eq!(overlay.items()[0].kind, ItemKind::Shape(Shape::new(0xffffff).radius(5.0)));
    }

    #[test]
    fn runs_tell_how_large_text_is() {
        let mut overlay = Overlay::new();
        overlay.shape(Rect::default(), Shape::new(0));
        // Ascent 8 and descent 2, per 10 pixels.
        let block = Text::new(&boxes(), 20.0, "gi\n ").layout();
        overlay.text(&block, 100.0, 50.3, 0xffffff);
        let runs: Vec<_> = overlay.text_runs().collect();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text(), "gi");
        // The baseline is at 66.3, so at 66.
        assert_eq!(runs[0].origin(), (100.0, 66.0));
        assert_eq!(runs[0].bounds(), Rect::new(100.0, 50.0, 16.0, 20.0));
        // g reaches 4 below the baseline and i 14 above it, from 1 to 3 after g's 12.
        assert_eq!(runs[0].ink(), Some(Rect::new(100.0, 52.0, 15.0, 18.0)));
        assert_eq!(runs[1].ink(), None);
    }
}
