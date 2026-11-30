//! A 32-bit DIB selected into a memory DC: the pixel source for `UpdateLayeredWindow`
//! and a GDI canvas for text rendering.

use std::ffi::c_void;
use std::ptr::null_mut;

use kawaii_core::geom::Point;
use kawaii_core::sprite::Bitmap;
use windows::core::{Error, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub struct LayeredSurface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl LayeredSurface {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let width = width.max(1);
        let height = height.max(1);
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(Error::from_thread());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // negative = top-down rows, like `Bitmap`
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            let surface = Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            };
            surface.clear();
            Ok(surface)
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    fn len(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    pub fn clear(&self) {
        unsafe { std::ptr::write_bytes(self.bits, 0, self.len()) };
    }

    /// Raw BGRA bytes (call `GdiFlush` first if GDI has drawn into the DC).
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, self.len()) }
    }

    /// Copies `image` into the DIB. Sizes must match.
    pub fn upload(&mut self, image: &Bitmap) {
        assert_eq!(
            (image.width(), image.height()),
            (self.width, self.height),
            "surface size mismatch"
        );
        unsafe { std::ptr::copy_nonoverlapping(image.data().as_ptr(), self.bits, self.len()) };
    }

    /// Copies `image` into the DIB, mirrored left-to-right when `mirror` is set.
    pub fn upload_mirrored(&mut self, image: &Bitmap, mirror: bool) {
        if !mirror {
            return self.upload(image);
        }
        assert_eq!(
            (image.width(), image.height()),
            (self.width, self.height),
            "surface size mismatch"
        );
        let w = self.width as usize;
        let src = image.data();
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, self.len()) };
        for (src_row, dst_row) in src.chunks_exact(w * 4).zip(dst.chunks_exact_mut(w * 4)) {
            for (s, d) in src_row
                .chunks_exact(4)
                .zip(dst_row.chunks_exact_mut(4).rev())
            {
                d.copy_from_slice(s);
            }
        }
    }

    /// Shows the DIB as `hwnd`'s content with its top-left at `origin` (screen pixels).
    /// Windows hit-tests the result per pixel: alpha 0 lets clicks through.
    pub fn present(&self, hwnd: HWND, origin: Point) -> Result<()> {
        let dst = POINT {
            x: origin.x,
            y: origin.y,
        };
        let size = SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst),
                Some(&size),
                Some(self.dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
