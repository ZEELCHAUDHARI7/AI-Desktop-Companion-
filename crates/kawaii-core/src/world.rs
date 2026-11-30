//! The physical world creatures move in: floors, ceilings and walls derived from the monitor
//! layout (and, from Phase 4, from app windows). Coordinates are physical pixels as `f32`.

use crate::geom::Point;
use crate::monitors::{Monitor, MonitorMap, SurfaceKind, BASE_DPI};

/// Horizontal segment `[x0, x1)` at height `y`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HSeg {
    pub y: f32,
    pub x0: f32,
    pub x1: f32,
}

/// Vertical segment `[y0, y1)` at `x`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VSeg {
    pub x: f32,
    pub y0: f32,
    pub y1: f32,
}

/// Distance within which a foot counts as standing on a floor.
const ON_FLOOR: f32 = 0.5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    floors: Vec<HSeg>,
    ceilings: Vec<HSeg>,
    /// Block movement to the left (the creature's left edge stays ≥ x).
    walls_left: Vec<VSeg>,
    /// Block movement to the right (the creature's right edge stays ≤ x).
    walls_right: Vec<VSeg>,
    monitors: Vec<Monitor>,
}

impl World {
    pub fn from_monitors(map: &MonitorMap) -> World {
        let mut w = World {
            monitors: map.monitors().to_vec(),
            ..World::default()
        };
        for s in map.surfaces() {
            let (a, b) = (s.span.start as f32, s.span.end as f32);
            let at = s.at as f32;
            match s.kind {
                SurfaceKind::Floor => w.floors.push(HSeg {
                    y: at,
                    x0: a,
                    x1: b,
                }),
                SurfaceKind::Ceiling => w.ceilings.push(HSeg {
                    y: at,
                    x0: a,
                    x1: b,
                }),
                SurfaceKind::WallLeft => w.walls_left.push(VSeg {
                    x: at,
                    y0: a,
                    y1: b,
                }),
                SurfaceKind::WallRight => w.walls_right.push(VSeg {
                    x: at,
                    y0: a,
                    y1: b,
                }),
                SurfaceKind::Passage => {}
            }
        }
        w
    }

    pub fn is_empty(&self) -> bool {
        self.monitors.is_empty()
    }

    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    fn monitor_for(&self, p: (f32, f32)) -> Option<&Monitor> {
        let pt = Point::new(p.0.floor() as i32, p.1.round() as i32);
        self.monitors
            .iter()
            .find(|m| m.holds_foot(pt))
            .or_else(|| self.monitors.iter().min_by_key(|m| m.work.distance_sq(pt)))
    }

    /// DPI of the monitor a creature with its feet at `p` is on.
    pub fn dpi_at(&self, p: (f32, f32)) -> u32 {
        self.monitor_for(p).map_or(BASE_DPI, |m| m.dpi)
    }

    /// Monitor number a creature with its feet at `p` is on.
    pub fn monitor_number_at(&self, p: (f32, f32)) -> Option<usize> {
        self.monitor_for(p).map(|m| m.number)
    }

    /// Highest floor at `x` that a foot moving down from `y0` to `y1` reaches.
    pub fn floor_crossed(&self, x: f32, y0: f32, y1: f32) -> Option<f32> {
        self.floors
            .iter()
            .filter(|f| x >= f.x0 && x < f.x1 && f.y >= y0 - ON_FLOOR && f.y <= y1)
            .map(|f| f.y)
            .reduce(f32::min)
    }

    /// Lowest ceiling at `x` that a head moving up from `top0` to `top1` reaches.
    pub fn ceiling_crossed(&self, x: f32, top0: f32, top1: f32) -> Option<f32> {
        self.ceilings
            .iter()
            .filter(|c| x >= c.x0 && x < c.x1 && c.y <= top0 && c.y > top1)
            .map(|c| c.y)
            .reduce(f32::max)
    }

    /// First wall hit by a right edge moving from `x0` to `x1` (> `x0`) with the body spanning
    /// `[top, bottom)` vertically.
    pub fn wall_right_crossed(&self, x0: f32, x1: f32, top: f32, bottom: f32) -> Option<f32> {
        self.walls_right
            .iter()
            .filter(|w| w.x >= x0 && w.x < x1 && w.y0 < bottom && w.y1 > top)
            .map(|w| w.x)
            .reduce(f32::min)
    }

