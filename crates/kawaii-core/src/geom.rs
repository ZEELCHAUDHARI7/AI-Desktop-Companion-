//! Integer screen geometry in virtual-desktop physical pixels.

/// A point in virtual-desktop physical pixels. Coordinates can be negative
/// (monitors to the left of or above the primary monitor).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Axis-aligned rectangle. `right` and `bottom` are exclusive, matching Win32 `RECT`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn from_origin_size(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self::new(x, y, x + width, y + height)
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub const fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub const fn contains(&self, p: Point) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }

    /// Smallest rectangle containing both.
    pub fn union(&self, other: &Rect) -> Rect {
        Rect::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    /// Overlapping area, if any.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let r = Rect::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        (!r.is_empty()).then_some(r)
    }

    /// Squared distance from `p` to the nearest pixel of this rectangle (0 when inside).
    pub fn distance_sq(&self, p: Point) -> i64 {
        let dx = axis_gap(p.x, self.left, self.right);
        let dy = axis_gap(p.y, self.top, self.bottom);
        dx * dx + dy * dy
    }

    pub const fn horizontal_span(&self) -> Span {
        Span::new(self.left, self.right)
    }

    pub const fn vertical_span(&self) -> Span {
        Span::new(self.top, self.bottom)
    }
}

fn axis_gap(v: i32, start: i32, end: i32) -> i64 {
    if v < start {
        (start - v) as i64
    } else if v >= end {
        (v - (end - 1)) as i64
    } else {
        0
    }
}

/// Half-open integer interval `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: i32,
    pub end: i32,
}

impl Span {
    pub const fn new(start: i32, end: i32) -> Self {
        Self { start, end }
    }

    pub const fn len(&self) -> i32 {
        self.end - self.start
    }

    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    pub fn intersect(&self, other: &Span) -> Option<Span> {
        let s = Span::new(self.start.max(other.start), self.end.min(other.end));
        (!s.is_empty()).then_some(s)
    }
}

/// Removes every `cut` from `base` and returns the remaining pieces in ascending order.
pub fn subtract_spans(base: Span, cuts: &[Span]) -> Vec<Span> {
    let mut pieces = if base.is_empty() {
        Vec::new()
    } else {
        vec![base]
    };
    for cut in cuts {
        let mut next = Vec::with_capacity(pieces.len() + 1);
        for piece in pieces {
            match piece.intersect(cut) {
                None => next.push(piece),
                Some(hit) => {
                    if piece.start < hit.start {
                        next.push(Span::new(piece.start, hit.start));
                    }
                    if hit.end < piece.end {
                        next.push(Span::new(hit.end, piece.end));
                    }
                }
            }
        }
        pieces = next;
    }
    pieces.sort_by_key(|s| s.start);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_uses_exclusive_edges() {
        let r = Rect::new(0, 0, 10, 10);
        assert!(r.contains(Point::new(0, 0)));
        assert!(r.contains(Point::new(9, 9)));
        assert!(!r.contains(Point::new(10, 5)));
        assert!(!r.contains(Point::new(5, 10)));
    }

    #[test]
    fn distance_is_zero_inside_and_grows_outside() {
        let r = Rect::new(0, 0, 10, 10);
        assert_eq!(r.distance_sq(Point::new(5, 5)), 0);
        assert_eq!(r.distance_sq(Point::new(12, 5)), 9); // nearest pixel column is 9
        assert_eq!(r.distance_sq(Point::new(-3, -4)), 25);
    }

    #[test]
    fn subtracting_spans_leaves_the_gaps() {
        let base = Span::new(0, 100);
        assert_eq!(subtract_spans(base, &[]), vec![base]);
        assert_eq!(
            subtract_spans(base, &[Span::new(20, 30), Span::new(60, 200)]),
            vec![Span::new(0, 20), Span::new(30, 60)]
        );
        assert!(subtract_spans(base, &[Span::new(-5, 105)]).is_empty());
        assert_eq!(
            subtract_spans(base, &[Span::new(100, 120)]),
            vec![base],
            "touching is not overlapping"
        );
    }

    #[test]
    fn rect_intersection_and_union() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 20, 20);
        assert_eq!(a.intersect(&b), Some(Rect::new(5, 5, 10, 10)));
        assert_eq!(a.intersect(&Rect::new(10, 0, 20, 10)), None);
        assert_eq!(a.union(&b), Rect::new(0, 0, 20, 20));
    }
}
