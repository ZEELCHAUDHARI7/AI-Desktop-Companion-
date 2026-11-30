//! A small anti-aliased vector rasterizer: ellipses, capsules, arcs and rounded boxes under
//! affine transforms. Used by the art baker to draw characters; not used at runtime.

use crate::sprite::{Bitmap, Rgba};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl V2 {
    fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
    fn dot(self, o: V2) -> f32 {
        self.x * o.x + self.y * o.y
    }
}

/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f` (y points down, positive angles turn clockwise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f32, y: f32) -> Affine {
        Affine {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub fn rotate(radians: f32) -> Affine {
        let (s, c) = radians.sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn scale(sx: f32, sy: f32) -> Affine {
        Affine {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }

    /// `self` applied after `inner`: `(self · inner)(p) = self(inner(p))`.
    pub fn then(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    /// Rotation and scale around a pivot point.
    pub fn about(pivot: V2, rotation: f32, sx: f32, sy: f32) -> Affine {
        Affine::translate(pivot.x, pivot.y)
            .then(Affine::rotate(rotation))
            .then(Affine::scale(sx, sy))
            .then(Affine::translate(-pivot.x, -pivot.y))
    }

    pub fn apply(&self, p: V2) -> V2 {
        v2(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    fn inverse(&self) -> Affine {
        let det = self.a * self.d - self.b * self.c;
        let inv = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
        let (a, b, c, d) = (self.d * inv, -self.b * inv, -self.c * inv, self.a * inv);
        Affine {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        }
    }

    /// Average linear scale (for converting local distances to pixels).
    fn linear_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Ellipse {
        c: V2,
        r: V2,
    },
    /// A line segment with round ends.
    Capsule {
        a: V2,
        b: V2,
        r: f32,
    },
    /// A stroked circular arc from `start` to `end` radians (clockwise, 0 = +x).
    Arc {
        c: V2,
        r: f32,
        start: f32,
        end: f32,
        width: f32,
    },
    /// Box centred on `c` with half-size `half` and corner radius `r`.
    RoundBox {
        c: V2,
        half: V2,
        r: f32,
    },
}

impl Shape {
    /// Signed distance in local units (negative inside).
    fn distance(&self, p: V2) -> f32 {
        match *self {
            Shape::Ellipse { c, r } => {
                let q = p.sub(c);
                let k = ((q.x / r.x).powi(2) + (q.y / r.y).powi(2)).sqrt();
                if k < 1e-6 {
                    return -r.x.min(r.y);
                }
                let g = v2(q.x / (r.x * r.x * k), q.y / (r.y * r.y * k));
                (k - 1.0) / g.len().max(1e-6)
            }
            Shape::Capsule { a, b, r } => {
                let pa = p.sub(a);
                let ba = b.sub(a);
                let h = (pa.dot(ba) / ba.dot(ba).max(1e-6)).clamp(0.0, 1.0);
                v2(pa.x - ba.x * h, pa.y - ba.y * h).len() - r
            }
            Shape::Arc {
                c,
                r,
                start,
                end,
                width,
            } => {
                let q = p.sub(c);
                let angle = q.y.atan2(q.x);
                let span = (end - start).rem_euclid(std::f32::consts::TAU);
                let rel = (angle - start).rem_euclid(std::f32::consts::TAU);
                if rel <= span {
                    (q.len() - r).abs() - width / 2.0
                } else {
                    let tip = |t: f32| v2(c.x + r * t.cos(), c.y + r * t.sin());
                    p.sub(tip(start)).len().min(p.sub(tip(end)).len()) - width / 2.0
                }
            }
            Shape::RoundBox { c, half, r } => {
                let q = v2(
                    (p.x - c.x).abs() - half.x + r,
                    (p.y - c.y).abs() - half.y + r,
                );
                v2(q.x.max(0.0), q.y.max(0.0)).len() + q.x.max(q.y).min(0.0) - r
            }
        }
    }

    /// Local-space bounding box (min, max).
    fn bounds(&self) -> (V2, V2) {
        match *self {
            Shape::Ellipse { c, r } => (v2(c.x - r.x, c.y - r.y), v2(c.x + r.x, c.y + r.y)),
            Shape::Capsule { a, b, r } => (
                v2(a.x.min(b.x) - r, a.y.min(b.y) - r),
                v2(a.x.max(b.x) + r, a.y.max(b.y) + r),
            ),
            Shape::Arc { c, r, width, .. } => {
                let e = r + width;
                (v2(c.x - e, c.y - e), v2(c.x + e, c.y + e))
            }
            Shape::RoundBox { c, half, .. } => (
                v2(c.x - half.x, c.y - half.y),
                v2(c.x + half.x, c.y + half.y),
            ),
        }
    }
}

/// One shape, where it goes, and its colour.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub shape: Shape,
    pub to_canvas: Affine,
    pub color: Rgba,
}

/// Draws `items` back to front into a `width`×`height` bitmap.
pub fn rasterize(items: &[Item], width: u32, height: u32) -> Bitmap {
    let mut out = Bitmap::new(width, height);
    for item in items {
        if item.color.a == 0 {
            continue;
        }
        let inv = item.to_canvas.inverse();
        let px_per_unit = item.to_canvas.linear_scale();
        let (lo, hi) = item.shape.bounds();
        let corners = [lo, v2(hi.x, lo.y), hi, v2(lo.x, hi.y)].map(|p| item.to_canvas.apply(p));
        let min_x = corners
            .iter()
            .map(|p| p.x)
            .fold(f32::INFINITY, f32::min)
            .floor() as i32
            - 1;
        let max_x = corners
            .iter()
            .map(|p| p.x)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil() as i32
            + 1;
        let min_y = corners
            .iter()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min)
            .floor() as i32
            - 1;
        let max_y = corners
            .iter()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil() as i32
            + 1;
        for y in min_y.max(0)..max_y.min(height as i32) {
            for x in min_x.max(0)..max_x.min(width as i32) {
                let local = inv.apply(v2(x as f32 + 0.5, y as f32 + 0.5));
                let d = item.shape.distance(local) * px_per_unit;
                let coverage = (0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    out.blend(x as u32, y as u32, item.color, coverage);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);

    fn item(shape: Shape, to_canvas: Affine) -> Item {
        Item {
            shape,
            to_canvas,
            color: RED,
        }
    }

    #[test]
    fn transforms_compose_in_the_right_order() {
        let t = Affine::translate(10.0, 0.0).then(Affine::scale(2.0, 2.0));
        let p = t.apply(v2(1.0, 1.0));
        assert!((p.x - 12.0).abs() < 1e-5 && (p.y - 2.0).abs() < 1e-5);
        let r = Affine::rotate(std::f32::consts::FRAC_PI_2).apply(v2(1.0, 0.0));
        assert!(
            r.x.abs() < 1e-5 && (r.y - 1.0).abs() < 1e-5,
            "positive angle turns clockwise on screen"
        );
        let inv = t.inverse().apply(p);
        assert!((inv.x - 1.0).abs() < 1e-5 && (inv.y - 1.0).abs() < 1e-5);
        let a = Affine::about(v2(5.0, 5.0), 1.0, 1.0, 1.0).apply(v2(5.0, 5.0));
        assert!(
            (a.x - 5.0).abs() < 1e-5 && (a.y - 5.0).abs() < 1e-5,
            "pivot stays put"
        );
    }

    #[test]
    fn shapes_cover_what_they_should() {
        let shapes = [
            Shape::Ellipse {
                c: v2(16.0, 16.0),
                r: v2(10.0, 6.0),
            },
            Shape::Capsule {
                a: v2(8.0, 16.0),
                b: v2(24.0, 16.0),
                r: 4.0,
            },
            Shape::RoundBox {
                c: v2(16.0, 16.0),
                half: v2(8.0, 5.0),
                r: 2.0,
            },
        ];
        for s in shapes {
            let b = rasterize(&[item(s, Affine::IDENTITY)], 32, 32);
            assert_eq!(b.alpha(16, 16), 255, "{s:?}");
            assert_eq!(b.alpha(16, 2), 0, "{s:?}");
            assert_eq!(b.alpha(1, 16), 0, "{s:?}");
            assert!(b.is_premultiplied());
        }
    }

    #[test]
    fn arcs_draw_only_their_sweep() {
        // Lower half of a circle (a smile): 0 → π clockwise.
        let smile = Shape::Arc {
            c: v2(16.0, 16.0),
            r: 8.0,
            start: 0.0,
            end: std::f32::consts::PI,
            width: 2.0,
        };
        let b = rasterize(&[item(smile, Affine::IDENTITY)], 32, 32);
        assert!(b.alpha(16, 24) > 200, "bottom of the arc is drawn");
        assert_eq!(b.alpha(16, 8), 0, "top is not");
        assert_eq!(b.alpha(16, 16), 0, "centre is not");
    }

    #[test]
    fn transformed_shapes_land_where_expected() {
        let dot = Shape::Ellipse {
            c: v2(0.0, 0.0),
            r: v2(3.0, 3.0),
        };
        let place = Affine::translate(20.0, 10.0).then(Affine::scale(2.0, 2.0));
        let b = rasterize(&[item(dot, place)], 32, 32);
        assert_eq!(b.alpha(20, 10), 255);
        assert!(b.alpha(25, 10) > 200, "radius scaled to 6 px");
        assert_eq!(b.alpha(28, 10), 0);
    }
}
