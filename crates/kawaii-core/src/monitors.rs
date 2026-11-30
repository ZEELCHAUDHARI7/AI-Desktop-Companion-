//! Monitor layout and the surfaces it implies (floors, ceilings, walls, open edges).
//!
//! All coordinates are virtual-desktop physical pixels. Surfaces are derived from each
//! monitor's *work area* (the screen minus the taskbar), so a creature stands on top of the
//! taskbar and treats a side taskbar as a wall.

use crate::geom::{subtract_spans, Point, Rect, Span};

/// DPI that corresponds to 100 % scaling on Windows.
pub const BASE_DPI: u32 = 96;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// 1-based number in enumeration order. Shown in the debug overlay and diagnostics.
    pub number: usize,
    /// Win32 device name, e.g. `\\.\DISPLAY1`.
    pub device_name: String,
    /// Full monitor rectangle.
    pub bounds: Rect,
    /// Monitor rectangle minus taskbar and app bars.
    pub work: Rect,
    /// Effective DPI (96 = 100 %).
    pub dpi: u32,
    pub primary: bool,
}

impl Monitor {
    pub fn scale_percent(&self) -> u32 {
        (self.dpi * 100 + BASE_DPI / 2) / BASE_DPI
    }

    /// The y coordinate a creature's feet rest on (top of a bottom taskbar, or the screen edge).
    pub fn floor_y(&self) -> i32 {
        self.work.bottom
    }

    /// True when `foot` is a legal position on this monitor: horizontally inside the work
    /// area, below the ceiling and not below the floor.
    pub fn holds_foot(&self, foot: Point) -> bool {
        foot.x >= self.work.left
            && foot.x < self.work.right
            && foot.y > self.work.top
            && foot.y <= self.work.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    /// Something to stand on.
    Floor,
    /// Something to hang from or anchor a rope to.
    Ceiling,
    /// Blocks movement to the left (vertical edge on the creature's left).
    WallLeft,
    /// Blocks movement to the right.
    WallRight,
    /// Edge where two work areas touch; creatures may cross here.
    Passage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub kind: SurfaceKind,
    /// Monitor `number` the surface belongs to (for passages: the upper or left monitor).
    pub monitor: usize,
    /// `true` for floors, ceilings and passages between stacked monitors.
    pub horizontal: bool,
    /// y for horizontal surfaces, x for vertical ones.
    pub at: i32,
    /// x span for horizontal surfaces, y span for vertical ones.
    pub span: Span,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MonitorMap {
    monitors: Vec<Monitor>,
}

impl MonitorMap {
    /// Builds a map, dropping degenerate monitors, numbering them from 1 and making sure
    /// exactly one is primary.
    pub fn new(mut monitors: Vec<Monitor>) -> Self {
        monitors.retain(|m| !m.bounds.is_empty() && !m.work.is_empty());
        let mut seen_primary = false;
        for (i, m) in monitors.iter_mut().enumerate() {
            m.number = i + 1;
            if m.dpi == 0 {
                m.dpi = BASE_DPI;
            }
            m.primary = m.primary && !seen_primary;
            seen_primary |= m.primary;
        }
        if !seen_primary {
            if let Some(first) = monitors.first_mut() {
                first.primary = true;
            }
        }
        Self { monitors }
    }

    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    pub fn is_empty(&self) -> bool {
        self.monitors.is_empty()
    }

    pub fn primary(&self) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.primary)
    }

