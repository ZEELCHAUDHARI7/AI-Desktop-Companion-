//! Premultiplied BGRA bitmaps — the exact pixel layout `UpdateLayeredWindow` expects.

use crate::geom::Rect;

/// Straight (non-premultiplied) RGBA colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// `0xRRGGBB` literal, fully opaque.
    pub const fn hex(v: u32) -> Self {
        Self::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self::new(self.r, self.g, self.b, a)
    }
}

/// Premultiplied BGRA8 image, rows top-down, 4 bytes per pixel, no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Bitmap {
    /// Fully transparent bitmap.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0; width as usize * height as usize * 4],
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Raw premultiplied BGRA bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    fn index(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    /// `[b, g, r, a]` (premultiplied) at `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.index(x, y);
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    pub fn alpha(&self, x: u32, y: u32) -> u8 {
        self.data[self.index(x, y) + 3]
    }

    /// Source-over blend of `color`, scaled by `coverage` (0..=1), into one pixel.
    pub fn blend(&mut self, x: u32, y: u32, color: Rgba, coverage: f32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let sa = (color.a as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let i = self.index(x, y);
        let keep = 1.0 - sa;
        let mix = |dst: u8, src: u8| -> u8 {
            (src as f32 * sa + dst as f32 * keep).round().min(255.0) as u8
        };
        self.data[i] = mix(self.data[i], color.b);
        self.data[i + 1] = mix(self.data[i + 1], color.g);
        self.data[i + 2] = mix(self.data[i + 2], color.r);
        self.data[i + 3] = (255.0 * sa + self.data[i + 3] as f32 * keep)
            .round()
            .min(255.0) as u8;
    }

    /// Fills `rect` (bitmap-local coordinates, clipped) with `color`, blending over what is there.
    pub fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        let Some(r) = rect.intersect(&Rect::new(0, 0, self.width as i32, self.height as i32))
        else {
            return;
        };
        for y in r.top..r.bottom {
            for x in r.left..r.right {
                self.blend(x as u32, y as u32, color, 1.0);
            }
        }
    }

    /// Composites `src` (premultiplied) over this bitmap with its top-left at `(dx, dy)`.
    pub fn draw_over(&mut self, src: &Bitmap, dx: i32, dy: i32) {
        for sy in 0..src.height {
            let ty = dy + sy as i32;
            if ty < 0 || ty >= self.height as i32 {
                continue;
            }
            for sx in 0..src.width {
                let tx = dx + sx as i32;
                if tx < 0 || tx >= self.width as i32 {
                    continue;
                }
                let s = src.pixel(sx, sy);
                if s[3] == 0 {
                    continue;
                }
                let i = self.index(tx as u32, ty as u32);
                let keep = 255 - s[3] as u32;
                for (dst, src) in self.data[i..i + 4].iter_mut().zip(s) {
                    *dst = (src as u32 + (*dst as u32 * keep + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// Clears pixels whose alpha is below `threshold`. Windows hit-tests layered windows on
    /// alpha > 0, so this stops invisible anti-aliasing fringe from catching clicks.
    pub fn clear_alpha_below(&mut self, threshold: u8) {
        for px in self.data.chunks_exact_mut(4) {
            if px[3] < threshold {
                px.copy_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    /// Every colour channel ≤ alpha — the invariant premultiplied data must keep.
    pub fn is_premultiplied(&self) -> bool {
        self.data
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
    }

    /// Straight-alpha RGBA bytes (for exporting to image files).
    pub fn to_straight_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len());
        for p in self.data.chunks_exact(4) {
            let a = p[3];
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
            out.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), a]);
        }
        out
    }
}

/// Builds a label from a grayscale coverage mask (e.g. GDI white-on-black text):
/// a rounded `background` box with `padding`, text drawn in `text` colour.
pub fn compose_label(
    mask: &[u8],
    mask_w: u32,
    mask_h: u32,
    text: Rgba,
    background: Rgba,
    padding: u32,
) -> Bitmap {
    assert_eq!(
        mask.len(),
        mask_w as usize * mask_h as usize,
        "mask size mismatch"
    );
    let (w, h) = (mask_w + padding * 2, mask_h + padding * 2);
    let mut out = Bitmap::new(w, h);
    let radius = (padding as f32 * 0.8).max(1.0);
    for y in 0..h {
        for x in 0..w {
            let cov =
                rounded_rect_coverage(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, radius);
            out.blend(x, y, background, cov);
        }
    }
    for y in 0..mask_h {
        for x in 0..mask_w {
            let m = mask[(y * mask_w + x) as usize];
            if m > 0 {
                out.blend(x + padding, y + padding, text, m as f32 / 255.0);
            }
        }
    }
    out
}

fn rounded_rect_coverage(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (px - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (py - h / 2.0).abs() - (h / 2.0 - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let dist = outside + qx.max(qy).min(0.0) - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_produces_premultiplied_pixels() {
        let mut b = Bitmap::new(2, 1);
        b.blend(0, 0, Rgba::new(255, 128, 0, 128), 1.0);
        let [bb, g, r, a] = b.pixel(0, 0);
        assert_eq!(a, 128);
        assert_eq!(r, 128);
        assert_eq!(g, 64);
        assert_eq!(bb, 0);
        assert!(b.is_premultiplied());
        assert_eq!(b.alpha(1, 0), 0);
    }

    #[test]
    fn opaque_over_anything_is_opaque() {
        let mut b = Bitmap::new(1, 1);
        b.blend(0, 0, Rgba::new(10, 20, 30, 90), 1.0);
        b.blend(0, 0, Rgba::rgb(200, 100, 50), 1.0);
        assert_eq!(b.pixel(0, 0), [50, 100, 200, 255]);
    }

    #[test]
    fn fill_rect_clips_to_bounds() {
        let mut b = Bitmap::new(4, 4);
        b.fill_rect(Rect::new(-2, -2, 2, 2), Rgba::rgb(255, 0, 0));
        assert_eq!(b.alpha(0, 0), 255);
        assert_eq!(b.alpha(1, 1), 255);
        assert_eq!(b.alpha(2, 2), 0);
    }

    #[test]
    fn draw_over_composites_and_clips() {
        let mut dst = Bitmap::new(3, 3);
        let mut src = Bitmap::new(2, 2);
        src.fill_rect(Rect::new(0, 0, 2, 2), Rgba::rgb(0, 0, 255));
        dst.draw_over(&src, 2, 2);
        assert_eq!(dst.pixel(2, 2), [255, 0, 0, 255]);
        assert_eq!(dst.alpha(1, 1), 0);
    }

    #[test]
    fn low_alpha_fringe_is_removed() {
        let mut b = Bitmap::new(2, 1);
        b.blend(0, 0, Rgba::rgb(255, 255, 255), 0.02);
        b.blend(1, 0, Rgba::rgb(255, 255, 255), 0.5);
        b.clear_alpha_below(10);
        assert_eq!(b.pixel(0, 0), [0, 0, 0, 0]);
        assert!(b.alpha(1, 0) > 100);
    }

    #[test]
    fn straight_export_reverses_premultiplication() {
        let mut b = Bitmap::new(1, 1);
        b.blend(0, 0, Rgba::new(200, 100, 50, 128), 1.0);
        let rgba = b.to_straight_rgba();
        assert!((rgba[0] as i32 - 200).abs() <= 2);
        assert!((rgba[1] as i32 - 100).abs() <= 2);
        assert!((rgba[2] as i32 - 50).abs() <= 2);
        assert_eq!(rgba[3], 128);
    }

    #[test]
    fn label_has_background_padding_and_text() {
        let mask = vec![0, 255, 255, 0];
        let label = compose_label(
            &mask,
            2,
            2,
            Rgba::rgb(255, 255, 255),
            Rgba::new(0, 0, 0, 200),
            4,
        );
        assert_eq!((label.width(), label.height()), (10, 10));
        assert_eq!(label.alpha(0, 0), 0, "rounded corner is transparent");
        assert!(label.alpha(5, 1) > 150, "background fills the edge");
        let text_px = label.pixel(5, 4); // mask (1, 0) is fully covered
        assert_eq!(text_px, [255, 255, 255, 255]);
        assert!(label.is_premultiplied());
    }
}
