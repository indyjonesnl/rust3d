use rust3d_core::{Color, Texture};

use crate::LivePicture;

/// A colour and how opaque it is. Made from a colour, a hex code, or either with an opacity:
/// `0x2255aa` or `(0x000000, 0.4)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// The colour.
    pub color: Color,
    /// From 0, invisible, to 1.
    pub opacity: f32,
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self { color, opacity: 1.0 }
    }
}

impl From<u32> for Paint {
    fn from(rgb: u32) -> Self {
        Color::hex(rgb).into()
    }
}

impl<C: Into<Color>> From<(C, f32)> for Paint {
    fn from((color, opacity): (C, f32)) -> Self {
        Self { color: color.into(), opacity }
    }
}

/// How a rectangle or circle looks.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Shape {
    /// What it is filled with.
    pub fill: Paint,
    /// Radius of the corners: top left, top right, bottom right, bottom left. At most half of
    /// the shorter side is used.
    pub radii: [f32; 4],
    /// A line along the inside of the edge, which replaces the fill there.
    pub border: Option<Border>,
    /// A shadow behind it.
    pub shadow: Option<Shadow>,
}

/// The line around a [`Shape`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// Width in pixels.
    pub width: f32,
    /// Its colour.
    pub paint: Paint,
}

impl Shape {
    /// A shape with square corners, no border and no shadow.
    pub fn new(fill: impl Into<Paint>) -> Self {
        Self { fill: fill.into(), radii: [0.0; 4], border: None, shadow: None }
    }

    /// Rounds all corners.
    pub fn radius(self, radius: f32) -> Self {
        self.radii([radius; 4])
    }

    /// Rounds each corner: top left, top right, bottom right, bottom left.
    pub fn radii(mut self, radii: [f32; 4]) -> Self {
        self.radii = radii;
        self
    }

    /// Draws a line along the inside of the edge.
    pub fn border(mut self, width: f32, paint: impl Into<Paint>) -> Self {
        self.border = Some(Border { width, paint: paint.into() });
        self
    }

    /// Adds a shadow.
    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = Some(shadow);
        self
    }
}

/// A blurred copy of a [`Shape`] behind it. The numbers mean what they do in CSS. Where the
/// shape is transparent, the shadow does not show through it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Shadow {
    /// Its colour.
    pub paint: Paint,
    /// How far it is moved right and down.
    pub offset: [f32; 2],
    /// How soft the edge is: twice the standard deviation of the blur.
    pub blur: f32,
    /// How much larger than the shape it is, on every side.
    pub spread: f32,
}

impl Shadow {
    /// A shadow right behind the shape.
    pub fn new(paint: impl Into<Paint>, blur: f32) -> Self {
        Self { paint: paint.into(), offset: [0.0; 2], blur, spread: 0.0 }
    }

    /// Moves it.
    pub fn offset(mut self, right: f32, down: f32) -> Self {
        self.offset = [right, down];
        self
    }

    /// Makes it larger than the shape.
    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }
}

/// What a [`Picture`] shows.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PictureSource {
    /// An image.
    Texture(Texture),
    /// A scene that the renderer draws.
    Live(LivePicture),
}

/// An image to draw into a rectangle, which it fills. Made from a [`Texture`], or from a
/// [`LivePicture`] with a scene.
///
/// Keep the texture and clone it: copies share their pixels, also in graphics memory. Only
/// its pixels and filter matter here, not how it repeats.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Picture {
    /// Where the pixels come from.
    pub source: PictureSource,
    /// Multiplies the colours. White changes nothing, and gives white icons any colour.
    pub tint: Paint,
    /// Radius of the corners, as in [`Shape::radii`].
    pub radii: [f32; 4],
}

impl Picture {
    /// The image as it is.
    pub fn new(texture: impl Into<Texture>) -> Self {
        Self::from_source(PictureSource::Texture(texture.into()))
    }

    /// A scene, as it was last drawn.
    pub fn live(live: &LivePicture) -> Self {
        Self::from_source(PictureSource::Live(live.clone()))
    }

    fn from_source(source: PictureSource) -> Self {
        Self { source, tint: Color::WHITE.into(), radii: [0.0; 4] }
    }

    /// Multiplies the colours, and the opacity if there is one.
    pub fn tint(mut self, tint: impl Into<Paint>) -> Self {
        self.tint = tint.into();
        self
    }

    /// Sets how opaque it is.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.tint.opacity = opacity;
        self
    }

    /// Rounds all corners.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radii = [radius; 4];
        self
    }
}

impl From<LivePicture> for Picture {
    fn from(live: LivePicture) -> Self {
        Self::live(&live)
    }
}

impl From<&LivePicture> for Picture {
    fn from(live: &LivePicture) -> Self {
        Self::live(live)
    }
}

impl From<Texture> for Picture {
    fn from(texture: Texture) -> Self {
        Self::new(texture)
    }
}
