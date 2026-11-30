//! The companion window: shows the creature's current animation frame in a per-pixel-alpha
//! layered window, and turns mouse input into grabs, drags, throws and pokes.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use kawaii_core::anim::Clip;
use kawaii_core::creature::{Body, Creature, Facing};
use kawaii_core::diagnostics::CompanionReport;
use kawaii_core::geom::Point;
use kawaii_core::monitors::BASE_DPI;
use kawaii_core::pack::Pack;
use kawaii_core::sprite::Bitmap;
use kawaii_core::world::World;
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

#[derive(Clone, Copy, Debug)]
enum Pointer {
    Idle,
    /// Pressed but not moved far enough to count as a drag yet.
    Pressed {
        at: Point,
        grab: (f32, f32),
    },
    /// `grab` is where on the window it was grabbed, as fractions of the window size.
    Dragging {
        grab: (f32, f32),
    },
}

/// What is currently on screen, to skip redundant uploads and moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    clip: Clip,
    frame: u32,
    facing: Facing,
    height: u32,
    origin: Point,
}

/// Decoded frames for one sprite height. Clips are decoded the first time they are needed.
struct FrameCache {
    height: u32,
    clips: HashMap<Clip, Vec<Bitmap>>,
}

pub struct Companion {
    hwnd: HWND,
    surface: LayeredSurface,
    pack: Pack,
    frames: FrameCache,
    creature: Creature,
    clock: Instant,
    shown: Option<Shown>,
    visible: bool,
    pointer: Pointer,
}

impl Companion {
    pub fn create(instance: HINSTANCE, world: &World, pack: Pack, now: Instant) -> Result<Self> {
        let m = pack.manifest();
        let body = Body {
            width: pack.frame_to_dip(m.body.width),
            height: pack.frame_to_dip(m.body.height),
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
            ^ std::process::id() as u64;
        let creature = Creature::new(pack.clips().clone(), body, seed);
        let height = pack.frame_px(BASE_DPI);
        let width = frame_width(&pack, height);
        let hwnd = window::create_layered(
            instance,
            COMPANION_CLASS,
            w!("KawaiiDesk companion"),
            WINDOW_EX_STYLE(0),
            Point::new(0, 0),
            width,
            height,
        )?;
        let surface = match LayeredSurface::new(width, height) {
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
            pack,
            frames: FrameCache {
                height,
                clips: HashMap::new(),
            },
            creature,
            clock: now,
            shown: None,
            visible: true,
            pointer: Pointer::Idle,
        };
        companion.drop_in(world, None, now);
        companion.render(world, now)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        companion.raise();
        Ok(companion)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn secs(&self, t: Instant) -> f64 {
        t.saturating_duration_since(self.clock).as_secs_f64()
    }

    /// Advances the creature to `now` and redraws if anything visible changed.
    pub fn update(&mut self, world: &World, now: Instant) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        if !matches!(self.pointer, Pointer::Dragging { .. }) {
            self.creature.update(self.secs(now), world);
        }
        self.render(world, now)
    }

    /// When the companion next needs an update; `None` means only input can change anything.
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        if !self.visible {
            return None;
        }
        let at = self.creature.next_deadline(self.secs(now));
        at.is_finite()
            .then(|| self.clock + Duration::from_secs_f64(at.max(0.0)))
    }

