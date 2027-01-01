/// A rectangle in pixels, with X to the right and Y down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left side.
    pub x: f32,
    /// Top side.
    pub y: f32,
    /// Distance to the right side.
    pub width: f32,
    /// Distance to the bottom side.
    pub height: f32,
}

impl Rect {
    /// A rectangle from its top left corner and its size.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    /// Right side.
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    /// Bottom side.
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    /// The point in the middle.
    pub fn center(self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Whether nothing fits in it. Also true if its size is not a number.
    pub fn is_empty(self) -> bool {
        self.width.is_nan() || self.height.is_nan() || self.width <= 0.0 || self.height <= 0.0
    }

    /// Whether a point is inside. Of two rectangles that touch, only one contains a point.
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// What two rectangles share. Empty if that is nothing.
    #[must_use]
    pub fn intersection(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Self::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// The smallest rectangle around both.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self::new(x, y, right - x, bottom - y)
    }

    /// With every side moved outwards, or inwards if `by` is negative.
    #[must_use]
    pub fn grown(self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.width + 2.0 * by, self.height + 2.0 * by)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersections_of_distant_rectangles_are_empty() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(a.intersection(Rect::new(5.0, 2.0, 10.0, 3.0)), Rect::new(5.0, 2.0, 5.0, 3.0));
        assert!(a.intersection(Rect::new(20.0, 0.0, 5.0, 5.0)).is_empty());
        assert!(a.intersection(Rect::new(10.0, 0.0, 5.0, 5.0)).is_empty());
    }

    #[test]
    fn touching_rectangles_share_no_point() {
        let (a, b) = (Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(10.0, 0.0, 10.0, 10.0));
        assert!(!a.contains(10.0, 5.0) && b.contains(10.0, 5.0) && a.contains(0.0, 0.0));
    }
}