    pub fn get(&self, number: usize) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.number == number)
    }

    /// Monitor whose full bounds contain `p`.
    pub fn at(&self, p: Point) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.bounds.contains(p))
    }

    /// Monitor whose work area is closest to `p`.
    pub fn nearest(&self, p: Point) -> Option<&Monitor> {
        self.monitors.iter().min_by_key(|m| m.work.distance_sq(p))
    }

    /// Monitor a creature standing at `foot` belongs to.
    pub fn for_foot(&self, foot: Point) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|m| m.holds_foot(foot))
            .or_else(|| self.nearest(foot))
    }

    /// Bounding box of all monitors.
    pub fn virtual_bounds(&self) -> Rect {
        self.monitors
            .iter()
            .map(|m| m.bounds)
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default()
    }

    /// Moves a sprite of `width`×`height` whose feet are at `foot` the shortest distance needed
    /// so it sits completely inside one monitor's work area. Returns `None` with no monitors.
    pub fn rescue(&self, foot: Point, width: i32, height: i32) -> Option<Point> {
        let m = self.for_foot(foot)?;
        let w = m.work;
        let half = width / 2;
        let x = if w.width() >= width {
            foot.x.clamp(w.left + half, w.right - (width - half))
        } else {
            w.left + w.width() / 2
        };
        let y = if w.height() >= height {
            foot.y.clamp(w.top + height, w.bottom)
        } else {
            w.bottom
        };
        Some(Point::new(x, y))
    }

    /// Floors, ceilings, walls and open passages implied by the current layout.
    pub fn surfaces(&self) -> Vec<Surface> {
        let mut out = Vec::new();
        for a in &self.monitors {
            let w = a.work;
            let (mut down, mut up, mut left, mut right) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for b in self.monitors.iter().filter(|b| b.number != a.number) {
                let bw = b.work;
                if bw.top == w.bottom {
                    down.extend(w.horizontal_span().intersect(&bw.horizontal_span()));
                }
                if bw.bottom == w.top {
                    up.extend(w.horizontal_span().intersect(&bw.horizontal_span()));
                }
                if bw.left == w.right {
                    right.extend(w.vertical_span().intersect(&bw.vertical_span()));
                }
                if bw.right == w.left {
                    left.extend(w.vertical_span().intersect(&bw.vertical_span()));
                }
            }

            let horizontal = |kind, at, spans: Vec<Span>, out: &mut Vec<Surface>| {
                out.extend(spans.into_iter().map(|span| Surface {
                    kind,
                    monitor: a.number,
                    horizontal: true,
                    at,
                    span,
                }));
            };
            let vertical = |kind, at, spans: Vec<Span>, out: &mut Vec<Surface>| {
                out.extend(spans.into_iter().map(|span| Surface {
                    kind,
                    monitor: a.number,
                    horizontal: false,
                    at,
                    span,
                }));
            };

            horizontal(
                SurfaceKind::Floor,
                w.bottom,
                subtract_spans(w.horizontal_span(), &down),
                &mut out,
            );
            horizontal(
                SurfaceKind::Ceiling,
                w.top,
                subtract_spans(w.horizontal_span(), &up),
                &mut out,
            );
            vertical(
                SurfaceKind::WallLeft,
                w.left,
                subtract_spans(w.vertical_span(), &left),
                &mut out,
            );
            vertical(
                SurfaceKind::WallRight,
                w.right,
                subtract_spans(w.vertical_span(), &right),
                &mut out,
            );
            // Each passage is recorded once, by the upper / left monitor.
            horizontal(SurfaceKind::Passage, w.bottom, down, &mut out);
            vertical(SurfaceKind::Passage, w.right, right, &mut out);
        }
        out
    }
}

