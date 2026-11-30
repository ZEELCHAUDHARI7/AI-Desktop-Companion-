//! Stage state: owns every window on the stage thread and reacts to input, commands and time.

use std::time::{Duration, Instant};

use kawaii_core::diagnostics::Diagnostics;
use kawaii_core::monitors::MonitorMap;
use kawaii_core::stats::{cpu_percent, WakeStats};
use windows::core::Result;
use windows::Win32::Foundation::{HANDLE, HINSTANCE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use super::companion::Companion;
use super::events::WinEvent;
use super::overlay::DebugOverlay;
use super::timer::FrameTimer;
use super::{monitors, window, Command, Notice, Notifier};
use crate::sys::{clipboard, process};

/// Display notifications arrive in bursts; wait this long for them to settle.
const DISPLAY_SETTLE: Duration = Duration::from_millis(400);
/// 60 Hz.
const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);

pub struct Stage {
    instance: HINSTANCE,
    monitors: MonitorMap,
    companion: Companion,
    overlay: Option<DebugOverlay>,
    overlay_wanted: bool,
    displays_dirty_at: Option<Instant>,
    next_frame: Option<Instant>,
    timer: FrameTimer,
    stats: WakeStats,
    last_report: Option<(Instant, Duration)>,
    notify: Notifier,
    shutdown: bool,
}

impl Stage {
    pub fn new(notify: Notifier) -> Result<Self> {
        let instance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
        window::register_classes(instance)?;
        let monitors = monitors::enumerate();
        let mut companion = Companion::create(instance, &monitors)?;
        companion.settle(&monitors)?;
        Ok(Self {
            instance,
            monitors,
            companion,
            overlay: None,
            overlay_wanted: false,
            displays_dirty_at: None,
            next_frame: None,
            timer: FrameTimer::new()?,
            stats: WakeStats::new(Duration::from_secs(10)),
            last_report: None,
            notify,
            shutdown: false,
        })
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutdown
    }

    pub fn request_shutdown(&mut self) {
        self.shutdown = true;
    }

    pub fn timer_handle(&self) -> HANDLE {
        self.timer.handle()
    }

    pub fn timer_fired(&mut self) {
        self.timer.fired();
    }

    /// Arms the frame timer for the next thing that needs doing, or disarms it.
    pub fn arm_timer(&mut self, now: Instant) {
        let deadline = [self.displays_dirty_at, self.next_frame]
            .into_iter()
            .flatten()
            .min();
        let result = self.timer.arm(deadline, now);
        self.report(result, "frame timer");
    }

    pub fn record_wake(&mut self, at: Instant, busy: Duration) {
        self.stats.record(at, busy);
    }

    pub fn handle_command(&mut self, command: Command, now: Instant) {
        let result = match command {
            Command::SetCompanionVisible(visible) => self.companion.set_visible(visible),
            Command::SetDebugOverlay(on) => {
                self.overlay_wanted = on;
                self.sync_overlay()
            }
            Command::BringCompanionHome => self.companion.go_home(&self.monitors),
            Command::CopyDiagnostics => self.copy_diagnostics(now),
            Command::Shutdown => {
                self.shutdown = true;
                Ok(())
            }
        };
        self.report(result, "tray command");
    }

    pub fn handle_events(&mut self, events: Vec<WinEvent>, now: Instant) {
        // Mouse moves are coalesced: only the latest cursor position matters.
        let mut pending_move = false;
        for event in events {
            if pending_move && event != WinEvent::PointerMove {
                pending_move = false;
                let result = self.pointer_moved();
                self.report(result, "drag");
            }
            let result = match event {
                WinEvent::PointerDown(at) => {
                    self.companion.pointer_down(at);
                    Ok(())
                }
                WinEvent::PointerMove => {
                    pending_move = true;
                    Ok(())
                }
                WinEvent::PointerUp(at) => self.companion.pointer_up(at, &self.monitors, now),
                WinEvent::CaptureLost => self.companion.capture_lost(&self.monitors),
                WinEvent::DisplayChanged => {
                    self.displays_dirty_at = Some(now + DISPLAY_SETTLE);
                    Ok(())
                }
            };
            self.report(result, "input");
        }
        if pending_move {
            let result = self.pointer_moved();
            self.report(result, "drag");
        }
    }

