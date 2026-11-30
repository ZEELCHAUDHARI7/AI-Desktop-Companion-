//! Debug overlay: one click-through window per monitor showing detected floors, ceilings,
//! walls and open edges, plus the monitor's size and scale.
//!
//! Developer tool only. While it is on, each monitor is covered by a full-size transparent
//! window, which Windows may treat like a full-screen app — turn it off when not testing.

use kawaii_core::geom::Point;
use kawaii_core::monitors::MonitorMap;
use kawaii_core::overlay::{draw_monitor_overlay, label_lines};
use windows::core::{w, Result};
use windows::Win32::Foundation::{HINSTANCE, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, ShowWindow, SW_SHOWNOACTIVATE, WS_EX_TRANSPARENT,
};

use super::layered::LayeredSurface;
use super::text::render_label;
use super::window::{self, OVERLAY_CLASS};

pub struct DebugOverlay {
    _windows: Vec<OverlayWindow>,
}

struct OverlayWindow {
    hwnd: HWND,
    _surface: LayeredSurface,
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl DebugOverlay {
    pub fn create(instance: HINSTANCE, monitors: &MonitorMap) -> Result<Self> {
        let surfaces = monitors.surfaces();
        let mut windows = Vec::with_capacity(monitors.monitors().len());
        for m in monitors.monitors() {
            // A missing label is not worth losing the overlay over.
            let label = render_label(&label_lines(m), m.dpi).ok();
            let image = draw_monitor_overlay(m, &surfaces, label.as_ref());
            let origin = Point::new(m.bounds.left, m.bounds.top);
            let hwnd = window::create_layered(
                instance,
                OVERLAY_CLASS,
                w!("KawaiiDesk debug overlay"),
                WS_EX_TRANSPARENT, // never receives clicks
                origin,
                image.width(),
                image.height(),
            )?;
            let surface = match LayeredSurface::new(image.width(), image.height()) {
                Ok(s) => s,
                Err(e) => {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return Err(e);
                }
            };
            let mut win = OverlayWindow {
                hwnd,
                _surface: surface,
            };
            win._surface.upload(&image);
            drop(image);
            win._surface.present(hwnd, origin)?;
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            windows.push(win);
        }
        Ok(Self { _windows: windows })
    }
}
