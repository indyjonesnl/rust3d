use std::sync::{Arc, Mutex, PoisonError};

/// A picture that a renderer draws a scene into, again whenever the program wants: a character
/// in a menu, or an object that turns.
///
/// Clones are the same picture. `Renderer::render_live` in `rust3d-render` draws it, and an
/// [`Overlay`](crate::Overlay) shows it like any other [`Picture`](crate::Picture). Before it
/// is drawn, nothing is seen.
///
/// ```
/// use rust3d_overlay::{LivePicture, Overlay, Rect};
///
/// let hero = LivePicture::new(200, 300);
/// let mut overlay = Overlay::new();
/// overlay.picture(Rect::new(40.0, 40.0, 200.0, 300.0), &hero);
/// // renderer.render_live(&hero, &scene, &camera)?;
/// // renderer.render_overlay(0x203040, &overlay)?;
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct LivePicture(Arc<LiveData>);

/// What clones of a [`LivePicture`] share.
#[derive(Debug)]
pub struct LiveData {
    size: Mutex<(u32, u32)>,
}

impl LivePicture {
    /// A picture of so many pixels. It is sharpest if it is shown at that size.
    pub fn new(width: u32, height: u32) -> Self {
        Self(Arc::new(LiveData { size: Mutex::new((width, height)) }))
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        *self.0.size.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the size, from the next time that it is drawn. Until then, what it shows is
    /// stretched.
    pub fn resize(&self, width: u32, height: u32) {
        *self.0.size.lock().unwrap_or_else(PoisonError::into_inner) = (width, height);
    }

    /// Renderers can cache by the identity of the allocation.
    pub fn data(&self) -> &Arc<LiveData> {
        &self.0
    }
}

impl PartialEq for LivePicture {
    /// Whether both are the same picture.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_are_the_same_picture() {
        let (a, b) = (LivePicture::new(8, 9), LivePicture::new(8, 9));
        let clone = a.clone();
        clone.resize(3, 4);
        assert_eq!((a.size(), b.size()), ((3, 4), (8, 9)));
        assert!(a == clone && a != b);
    }
}
