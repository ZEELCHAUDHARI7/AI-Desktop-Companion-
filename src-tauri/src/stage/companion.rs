//! The companion window: a per-pixel-alpha layered window you can click, drag and drop.

use std::time::{Duration, Instant};

use kawaii_core::diagnostics::CompanionReport;
use kawaii_core::geom::Point;
use kawaii_core::monitors::{Monitor, MonitorMap, BASE_DPI};
use kawaii_core::sprite::Bitmap;
use kawaii_core::sprite_px;
use kawaii_core::test_panda::render_test_panda;
use windows::core::{w, Error, Result};
use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HWND};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SM_CXDRAG, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE,
};

use super::layered::LayeredSurface;
use super::window::{self, COMPANION_CLASS};

/// Length of the "boop" squash after a click.
const SQUASH_TIME: Duration = Duration::from_millis(240);

#[derive(Clone, Copy, Debug)]
struct Grab {
    /// Where on the sprite it was grabbed, as fractions of its size (survives DPI changes).
    fx: f32,
    fy: f32,
}

#[derive(Clone, Copy, Debug)]
enum Pointer {
    Idle,
    Pressed { at: Point, grab: Grab },
    Dragging { grab: Grab },
}

pub struct Companion {
    hwnd: HWND,
    surface: LayeredSurface,
    rest_frame: Bitmap,
    dpi: u32,
    /// Bottom-centre of the sprite, in screen pixels.
    foot: Point,
    visible: bool,
    pointer: Pointer,
    squash_started: Option<Instant>,
}

