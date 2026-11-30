//! Plain-text diagnostics report (copied to the clipboard from the tray menu).

use std::fmt;
use std::time::Duration;

use crate::geom::Point;
use crate::monitors::{count_surfaces, Monitor, Surface, SurfaceKind};

#[derive(Clone, Debug)]
pub struct CompanionReport {
    pub name: String,
    pub visible: bool,
    /// What it is doing ("walking", "sleeping", …).
    pub activity: &'static str,
    pub clip: &'static str,
    pub facing_left: bool,
    pub foot: Point,
    pub size_px: u32,
    pub monitor: Option<usize>,
    pub scale_percent: u32,
}

#[derive(Clone, Debug)]
pub struct Diagnostics {
    pub version: String,
    pub arch: String,
    pub uptime: Duration,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub cpu_time: Duration,
    pub cpu_percent_average: f64,
    /// Since the previous report, if there was one.
    pub cpu_percent_recent: Option<(f64, Duration)>,
    pub logical_cpus: u32,
    pub wakeups_total: u64,
    pub wakeups_recent: usize,
    pub wakeup_window: Duration,
    pub mean_busy: Duration,
    pub frame_timer: &'static str,
    pub companion: CompanionReport,
    pub debug_overlay: bool,
    pub monitors: Vec<Monitor>,
    pub surfaces: Vec<Surface>,
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn hms(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "KawaiiDesk diagnostics — v{} ({})",
            self.version, self.arch
        )?;
        writeln!(f, "Uptime: {}", hms(self.uptime))?;
        match self.cpu_percent_recent {
            Some((p, over)) => writeln!(
                f,
                "CPU: {p:.2} % over the last {} · {:.2} % average since start · {:.2} s CPU time · {} logical CPUs",
                hms(over),
                self.cpu_percent_average,
                self.cpu_time.as_secs_f64(),
                self.logical_cpus
            )?,
            None => writeln!(
                f,
                "CPU: {:.2} % average since start · {:.2} s CPU time · {} logical CPUs (copy again later for a recent figure)",
                self.cpu_percent_average,
                self.cpu_time.as_secs_f64(),
                self.logical_cpus
            )?,
        }
        writeln!(
            f,
            "Memory: working set {:.1} MB · private {:.1} MB",
            mb(self.working_set_bytes),
            mb(self.private_bytes)
        )?;
        writeln!(
            f,
            "Stage loop: {} wake-ups in the last {} s · {} total · {:.3} ms busy per wake-up · frame timer: {}",
            self.wakeups_recent,
            self.wakeup_window.as_secs(),
            self.wakeups_total,
            self.mean_busy.as_secs_f64() * 1000.0,
            self.frame_timer
        )?;
        let c = &self.companion;
        let state = if c.visible { c.activity } else { "hidden" };
        let on = c
            .monitor
            .map(|n| format!("monitor {n}"))
            .unwrap_or_else(|| "no monitor".into());
        writeln!(
            f,
            "Companion: {} is {state} (clip '{}', facing {}) · feet at ({}, {}) · {} px on {on} ({} %)",
            c.name,
            c.clip,
            if c.facing_left { "left" } else { "right" },
            c.foot.x,
            c.foot.y,
            c.size_px,
            c.scale_percent
        )?;
        writeln!(
            f,
            "Debug overlay: {}",
            if self.debug_overlay { "on" } else { "off" }
        )?;
        writeln!(f, "Monitors ({}):", self.monitors.len())?;
        for m in &self.monitors {
            writeln!(
                f,
                "  {}. {}{} · bounds ({}, {}) {}×{} · work ({}, {}) {}×{} · {} dpi ({} %)",
                m.number,
                if m.device_name.is_empty() {
                    "?"
                } else {
                    &m.device_name
                },
                if m.primary { " (primary)" } else { "" },
                m.bounds.left,
                m.bounds.top,
                m.bounds.width(),
                m.bounds.height(),
                m.work.left,
                m.work.top,
                m.work.width(),
                m.work.height(),
                m.dpi,
                m.scale_percent()
            )?;
        }
        let counts = count_surfaces(&self.surfaces);
        let n = |k: SurfaceKind| {
            counts
                .iter()
                .find(|(kind, _)| *kind == k)
                .map(|(_, c)| *c)
                .unwrap_or(0)
        };
        writeln!(
            f,
            "Surfaces: {} floor · {} ceiling · {} wall · {} open edge",
            n(SurfaceKind::Floor),
            n(SurfaceKind::Ceiling),
            n(SurfaceKind::WallLeft) + n(SurfaceKind::WallRight),
            n(SurfaceKind::Passage)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitors::{fixtures::*, MonitorMap};

    #[test]
    fn report_contains_the_numbers_needed_for_the_phase_gate() {
        let map = MonitorMap::new(vec![laptop()]);
        let d = Diagnostics {
            version: "0.2.0".into(),
            arch: "x86_64".into(),
            uptime: Duration::from_secs(3725),
            working_set_bytes: 20 * 1024 * 1024,
            private_bytes: 9 * 1024 * 1024,
            cpu_time: Duration::from_millis(420),
            cpu_percent_average: 0.01,
            cpu_percent_recent: Some((0.0, Duration::from_secs(60))),
            logical_cpus: 8,
            wakeups_total: 120,
            wakeups_recent: 0,
            wakeup_window: Duration::from_secs(10),
            mean_busy: Duration::from_micros(50),
            frame_timer: "high resolution",
            companion: CompanionReport {
                name: "Bao".into(),
                visible: true,
                activity: "sleeping",
                clip: "sleep",
                facing_left: true,
                foot: Point::new(1440, 1040),
                size_px: 128,
                monitor: Some(1),
                scale_percent: 100,
            },
            debug_overlay: false,
            monitors: map.monitors().to_vec(),
            surfaces: map.surfaces(),
        };
        let text = d.to_string();
        assert!(text.contains("Uptime: 01:02:05"));
        assert!(text.contains("CPU: 0.00 % over the last 00:01:00"));
        assert!(text.contains("working set 20.0 MB"));
        assert!(text.contains("0 wake-ups in the last 10 s"));
        assert!(text.contains("Bao is sleeping (clip 'sleep', facing left) · feet at (1440, 1040) · 128 px on monitor 1 (100 %)"));
        assert!(text.contains(
            "1. ? (primary) · bounds (0, 0) 1920×1080 · work (0, 0) 1920×1040 · 96 dpi (100 %)"
        ));
        assert!(text.contains("Surfaces: 1 floor · 1 ceiling · 2 wall · 0 open edge"));
    }
}
