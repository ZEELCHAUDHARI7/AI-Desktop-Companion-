//! Window procedures only *record* what happened; the stage loop handles it afterwards.
//!
//! Win32 calls such as `SetWindowPos` re-enter window procedures synchronously, so handling
//! input directly inside a window procedure would need re-entrant access to the stage state.
//! Queuing events on the stage thread avoids that entirely.

use std::cell::RefCell;

use kawaii_core::geom::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinEvent {
    /// Left button pressed on an opaque pixel of the companion (screen coordinates).
    PointerDown(Point),
    /// Mouse moved over, or while capturing for, the companion.
    PointerMove,
    /// Left button released (screen coordinates).
    PointerUp(Point),
    /// Mouse capture was taken away (Alt-Tab, a system dialog…).
    CaptureLost,
    /// Monitors, work areas or DPI may have changed.
    DisplayChanged,
}

thread_local! {
    static QUEUE: RefCell<Vec<WinEvent>> = const { RefCell::new(Vec::new()) };
}

pub fn push(event: WinEvent) {
    QUEUE.with(|q| q.borrow_mut().push(event));
}

pub fn drain() -> Vec<WinEvent> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}