impl Companion {
    pub fn create(instance: HINSTANCE, monitors: &MonitorMap) -> Result<Self> {
        let monitor = monitors
            .primary()
            .ok_or_else(|| Error::new(E_FAIL, "Windows reported no monitors"))?;
        let dpi = monitor.dpi;
        let size = sprite_px(dpi);
        let foot = home_position(monitor, size);
        let hwnd = window::create_layered(
            instance,
            COMPANION_CLASS,
            w!("KawaiiDesk companion"),
            WINDOW_EX_STYLE(0),
            origin_for(foot, size),
            size,
            size,
        )?;
        let surface = match LayeredSurface::new(size, size) {
            Ok(s) => s,
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let mut companion = Self {
            hwnd,
            surface,
            rest_frame: render_test_panda(size, 0.0),
            dpi,
            foot,
            visible: false,
            pointer: Pointer::Idle,
            squash_started: None,
        };
        companion.surface.upload(&companion.rest_frame);
        companion.set_visible(true)?;
        Ok(companion)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn size(&self) -> u32 {
        self.rest_frame.width()
    }

    pub fn is_dragging(&self) -> bool {
        matches!(self.pointer, Pointer::Dragging { .. })
    }

    pub fn report(&self, monitors: &MonitorMap) -> CompanionReport {
        CompanionReport {
            visible: self.visible,
            dragging: self.is_dragging(),
            foot: self.foot,
            size_px: self.size(),
            monitor: monitors.for_foot(self.foot).map(|m| m.number),
            scale_percent: (self.dpi * 100 + BASE_DPI / 2) / BASE_DPI,
        }
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        if visible == self.visible {
            return Ok(());
        }
        if visible {
            self.present()?;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.raise();
        } else {
            self.pointer = Pointer::Idle;
            self.release_capture();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.visible = visible;
        Ok(())
    }

    /// Puts the companion back on the primary monitor's taskbar and shows it.
    pub fn go_home(&mut self, monitors: &MonitorMap) -> Result<()> {
        let Some(primary) = monitors.primary() else {
            return Ok(());
        };
        self.pointer = Pointer::Idle;
        self.release_capture();
        self.set_dpi(primary.dpi)?;
        self.foot = home_position(primary, self.size());
        self.settle(monitors)?;
        self.set_visible(true)?;
        self.raise();
        Ok(())
    }

    /// Keeps the companion completely inside a work area, at that monitor's scale.
    pub fn settle(&mut self, monitors: &MonitorMap) -> Result<()> {
        for _ in 0..3 {
            let size = self.size() as i32;
            let Some(foot) = monitors.rescue(self.foot, size, size) else {
                break;
            };
            self.foot = foot;
            let dpi = monitors.for_foot(foot).map_or(self.dpi, |m| m.dpi);
            if !self.set_dpi(dpi)? {
                break; // size unchanged, position is final
            }
        }
        self.present()
    }

    /// Re-asserts the companion's place at the top of the always-on-top band.
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn pointer_down(&mut self, at: Point) {
        let size = self.size() as f32;
        let origin = origin_for(self.foot, self.size());
        let grab = Grab {
            fx: ((at.x - origin.x) as f32 / size).clamp(0.0, 1.0),
            fy: ((at.y - origin.y) as f32 / size).clamp(0.0, 1.0),
        };
        self.pointer = Pointer::Pressed { at, grab };
    }

    pub fn pointer_move(&mut self, cursor: Point, monitors: &MonitorMap) -> Result<()> {
        match self.pointer {
            Pointer::Pressed { at, grab } => {
                let threshold = drag_threshold(self.dpi);
                if (cursor.x - at.x).abs() > threshold || (cursor.y - at.y).abs() > threshold {
                    self.pointer = Pointer::Dragging { grab };
                    self.squash_started = None;
                    self.follow(cursor, grab, monitors)?;
                }
                Ok(())
            }
            Pointer::Dragging { grab } => self.follow(cursor, grab, monitors),
            Pointer::Idle => Ok(()),
        }
    }

    pub fn pointer_up(&mut self, at: Point, monitors: &MonitorMap, now: Instant) -> Result<()> {
        match std::mem::replace(&mut self.pointer, Pointer::Idle) {
            Pointer::Pressed { .. } => {
                // A click without a drag: a little squash so you can see it registered.
                self.squash_started = Some(now);
                self.frame(now)
            }
            Pointer::Dragging { grab } => {
                self.follow(at, grab, monitors)?;
                self.settle(monitors)
            }
            Pointer::Idle => Ok(()),
        }
    }

    pub fn capture_lost(&mut self, monitors: &MonitorMap) -> Result<()> {
        match std::mem::replace(&mut self.pointer, Pointer::Idle) {
            Pointer::Dragging { .. } => self.settle(monitors),
            _ => Ok(()),
        }
    }

    /// True while an animation needs regular frames.
    pub fn wants_frames(&self) -> bool {
        self.squash_started.is_some()
    }

    /// Renders the next animation frame.
    pub fn frame(&mut self, now: Instant) -> Result<()> {
        let Some(start) = self.squash_started else {
            return Ok(());
        };
        let t = now.saturating_duration_since(start).as_secs_f32() / SQUASH_TIME.as_secs_f32();
        if t >= 1.0 {
            self.squash_started = None;
            self.surface.upload(&self.rest_frame);
        } else {
            let amount = (std::f32::consts::PI * t).sin();
            self.surface.upload(&render_test_panda(self.size(), amount));
        }
        self.present()
    }

    /// Moves the sprite so the grabbed point stays under the cursor, matching the scale of the
    /// monitor under the cursor.
    fn follow(&mut self, cursor: Point, grab: Grab, monitors: &MonitorMap) -> Result<()> {
        let dpi = monitors.at(cursor).map_or(self.dpi, |m| m.dpi);
        let resized = self.set_dpi(dpi)?;
        let size = self.size() as i32;
        let origin = Point::new(
            cursor.x - (grab.fx * size as f32).round() as i32,
            cursor.y - (grab.fy * size as f32).round() as i32,
        );
        self.foot = Point::new(origin.x + size / 2, origin.y + size);
        if resized {
            self.present()
        } else {
            self.move_window()
        }
    }

    /// Switches to the sprite size for `dpi`. Returns whether the size changed.
    fn set_dpi(&mut self, dpi: u32) -> Result<bool> {
        if dpi == self.dpi {
            return Ok(false);
        }
        let size = sprite_px(dpi);
        self.dpi = dpi;
        if size == self.size() {
            return Ok(false);
        }
        self.rest_frame = render_test_panda(size, 0.0);
        self.surface = LayeredSurface::new(size, size)?;
        self.surface.upload(&self.rest_frame);
        self.squash_started = None;
        Ok(true)
    }

    fn present(&self) -> Result<()> {
        self.surface
            .present(self.hwnd, origin_for(self.foot, self.size()))
    }

    fn move_window(&self) -> Result<()> {
        let o = origin_for(self.foot, self.size());
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                o.x,
                o.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }
    }

    fn release_capture(&self) {
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }
}

impl Drop for Companion {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Top-left of a `size`-pixel sprite whose bottom-centre is `foot`.
fn origin_for(foot: Point, size: u32) -> Point {
    Point::new(foot.x - size as i32 / 2, foot.y - size as i32)
}

/// Resting spot: three quarters of the way across the monitor, on the taskbar.
fn home_position(m: &Monitor, size: u32) -> Point {
    let x = m.work.left + m.work.width() * 3 / 4;
    let x = x
        .min(m.work.right - size as i32 / 2 - 1)
        .max(m.work.left + size as i32 / 2);
    Point::new(x, m.floor_y())
}

/// Pixels the pointer must travel before a press becomes a drag (Windows' own setting).
fn drag_threshold(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXDRAG, dpi) }.max(2)
}