/// Count of each surface kind, for diagnostics.
pub fn count_surfaces(surfaces: &[Surface]) -> [(SurfaceKind, usize); 5] {
    let count = |k| surfaces.iter().filter(|s| s.kind == k).count();
    [
        (SurfaceKind::Floor, count(SurfaceKind::Floor)),
        (SurfaceKind::Ceiling, count(SurfaceKind::Ceiling)),
        (SurfaceKind::WallLeft, count(SurfaceKind::WallLeft)),
        (SurfaceKind::WallRight, count(SurfaceKind::WallRight)),
        (SurfaceKind::Passage, count(SurfaceKind::Passage)),
    ]
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    pub fn monitor(bounds: Rect, work: Rect, dpi: u32, primary: bool) -> Monitor {
        Monitor {
            number: 0,
            device_name: String::new(),
            bounds,
            work,
            dpi,
            primary,
        }
    }

    /// 1920×1080 at 100 % with a 40 px bottom taskbar.
    pub fn laptop() -> Monitor {
        monitor(
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 0, 1920, 1040),
            96,
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    fn of(s: &[Surface], kind: SurfaceKind, monitor: usize) -> Vec<(i32, Span)> {
        s.iter()
            .filter(|x| x.kind == kind && x.monitor == monitor)
            .map(|x| (x.at, x.span))
            .collect()
    }

    #[test]
    fn map_numbers_monitors_and_keeps_one_primary() {
        let a = monitor(
            Rect::new(0, 0, 100, 100),
            Rect::new(0, 0, 100, 100),
            0,
            true,
        );
        let b = monitor(
            Rect::new(100, 0, 200, 100),
            Rect::new(100, 0, 200, 100),
            144,
            true,
        );
        let empty = monitor(Rect::new(0, 0, 0, 0), Rect::new(0, 0, 0, 0), 96, false);
        let map = MonitorMap::new(vec![a, empty, b]);
        assert_eq!(map.monitors().len(), 2);
        assert_eq!(map.monitors()[0].number, 1);
        assert_eq!(map.monitors()[1].number, 2);
        assert_eq!(map.monitors()[0].dpi, BASE_DPI);
        assert_eq!(map.monitors().iter().filter(|m| m.primary).count(), 1);
        assert_eq!(map.primary().unwrap().number, 1);
    }

    #[test]
    fn single_monitor_with_bottom_taskbar() {
        let map = MonitorMap::new(vec![laptop()]);
        let s = map.surfaces();
        assert_eq!(
            of(&s, SurfaceKind::Floor, 1),
            vec![(1040, Span::new(0, 1920))]
        );
        assert_eq!(
            of(&s, SurfaceKind::Ceiling, 1),
            vec![(0, Span::new(0, 1920))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallLeft, 1),
            vec![(0, Span::new(0, 1040))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallRight, 1),
            vec![(1920, Span::new(0, 1040))]
        );
        assert!(of(&s, SurfaceKind::Passage, 1).is_empty());
    }

    #[test]
    fn side_by_side_monitors_open_a_passage_instead_of_walls() {
        let right = monitor(
            Rect::new(1920, 0, 3840, 1080),
            Rect::new(1920, 0, 3840, 1040),
            96,
            false,
        );
        let map = MonitorMap::new(vec![laptop(), right]);
        let s = map.surfaces();
        assert!(of(&s, SurfaceKind::WallRight, 1).is_empty());
        assert!(of(&s, SurfaceKind::WallLeft, 2).is_empty());
        assert_eq!(
            of(&s, SurfaceKind::Passage, 1),
            vec![(1920, Span::new(0, 1040))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallLeft, 1),
            vec![(0, Span::new(0, 1040))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallRight, 2),
            vec![(3840, Span::new(0, 1040))]
        );
    }

    #[test]
    fn offset_monitor_keeps_partial_walls() {
        // Second monitor sits 300 px lower and has no taskbar.
        let lower = monitor(
            Rect::new(1920, 300, 3840, 1380),
            Rect::new(1920, 300, 3840, 1380),
            96,
            false,
        );
        let map = MonitorMap::new(vec![laptop(), lower]);
        let s = map.surfaces();
        assert_eq!(
            of(&s, SurfaceKind::WallRight, 1),
            vec![(1920, Span::new(0, 300))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallLeft, 2),
            vec![(1920, Span::new(1040, 1380))]
        );
        assert_eq!(
            of(&s, SurfaceKind::Passage, 1),
            vec![(1920, Span::new(300, 1040))]
        );
    }

    #[test]
    fn stacked_monitors_without_taskbar_between_are_open() {
        let top = monitor(
            Rect::new(0, -1080, 1920, 0),
            Rect::new(0, -1080, 1920, 0),
            96,
            false,
        );
        let map = MonitorMap::new(vec![top, laptop()]);
        let s = map.surfaces();
        assert!(
            of(&s, SurfaceKind::Floor, 1).is_empty(),
            "upper monitor has no floor over the lower one"
        );
        assert!(of(&s, SurfaceKind::Ceiling, 2).is_empty());
        assert_eq!(
            of(&s, SurfaceKind::Passage, 1),
            vec![(0, Span::new(0, 1920))]
        );
        assert_eq!(
            of(&s, SurfaceKind::Floor, 2),
            vec![(1040, Span::new(0, 1920))]
        );
    }

    #[test]
    fn taskbar_between_stacked_monitors_is_a_floor() {
        let top = monitor(
            Rect::new(0, -1080, 1920, 0),
            Rect::new(0, -1080, 1920, -40),
            96,
            false,
        );
        let map = MonitorMap::new(vec![top, laptop()]);
        let s = map.surfaces();
        assert_eq!(
            of(&s, SurfaceKind::Floor, 1),
            vec![(-40, Span::new(0, 1920))]
        );
        assert_eq!(
            of(&s, SurfaceKind::Ceiling, 2),
            vec![(0, Span::new(0, 1920))]
        );
        assert!(s.iter().all(|x| x.kind != SurfaceKind::Passage));
    }

    #[test]
    fn side_taskbar_becomes_a_wall() {
        // Taskbar on the right edge of the laptop, second monitor beyond it.
        let laptop = monitor(
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 0, 1860, 1080),
            96,
            true,
        );
        let right = monitor(
            Rect::new(1920, 0, 3840, 1080),
            Rect::new(1920, 0, 3840, 1080),
            96,
            false,
        );
        let map = MonitorMap::new(vec![laptop, right]);
        let s = map.surfaces();
        assert_eq!(
            of(&s, SurfaceKind::WallRight, 1),
            vec![(1860, Span::new(0, 1080))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallLeft, 2),
            vec![(1920, Span::new(0, 1080))]
        );
    }

    #[test]
    fn mixed_dpi_and_negative_coordinates() {
        let left = monitor(
            Rect::new(-2560, -360, 0, 1080),
            Rect::new(-2560, -360, 0, 1080),
            144,
            false,
        );
        let map = MonitorMap::new(vec![laptop(), left]);
        let left = map.get(2).unwrap();
        assert_eq!(left.scale_percent(), 150);
        assert_eq!(map.at(Point::new(-10, 0)).unwrap().number, 2);
        assert_eq!(map.virtual_bounds(), Rect::new(-2560, -360, 1920, 1080));
        let s = map.surfaces();
        assert_eq!(
            of(&s, SurfaceKind::Passage, 2),
            vec![(0, Span::new(0, 1040))]
        );
        assert_eq!(
            of(&s, SurfaceKind::WallRight, 2),
            vec![(0, Span::new(-360, 0)), (0, Span::new(1040, 1080))]
        );
    }

    #[test]
    fn rescue_keeps_valid_positions_and_pulls_back_stranded_ones() {
        let lower = monitor(
            Rect::new(1920, 300, 3840, 1380),
            Rect::new(1920, 300, 3840, 1380),
            96,
            false,
        );
        let map = MonitorMap::new(vec![laptop(), lower]);
        // Valid spot: unchanged.
        assert_eq!(
            map.rescue(Point::new(500, 1040), 128, 128),
            Some(Point::new(500, 1040))
        );
        // Dead zone below the laptop, beside the lower monitor: snaps onto the laptop floor.
        assert_eq!(
            map.rescue(Point::new(1000, 1300), 128, 128),
            Some(Point::new(1000, 1040))
        );
        // Hanging over the left screen edge: pulled in so the whole sprite is visible.
        assert_eq!(
            map.rescue(Point::new(10, 600), 128, 128),
            Some(Point::new(64, 600))
        );
        // Head poking above the top of the screen: pushed down.
        assert_eq!(
            map.rescue(Point::new(500, 40), 128, 128),
            Some(Point::new(500, 128))
        );
        // Far off to the right: lands on the second monitor.
        assert_eq!(
            map.rescue(Point::new(9000, 900), 128, 128),
            Some(Point::new(3840 - 64, 900))
        );
        assert_eq!(MonitorMap::default().rescue(Point::new(0, 0), 10, 10), None);
    }

    #[test]
    fn for_foot_prefers_the_monitor_that_holds_the_feet() {
        let right = monitor(
            Rect::new(1920, 0, 3840, 1080),
            Rect::new(1920, 0, 3840, 1080),
            144,
            false,
        );
        let map = MonitorMap::new(vec![laptop(), right]);
        assert_eq!(map.for_foot(Point::new(100, 1040)).unwrap().number, 1);
        assert_eq!(map.for_foot(Point::new(2000, 1080)).unwrap().number, 2);
        assert_eq!(
            map.for_foot(Point::new(100, 1070)).unwrap().number,
            1,
            "inside the taskbar → nearest work area"
        );
    }
}