    /// Runs whatever is due at `now`.
    pub fn tick(&mut self, now: Instant) {
        if self.displays_dirty_at.is_some_and(|t| now >= t) {
            self.displays_dirty_at = None;
            let result = self.refresh_displays();
            self.report(result, "display change");
        }

        if !self.companion.wants_frames() {
            self.next_frame = None;
            return;
        }
        match self.next_frame {
            None => self.next_frame = Some(now + FRAME_INTERVAL),
            Some(due) if now >= due => {
                let result = self.companion.frame(now);
                self.report(result, "animation");
                self.next_frame = self
                    .companion
                    .wants_frames()
                    .then(|| (due + FRAME_INTERVAL).max(now));
            }
            Some(_) => {}
        }
    }

    fn pointer_moved(&mut self) -> Result<()> {
        let cursor = window::cursor_pos()?;
        self.companion.pointer_move(cursor, &self.monitors)
    }

    fn refresh_displays(&mut self) -> Result<()> {
        let fresh = monitors::enumerate();
        if fresh.is_empty() || fresh == self.monitors {
            return Ok(());
        }
        self.monitors = fresh;
        if !self.companion.is_dragging() {
            self.companion.settle(&self.monitors)?;
        }
        if self.overlay.take().is_some() {
            self.sync_overlay()?;
        }
        Ok(())
    }

    fn sync_overlay(&mut self) -> Result<()> {
        match (self.overlay_wanted, self.overlay.is_some()) {
            (true, false) => {
                self.overlay = Some(DebugOverlay::create(self.instance, &self.monitors)?);
                self.companion.raise();
            }
            (false, true) => self.overlay = None,
            _ => {}
        }
        Ok(())
    }

    fn copy_diagnostics(&mut self, now: Instant) -> Result<()> {
        let text = self.diagnostics(now).to_string();
        clipboard::set_text(self.companion.hwnd(), &text)?;
        (self.notify)(Notice::DiagnosticsCopied);
        Ok(())
    }

    fn diagnostics(&mut self, now: Instant) -> Diagnostics {
        let sample = process::sample();
        let cpus = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let recent = self.last_report.map(|(at, cpu)| {
            let wall = now.saturating_duration_since(at);
            (
                cpu_percent(sample.cpu_time.saturating_sub(cpu), wall, cpus),
                wall,
            )
        });
        self.last_report = Some((now, sample.cpu_time));
        Diagnostics {
            version: env!("CARGO_PKG_VERSION").to_string(),
            arch: std::env::consts::ARCH.to_string(),
            uptime: sample.uptime,
            working_set_bytes: sample.working_set,
            private_bytes: sample.private_bytes,
            cpu_time: sample.cpu_time,
            cpu_percent_average: cpu_percent(sample.cpu_time, sample.uptime, cpus),
            cpu_percent_recent: recent,
            logical_cpus: cpus,
            wakeups_total: self.stats.total(),
            wakeups_recent: self.stats.recent(now),
            wakeup_window: self.stats.window(),
            mean_busy: self.stats.mean_busy(),
            frame_timer: self.timer.kind(),
            companion: self.companion.report(&self.monitors),
            debug_overlay: self.overlay.is_some(),
            monitors: self.monitors.monitors().to_vec(),
            surfaces: self.monitors.surfaces(),
        }
    }

    fn report(&self, result: Result<()>, context: &str) {
        if let Err(e) = result {
            let message = format!("{context} failed: {e}");
            eprintln!("[stage] {message}");
            (self.notify)(Notice::Error(message));
        }
    }
}