    /// First wall hit by a left edge moving from `x0` to `x1` (< `x0`).
    pub fn wall_left_crossed(&self, x0: f32, x1: f32, top: f32, bottom: f32) -> Option<f32> {
        self.walls_left
            .iter()
            .filter(|w| w.x <= x0 && w.x > x1 && w.y0 < bottom && w.y1 > top)
            .map(|w| w.x)
            .reduce(f32::max)
    }

    /// If a body centred at `x` (half-width `half`, spanning `[top, bottom)`) overlaps a wall on
    /// the side it is facing away from, returns the corrected `x` that just clears it.
    pub fn push_out_of_walls(&self, x: f32, top: f32, bottom: f32, half: f32) -> Option<f32> {
        let mut fixed = None;
        for w in self
            .walls_left
            .iter()
            .filter(|w| w.y0 < bottom && w.y1 > top)
        {
            if x >= w.x && x - half < w.x {
                fixed = Some(w.x + half + 0.5);
            }
        }
        for w in self
            .walls_right
            .iter()
            .filter(|w| w.y0 < bottom && w.y1 > top)
        {
            let cx = fixed.unwrap_or(x);
            if cx <= w.x && cx + half > w.x {
                fixed = Some(w.x - half - 0.5);
            }
        }
        fixed
    }

    /// The continuous stretch of floor at height `y` that contains `x`, merging floors that meet
    /// across monitor edges.
    pub fn floor_span(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let mut level: Vec<&HSeg> = self
            .floors
            .iter()
            .filter(|f| (f.y - y).abs() <= ON_FLOOR)
            .collect();
        level.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for f in level {
            match spans.last_mut() {
                Some(last) if f.x0 <= last.1 + 0.5 => last.1 = last.1.max(f.x1),
                _ => spans.push((f.x0, f.x1)),
            }
        }
        spans.into_iter().find(|&(a, b)| x >= a && x < b)
    }

    /// True when a foot at `(x, y)` rests on a floor.
    pub fn supports(&self, x: f32, y: f32) -> bool {
        self.floors
            .iter()
            .any(|f| (f.y - y).abs() <= ON_FLOOR && x >= f.x0 && x < f.x1)
    }

    /// False once something has left the screens for good (e.g. fell through a gap between monitors).
    pub fn in_play(&self, p: (f32, f32), margin: f32) -> bool {
        if !(p.0.is_finite() && p.1.is_finite()) {
            return false;
        }
        let Some(b) = self
            .monitors
            .iter()
            .map(|m| m.bounds)
            .reduce(|a, b| a.union(&b))
        else {
            return false;
        };
        p.0 >= b.left as f32 - margin
            && p.0 <= b.right as f32 + margin
            && p.1 >= b.top as f32 - margin
            && p.1 <= b.bottom as f32 + margin
    }

    /// Moves a body of `width`×`height` (feet at `p`) the shortest way into a work area.
    pub fn clamp_into_work_area(
        &self,
        p: (f32, f32),
        width: f32,
        height: f32,
    ) -> Option<(f32, f32)> {
        let m = self.monitor_for(p)?;
        let w = m.work;
        let half = width / 2.0;
        let x = if (w.width() as f32) > width {
            p.0.clamp(w.left as f32 + half, w.right as f32 - half)
        } else {
            (w.left + w.right) as f32 / 2.0
        };
        let y = if (w.height() as f32) > height {
            p.1.clamp(w.top as f32 + height, w.bottom as f32)
        } else {
            w.bottom as f32
        };
        Some((x, y))
    }

