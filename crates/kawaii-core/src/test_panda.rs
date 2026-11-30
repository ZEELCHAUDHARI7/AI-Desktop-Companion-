//! Procedurally drawn panda head used as the Phase 2 test sprite.
//!
//! It is drawn from anti-aliased ellipses, so it stays crisp at any DPI without an asset file.
//! The gap between the ears is fully transparent on purpose: clicking there must reach the
//! window underneath, which is the easiest way to verify per-pixel click-through.
//! Phase 3 replaces it with sprite-sheet animation from a character pack.

use crate::sprite::{Bitmap, Rgba};

const INK: Rgba = Rgba::hex(0x2E2A2B);
const FUR: Rgba = Rgba::hex(0xFFFDF8);
const BLUSH: Rgba = Rgba::new(0xFF, 0x9D, 0xB5, 150);
const SHINE: Rgba = Rgba::hex(0xFFFFFF);
const EYE: Rgba = Rgba::hex(0x0F0C0D);

/// Vertical position (as a fraction of the sprite height) the squash is anchored to: the chin.
const GROUND: f32 = 0.985;

#[derive(Clone, Copy)]
struct Ellipse {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    /// Clockwise rotation in radians (screen coordinates, y down).
    rot: f32,
    color: Rgba,
}

const fn e(cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, color: Rgba) -> Ellipse {
    Ellipse {
        cx,
        cy,
        rx,
        ry,
        rot,
        color,
    }
}

/// Back-to-front, in a unit square (y down).
const SHAPES: [Ellipse; 15] = [
    e(0.25, 0.30, 0.12, 0.12, 0.0, INK),     // left ear
    e(0.75, 0.30, 0.12, 0.12, 0.0, INK),     // right ear
    e(0.50, 0.63, 0.405, 0.355, 0.0, INK),   // head outline
    e(0.50, 0.63, 0.385, 0.335, 0.0, FUR),   // head
    e(0.355, 0.615, 0.082, 0.112, 0.5, INK), // left eye patch, drooping outward
    e(0.645, 0.615, 0.082, 0.112, -0.5, INK),
    e(0.372, 0.598, 0.040, 0.044, 0.0, EYE), // eyes
    e(0.628, 0.598, 0.040, 0.044, 0.0, EYE),
    e(0.386, 0.582, 0.016, 0.016, 0.0, SHINE), // big highlights
    e(0.642, 0.582, 0.016, 0.016, 0.0, SHINE),
    e(0.360, 0.613, 0.007, 0.007, 0.0, SHINE), // small highlights
    e(0.616, 0.613, 0.007, 0.007, 0.0, SHINE),
    e(0.50, 0.712, 0.046, 0.031, 0.0, INK), // nose
    e(0.265, 0.745, 0.056, 0.032, 0.0, BLUSH),
    e(0.735, 0.745, 0.056, 0.032, 0.0, BLUSH),
];

/// Renders the panda into a `size`×`size` premultiplied bitmap.
///
/// `squash` in `0..=1` flattens and widens it around the chin (used for the click reaction).
pub fn render_test_panda(size: u32, squash: f32) -> Bitmap {
    let mut out = Bitmap::new(size, size);
    if size == 0 {
        return out;
    }
    let squash = squash.clamp(0.0, 1.0);
    let sx = 1.0 + 0.10 * squash;
    let sy = 1.0 - 0.14 * squash;
    let px_per_unit = size as f32 * sx.min(sy);
    let inv = 1.0 / size as f32;

    for y in 0..size {
        for x in 0..size {
            // Pixel centre in sprite space, then undo the squash.
            let u = (x as f32 + 0.5) * inv;
            let v = (y as f32 + 0.5) * inv;
            let pu = 0.5 + (u - 0.5) / sx;
            let pv = GROUND - (GROUND - v) / sy;
            for s in &SHAPES {
                let d = ellipse_distance(pu, pv, s) * px_per_unit;
                let coverage = (0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    out.blend(x, y, s.color, coverage);
                }
            }
        }
    }
    out.clear_alpha_below(10);
    out
}

/// Approximate signed distance (in unit-square units) from a point to an ellipse's edge.
fn ellipse_distance(px: f32, py: f32, s: &Ellipse) -> f32 {
    let (sin, cos) = s.rot.sin_cos();
    let dx = px - s.cx;
    let dy = py - s.cy;
    let x = dx * cos + dy * sin;
    let y = -dx * sin + dy * cos;
    let k = ((x / s.rx).powi(2) + (y / s.ry).powi(2)).sqrt();
    if k < 1e-6 {
        return -s.rx.min(s.ry);
    }
    let gx = x / (s.rx * s.rx * k);
    let gy = y / (s.ry * s.ry * k);
    (k - 1.0) / (gx * gx + gy * gy).sqrt().max(1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(b: &Bitmap, u: f32, v: f32) -> u8 {
        let s = b.width() as f32;
        b.alpha((u * s) as u32, (v * s) as u32)
    }

    #[test]
    fn gap_between_ears_is_click_through() {
        for size in [128, 160, 192, 256] {
            let p = render_test_panda(size, 0.0);
            assert_eq!(
                at(&p, 0.5, 0.2),
                0,
                "between the ears must be transparent at {size}px"
            );
            assert_eq!(at(&p, 0.02, 0.02), 0, "corner must be transparent");
            assert_eq!(at(&p, 0.5, 0.5), 255, "forehead must be solid");
            assert_eq!(at(&p, 0.25, 0.30), 255, "ear must be solid");
            assert!(p.is_premultiplied());
        }
    }

    #[test]
    fn chin_touches_the_ground_line() {
        let p = render_test_panda(128, 0.0);
        let bottom_row_has_pixels = (0..128).any(|x| p.alpha(x, 126) > 0);
        assert!(
            bottom_row_has_pixels,
            "the head should rest on the bottom edge"
        );
    }

    #[test]
    fn squash_widens_and_lowers_but_keeps_size() {
        let normal = render_test_panda(128, 0.0);
        let squashed = render_test_panda(128, 1.0);
        assert_eq!((squashed.width(), squashed.height()), (128, 128));
        let top = |b: &Bitmap| {
            (0..128)
                .find(|&y| (0..128).any(|x| b.alpha(x, y) > 0))
                .unwrap()
        };
        let width = |b: &Bitmap, y: u32| (0..128).filter(|&x| b.alpha(x, y) > 0).count();
        assert!(top(&squashed) > top(&normal), "squash lowers the ears");
        assert!(
            width(&squashed, 110) > width(&normal, 110),
            "squash widens the cheeks"
        );
    }
}
