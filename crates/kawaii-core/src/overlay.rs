//! Debug overlay drawing: shows the surfaces a creature can use on one monitor.

use crate::geom::Rect;
use crate::monitors::{Monitor, Surface, SurfaceKind};
use crate::sprite::{Bitmap, Rgba};

pub const FLOOR: Rgba = Rgba::hex(0x2ECC71);
pub const CEILING: Rgba = Rgba::hex(0x3D9BFF);
pub const WALL: Rgba = Rgba::hex(0xFFAA1F);
pub const PASSAGE: Rgba = Rgba::hex(0xFF5FAE);

pub fn color_of(kind: SurfaceKind) -> Rgba {
    match kind {
        SurfaceKind::Floor => FLOOR,
        SurfaceKind::Ceiling => CEILING,
        SurfaceKind::WallLeft | SurfaceKind::WallRight => WALL,
        SurfaceKind::Passage => PASSAGE,
    }
}

/// Text lines for a monitor's overlay label.
pub fn label_lines(m: &Monitor) -> Vec<String> {
    let role = if m.primary { " · primary" } else { "" };
    vec![
        format!(
            "Monitor {}{role} · {}×{} at {} % ({} dpi)",
            m.number,
            m.bounds.width(),
            m.bounds.height(),
            m.scale_percent(),
            m.dpi
        ),
        format!(
            "Work area {}×{} at ({}, {}) · floor y = {}",
            m.work.width(),
            m.work.height(),
            m.work.left,
            m.work.top,
            m.floor_y()
        ),
        "Green floor · Blue ceiling · Amber wall · Pink open edge".to_string(),
    ]
}

/// Draws one monitor's overlay. The result covers the monitor's full bounds; everything not
/// drawn is fully transparent. `label` (already rendered) is placed at the work area's top-left.
pub fn draw_monitor_overlay(m: &Monitor, surfaces: &[Surface], label: Option<&Bitmap>) -> Bitmap {
    let w = m.bounds.width().max(0) as u32;
    let h = m.bounds.height().max(0) as u32;
    let mut out = Bitmap::new(w, h);
    let t = (4 * m.dpi / crate::monitors::BASE_DPI).max(2) as i32;
    let (ox, oy) = (m.bounds.left, m.bounds.top);

    for s in surfaces.iter().filter(|s| s.monitor == m.number) {
        let line = surface_rect(s, t);
        let local = Rect::new(
            line.left - ox,
            line.top - oy,
            line.right - ox,
            line.bottom - oy,
        );
        out.fill_rect(
            local,
            color_of(s.kind).with_alpha(if s.kind == SurfaceKind::Passage {
                170
            } else {
                230
            }),
        );
    }

    if let Some(label) = label {
        let margin = 3 * t;
        out.draw_over(label, m.work.left - ox + margin, m.work.top - oy + margin);
    }
    out
}

/// Screen rectangle used to draw a surface with thickness `t`, always on the walkable side.
pub fn surface_rect(s: &Surface, t: i32) -> Rect {
    let (a, b) = (s.span.start, s.span.end);
    match s.kind {
        SurfaceKind::Floor => Rect::new(a, s.at - t, b, s.at),
        SurfaceKind::Ceiling => Rect::new(a, s.at, b, s.at + t),
        SurfaceKind::WallLeft => Rect::new(s.at, a, s.at + t, b),
        SurfaceKind::WallRight => Rect::new(s.at - t, a, s.at, b),
        SurfaceKind::Passage if s.horizontal => Rect::new(a, s.at - t / 2, b, s.at + (t - t / 2)),
        SurfaceKind::Passage => Rect::new(s.at - t / 2, a, s.at + (t - t / 2), b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitors::{fixtures::*, MonitorMap};

    #[test]
    fn overlay_draws_floor_above_taskbar_and_leaves_middle_clear() {
        let map = MonitorMap::new(vec![laptop()]);
        let m = &map.monitors()[0];
        let img = draw_monitor_overlay(m, &map.surfaces(), None);
        assert_eq!((img.width(), img.height()), (1920, 1080));
        assert!(
            img.alpha(960, 1038) > 200,
            "floor line sits just above the taskbar"
        );
        assert_eq!(img.alpha(960, 1045), 0, "taskbar area is untouched");
        assert!(img.alpha(1, 500) > 200, "left wall");
        assert!(img.alpha(1918, 500) > 200, "right wall");
        assert!(img.alpha(960, 1) > 200, "ceiling");
        assert_eq!(img.alpha(960, 540), 0, "centre stays clear");
        assert!(img.is_premultiplied());
    }

    #[test]
    fn label_mentions_scale_and_floor() {
        let map = MonitorMap::new(vec![laptop()]);
        let lines = label_lines(&map.monitors()[0]);
        assert!(lines[0].contains("Monitor 1 · primary · 1920×1080 at 100 %"));
        assert!(lines[1].contains("floor y = 1040"));
    }

    #[test]
    fn label_is_placed_inside_the_work_area() {
        let map = MonitorMap::new(vec![laptop()]);
        let mut label = Bitmap::new(10, 10);
        label.fill_rect(Rect::new(0, 0, 10, 10), Rgba::rgb(1, 2, 3));
        let img = draw_monitor_overlay(&map.monitors()[0], &[], Some(&label));
        assert_eq!(img.alpha(12, 12), 255);
        assert_eq!(img.alpha(30, 30), 0);
    }
}
