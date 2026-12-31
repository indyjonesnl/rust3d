//! What to draw over a [`rust3d_core`] scene, or instead of one: menus, labels, icons.
//!
//! An [`Overlay`] is a list of rounded rectangles, circles, images and text, in pixels from
//! the top left. It is plain data, and text is measured here too, so layouts can be tested
//! without a GPU. `rust3d-render` draws it.
//!
//! ```
//! use rust3d_overlay::{Font, Overlay, Rect, Shadow, Shape, Text};
//!
//! # let bytes = include_bytes!("../tests/boxes.ttf").to_vec();
//! let font = Font::new(bytes)?;
//! let label = Text::new(&font, 32.0, "Too").layout();
//!
//! let mut overlay = Overlay::new();
//! let button = Rect::new(40.0, 40.0, 200.0, 64.0);
//! let shadow = Shadow::new((0x000000, 0.4), 12.0).offset(0.0, 4.0);
//! overlay.shape(button, Shape::new(0x2255aa).radius(16.0).shadow(shadow));
//! let (x, y) = button.center();
//! overlay.text(&label, x - label.width() / 2.0, y - label.height() / 2.0, 0xffffff);
//!
//! assert!(overlay.text_runs().all(|run| run.bounds().height >= 24.0));
//! # Ok::<(), rust3d_overlay::FontError>(())
//! ```

mod font;
mod live;
mod overlay;
mod rect;
mod style;
mod text;

pub use font::{Font, FontError, FontMetrics, GlyphImage};
pub use live::{LiveData, LivePicture};
pub use overlay::{Item, ItemKind, Overlay, TextRun};
pub use rect::Rect;
pub use style::{Border, Paint, Picture, PictureSource, Shadow, Shape};
pub use text::{Align, Glyph, Line, Text, TextBlock};
