//! Lightweight loop statistics used to prove the stage sleeps when nothing happens.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Counts loop wake-ups overall and within a recent window.
#[derive(Debug)]
pub struct WakeStats {
    total: u64,
    busy: Duration,
    recent: VecDeque<Instant>,
    window: Duration,
}

impl WakeStats {
    pub fn new(window: Duration) -> Self {
        Self {
            total: 0,
            busy: Duration::ZERO,
            recent: VecDeque::new(),
            window,
        }
    }

    /// Records one wake-up at `at` that kept the thread busy for `busy`.
    pub fn record(&mut self, at: Instant, busy: Duration) {
        self.total += 1;
        self.busy += busy;
        self.recent.push_back(at);
        self.trim(at);
    }

    /// Wake-ups within the window ending at `now`.
    pub fn recent(&mut self, now: Instant) -> usize {
        self.trim(now);
        self.recent.len()
    }

    pub fn window(&self) -> Duration {
        self.window
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    /// Mean busy time per wake-up.
    pub fn mean_busy(&self) -> Duration {
        if self.total == 0 {
            Duration::ZERO
        } else {
            self.busy / self.total.min(u32::MAX as u64) as u32
        }
    }

    fn trim(&mut self, now: Instant) {
        while let Some(&front) = self.recent.front() {
            if now.saturating_duration_since(front) > self.window {
                self.recent.pop_front();
            } else {
                break;
            }
        }
    }
}

/// Percentage of the whole machine's CPU used, like Task Manager's CPU column.
pub fn cpu_percent(cpu_used: Duration, wall: Duration, logical_cpus: u32) -> f64 {
    let denom = wall.as_secs_f64() * logical_cpus.max(1) as f64;
    if denom <= 0.0 {
        0.0
    } else {
        cpu_used.as_secs_f64() / denom * 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_window_drops_old_wakeups() {
        let t0 = Instant::now();
        let mut s = WakeStats::new(Duration::from_secs(10));
        s.record(t0, Duration::from_micros(100));
        s.record(t0 + Duration::from_secs(5), Duration::from_micros(300));
        assert_eq!(s.recent(t0 + Duration::from_secs(6)), 2);
        assert_eq!(s.recent(t0 + Duration::from_secs(12)), 1);
        assert_eq!(s.recent(t0 + Duration::from_secs(30)), 0);
        assert_eq!(s.total(), 2);
        assert_eq!(s.mean_busy(), Duration::from_micros(200));
    }

    #[test]
    fn cpu_percent_matches_task_manager_semantics() {
        // One core fully busy for 1 s on an 8-thread machine = 12.5 %.
        assert!(
            (cpu_percent(Duration::from_secs(1), Duration::from_secs(1), 8) - 12.5).abs() < 1e-9
        );
        assert_eq!(cpu_percent(Duration::from_secs(1), Duration::ZERO, 8), 0.0);
    }
}
