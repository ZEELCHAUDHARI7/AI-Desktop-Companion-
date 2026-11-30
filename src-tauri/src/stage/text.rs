//! Text labels rendered with GDI (grayscale anti-aliasing) and turned into alpha.

use kawaii_core::sprite::{compose_label, Bitmap, Rgba};
use windows::core::{w, Error, Result};
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject, GdiFlush, GetTextExtentPoint32W,
    GetTextMetricsW, SelectObject, SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_SEMIBOLD, HFONT,
    OUT_DEFAULT_PRECIS, TEXTMETRICW, TRANSPARENT,
};

use super::layered::LayeredSurface;

const TEXT: Rgba = Rgba::rgb(255, 255, 255);
const BACKGROUND: Rgba = Rgba::new(24, 20, 28, 210);

struct Font(HFONT);

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

/// Renders `lines` in Segoe UI at 13 pt-ish (scaled for `dpi`) on a dark rounded box.
pub fn render_label(lines: &[String], dpi: u32) -> Result<Bitmap> {
    let px = ((13 * dpi + 48) / 96).max(10) as i32;
    let wide: Vec<Vec<u16>> = lines.iter().map(|l| l.encode_utf16().collect()).collect();
    unsafe {
        let font = Font(CreateFontW(
            -px,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY, // grayscale, so the coverage mask has no ClearType colour fringes
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Segoe UI"),
        ));
        if font.0.is_invalid() {
            return Err(Error::from_thread());
        }

        // Measure.
        let measure = CreateCompatibleDC(None);
        if measure.is_invalid() {
            return Err(Error::from_thread());
        }
        let previous = SelectObject(measure, font.0.into());
        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(measure, &mut metrics);
        let line_height = (metrics.tmHeight + metrics.tmExternalLeading).max(px);
        let mut width = 1;
        for line in &wide {
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(measure, line, &mut size);
            width = width.max(size.cx);
        }
        SelectObject(measure, previous);
        let _ = DeleteDC(measure);

        // Draw white text on black, then read the coverage back.
        let height = (line_height * wide.len() as i32).max(1);
        let canvas = LayeredSurface::new(width as u32, height as u32)?;
        let dc = canvas.dc();
        let previous = SelectObject(dc, font.0.into());
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        SetBkMode(dc, TRANSPARENT);
        for (i, line) in wide.iter().enumerate() {
            let _ = TextOutW(dc, 0, i as i32 * line_height, line);
        }
        let _ = GdiFlush();
        SelectObject(dc, previous);

        let mask: Vec<u8> = canvas
            .bytes()
            .chunks_exact(4)
            .map(|p| p[0].max(p[1]).max(p[2]))
            .collect();
        let padding = (px as u32 * 2 / 3).max(4);
        Ok(compose_label(
            &mask,
            canvas.width(),
            canvas.height(),
            TEXT,
            BACKGROUND,
            padding,
        ))
    }
}