    /// Where to drop a creature back in: the top of the monitor nearest `near` (or the primary).
    pub fn spawn_point(&self, near: Option<(f32, f32)>, height: f32) -> Option<(f32, f32)> {
        let m = match near {
            Some(p) => self.monitor_for(p),
            None => self
                .monitors
                .iter()
                .find(|m| m.primary)
                .or(self.monitors.first()),
        }?;
        let w = m.work;
        let x = match near {
            Some(p) => p.0.clamp(w.left as f32 + 40.0, w.right as f32 - 40.0),
            None => w.left as f32 + w.width() as f32 * 0.75,
        };
        Some((x, (w.top as f32 + height + 1.0).min(w.bottom as f32)))
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use crate::geom::Rect;
    use crate::monitors::fixtures::{laptop, monitor};

    /// Laptop (100 %, bottom taskbar) plus a 150 % monitor to its right, 300 px lower.
    pub fn two_monitors() -> World {
        let right = monitor(
            Rect::new(1920, 300, 4480, 1740),
            Rect::new(1920, 300, 4480, 1740),
            144,
            false,
        );
        World::from_monitors(&MonitorMap::new(vec![laptop(), right]))
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;

    #[test]
    fn floors_are_found_when_falling_through_them() {
        let w = two_monitors();
        assert_eq!(w.floor_crossed(500.0, 900.0, 1100.0), Some(1040.0));
        assert_eq!(w.floor_crossed(500.0, 900.0, 1000.0), None);
        assert_eq!(
            w.floor_crossed(500.0, 1040.0, 1041.0),
            Some(1040.0),
            "starting on the floor counts"
        );
        assert_eq!(w.floor_crossed(2500.0, 1000.0, 1800.0), Some(1740.0));
    }

    #[test]
    fn walls_and_ceilings_block() {
        let w = two_monitors();
        // Laptop's right edge is a wall only above the second monitor (y 0..300).
        assert_eq!(
            w.wall_right_crossed(1900.0, 1930.0, 100.0, 200.0),
            Some(1920.0)
        );
        assert_eq!(
            w.wall_right_crossed(1900.0, 1930.0, 900.0, 1040.0),
            None,
            "open edge"
        );
        assert_eq!(w.wall_left_crossed(30.0, -5.0, 500.0, 600.0), Some(0.0));
        assert_eq!(w.ceiling_crossed(500.0, 20.0, -10.0), Some(0.0));
    }

    #[test]
    fn bodies_straddling_an_edge_are_pushed_back_inside() {
        let w = two_monitors();
        // Feet on the lower monitor just past its left edge, body sinking below the laptop's floor.
        assert_eq!(
            w.push_out_of_walls(1925.0, 1100.0, 1200.0, 28.0),
            Some(1948.5)
        );
        // Same spot higher up is an open edge: nothing to fix.
        assert_eq!(w.push_out_of_walls(1925.0, 800.0, 900.0, 28.0), None);
        // Left screen edge.
        assert_eq!(w.push_out_of_walls(10.0, 500.0, 600.0, 28.0), Some(28.5));
    }

    #[test]
    fn floor_span_and_support() {
        let w = two_monitors();
        assert_eq!(w.floor_span(800.0, 1040.0), Some((0.0, 1920.0)));
        assert_eq!(w.floor_span(800.0, 700.0), None);
        assert!(w.supports(10.0, 1040.0));
        assert!(!w.supports(2000.0, 1040.0));
    }

    #[test]
    fn dpi_follows_the_monitor_under_the_feet() {
        let w = two_monitors();
        assert_eq!(w.dpi_at((500.0, 1040.0)), 96);
        assert_eq!(w.dpi_at((3000.0, 1740.0)), 144);
    }

    #[test]
    fn play_area_and_spawning() {
        let w = two_monitors();
        assert!(w.in_play((100.0, 100.0), 0.0));
        assert!(!w.in_play((100.0, 5000.0), 100.0));
        assert!(!w.in_play((f32::NAN, 0.0), 100.0));
        let (x, y) = w.spawn_point(None, 100.0).unwrap();
        assert_eq!((x, y), (1440.0, 101.0));
        let (x, y) = w.spawn_point(Some((9000.0, 900.0)), 100.0).unwrap();
        assert_eq!((x, y), (4440.0, 401.0));
        assert_eq!(
            w.clamp_into_work_area((1000.0, 1070.0), 50.0, 100.0),
            Some((1000.0, 1040.0))
        );
    }
}