    pub fn set_visible(&mut self, visible: bool, world: &World, now: Instant) -> Result<()> {
        if visible == self.visible {
            return Ok(());
        }
        self.visible = visible;
        if visible {
            // Time stood still while hidden: pick up from wherever it was, on solid ground.
            self.creature.world_changed(self.secs(now), world);
            self.shown = None;
            self.render(world, now)?;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.raise();
        } else {
            self.cancel_pointer(world, now);
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        Ok(())
    }

    /// Drops the companion in from the top of the main monitor.
    pub fn go_home(&mut self, world: &World, now: Instant) -> Result<()> {
        self.cancel_pointer(world, now);
        self.drop_in(world, None, now);
        self.set_visible(true, world, now)?;
        self.render(world, now)?;
        self.raise();
        Ok(())
    }

    /// Monitors or work areas changed.
    pub fn world_changed(&mut self, world: &World, now: Instant) -> Result<()> {
        self.creature.world_changed(self.secs(now), world);
        self.render(world, now)
    }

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

    pub fn report(&self, world: &World, now: Instant) -> CompanionReport {
        let foot = self.creature.foot();
        let dpi = world.dpi_at(foot);
        CompanionReport {
            name: self.pack.manifest().name.clone(),
            visible: self.visible,
            activity: self.creature.mode().name(),
            clip: self.creature.view(self.secs(now)).clip.name(),
            facing_left: self.creature.facing() == Facing::Left,
            foot: Point::new(foot.0.round() as i32, foot.1.round() as i32),
            size_px: self.pack.frame_px(dpi),
            monitor: world.monitor_number_at(foot),
            scale_percent: (dpi * 100 + BASE_DPI / 2) / BASE_DPI,
        }
    }

    // ----- mouse -------------------------------------------------------------------------

    pub fn pointer_down(&mut self, at: Point) {
        let Some(shown) = self.shown else { return };
        let (w, h) = (self.surface.width() as f32, self.surface.height() as f32);
        let grab = (
            ((at.x - shown.origin.x) as f32 / w).clamp(0.0, 1.0),
            ((at.y - shown.origin.y) as f32 / h).clamp(0.0, 1.0),
        );
        self.pointer = Pointer::Pressed { at, grab };
    }

    pub fn pointer_move(&mut self, cursor: Point, world: &World, now: Instant) -> Result<()> {
        match self.pointer {
            Pointer::Pressed { at, grab } => {
                let dpi = world.dpi_at(self.creature.foot());
                let threshold = unsafe { GetSystemMetricsForDpi(SM_CXDRAG, dpi) }.max(2);
                if (cursor.x - at.x).abs() > threshold || (cursor.y - at.y).abs() > threshold {
                    self.pointer = Pointer::Dragging { grab };
                    self.creature.grab(self.secs(now));
                    self.follow(cursor, grab, world, now)?;
                }
                Ok(())
            }
            Pointer::Dragging { grab } => self.follow(cursor, grab, world, now),
            Pointer::Idle => Ok(()),
        }
    }

    pub fn pointer_up(&mut self, at: Point, world: &World, now: Instant) -> Result<()> {
        match std::mem::replace(&mut self.pointer, Pointer::Idle) {
            Pointer::Pressed { .. } => {
                self.creature.poke(self.secs(now));
                self.render(world, now)
            }
            Pointer::Dragging { grab } => {
                self.follow(at, grab, world, now)?;
                self.creature.release(self.secs(now), world);
                self.render(world, now)
            }
            Pointer::Idle => Ok(()),
        }
    }

    pub fn capture_lost(&mut self, world: &World, now: Instant) -> Result<()> {
        if matches!(self.pointer, Pointer::Dragging { .. }) {
            self.creature.release(self.secs(now), world);
        }
        self.pointer = Pointer::Idle;
        self.render(world, now)
    }

    fn cancel_pointer(&mut self, world: &World, now: Instant) {
        if matches!(self.pointer, Pointer::Dragging { .. }) {
            self.creature.release(self.secs(now), world);
        }
        self.pointer = Pointer::Idle;
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }

    /// Keeps the grabbed point under the cursor.
    fn follow(
        &mut self,
        cursor: Point,
        grab: (f32, f32),
        world: &World,
        now: Instant,
    ) -> Result<()> {
        let dpi = world.dpi_at(self.creature.foot());
        let height = self.pack.frame_px(dpi);
        let width = frame_width(&self.pack, height);
        let origin = (
            cursor.x as f32 - grab.0 * width as f32,
            cursor.y as f32 - grab.1 * height as f32,
        );
        let (ax, ay) = self.anchor_px(height, self.creature.facing());
        self.creature
            .drag_to((origin.0 + ax, origin.1 + ay), self.secs(now));
        self.render(world, now)
    }

    // ----- drawing -----------------------------------------------------------------------

    fn drop_in(&mut self, world: &World, near: Option<(f32, f32)>, now: Instant) {
        let h = self.pack.frame_to_dip(self.pack.manifest().body.height) * 2.0;
        if let Some(p) = world.spawn_point(near, h) {
            self.creature.drop_at(p, self.secs(now));
        }
    }

    /// The anchor (between the feet) in window pixels, mirrored for left-facing frames.
    fn anchor_px(&self, height: u32, facing: Facing) -> (f32, f32) {
        let f = self.pack.manifest().frame;
        let k = height as f32 / f.height as f32;
        let x = f.anchor[0] as f32 * k;
        let x = match facing {
            Facing::Right => x,
            Facing::Left => frame_width(&self.pack, height) as f32 - x,
        };
        (x, f.anchor[1] as f32 * k)
    }

    fn render(&mut self, world: &World, now: Instant) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let view = self.creature.view(self.secs(now));
        let foot = self.creature.foot();
        let height = self.pack.frame_px(world.dpi_at(foot));
        let (ax, ay) = self.anchor_px(height, view.facing);
        let origin = Point::new((foot.0 - ax).round() as i32, (foot.1 - ay).round() as i32);
        let next = Shown {
            clip: view.clip,
            frame: view.frame,
            facing: view.facing,
            height,
            origin,
        };

        match self.shown {
            Some(prev) if prev == next => return Ok(()),
            Some(prev) if Shown { origin, ..prev } == next => {
                // Same picture, new place.
                unsafe {
                    SetWindowPos(
                        self.hwnd,
                        None,
                        origin.x,
                        origin.y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    )?;
                }
            }
            _ => {
                if self.frames.height != height {
                    self.frames = FrameCache {
                        height,
                        clips: HashMap::new(),
                    };
                }
                if !self.frames.clips.contains_key(&view.clip) {
                    let decoded = self
                        .pack
                        .frames(view.clip, height)
                        .map_err(|e| Error::new(E_FAIL, e))?;
                    self.frames.clips.insert(view.clip, decoded);
                }
                let frame = &self.frames.clips[&view.clip];
                let Some(bitmap) = frame.get(view.frame as usize).or(frame.last()) else {
                    return Err(Error::new(E_FAIL, "animation has no frames"));
                };
                if (self.surface.width(), self.surface.height())
                    != (bitmap.width(), bitmap.height())
                {
                    self.surface = LayeredSurface::new(bitmap.width(), bitmap.height())?;
                }
                self.surface
                    .upload_mirrored(bitmap, view.facing == Facing::Left);
                self.surface.present(self.hwnd, origin)?;
            }
        }
        self.shown = Some(next);
        Ok(())
    }
}

impl Drop for Companion {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn frame_width(pack: &Pack, height: u32) -> u32 {
    let f = pack.manifest().frame;
    ((f.width as u64 * height as u64 + f.height as u64 / 2) / f.height as u64).max(1) as u32
}
