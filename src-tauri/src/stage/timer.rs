//! Frame pacing. The default Windows timer tick is ~15.6 ms, too coarse for smooth 60 Hz
//! movement, so the stage waits on a high-resolution waitable timer (Windows 10 1803+),
//! falling back to a normal waitable timer on older systems.

use std::time::{Duration, Instant};

use windows::core::{Error, Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};

pub struct FrameTimer {
    handle: HANDLE,
    high_resolution: bool,
    armed_for: Option<Instant>,
}

impl FrameTimer {
    pub fn new() -> Result<Self> {
        unsafe {
            let high = CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            );
            let (handle, high_resolution) = match high {
                Ok(h) => (h, true),
                Err(_) => (
                    CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0)?,
                    false,
                ),
            };
            if handle.is_invalid() {
                return Err(Error::from_thread());
            }
            Ok(Self {
                handle,
                high_resolution,
                armed_for: None,
            })
        }
    }

    pub fn handle(&self) -> HANDLE {
        self.handle
    }

    pub fn kind(&self) -> &'static str {
        if self.high_resolution {
            "high resolution"
        } else {
            "standard (≈15.6 ms)"
        }
    }

    /// Signals the timer at `deadline` (or disarms it with `None`).
    pub fn arm(&mut self, deadline: Option<Instant>, now: Instant) -> Result<()> {
        if self.armed_for == deadline {
            return Ok(());
        }
        unsafe {
            match deadline {
                None => {
                    CancelWaitableTimer(self.handle)?;
                }
                Some(at) => {
                    // Negative due time = relative, in 100 ns units. Zero would fire immediately anyway.
                    let wait = at
                        .saturating_duration_since(now)
                        .max(Duration::from_micros(100));
                    let due = -((wait.as_nanos() / 100) as i64);
                    SetWaitableTimer(self.handle, &due, 0, None, None, false)?;
                }
            }
        }
        self.armed_for = deadline;
        Ok(())
    }

    /// Call after the timer fired so the next `arm` with the same deadline re-arms it.
    pub fn fired(&mut self) {
        self.armed_for = None;
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
