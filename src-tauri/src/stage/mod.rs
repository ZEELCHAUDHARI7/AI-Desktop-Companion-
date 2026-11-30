//! The Stage: a dedicated thread that owns every companion window and its message loop.
//!
//! The Tauri main thread talks to it only through [`StageHandle::send`]; the stage talks back
//! through a [`Notifier`] callback. The stage sleeps until input, a command or a timer
//! deadline arrives, so it costs nothing while nothing is happening.

mod companion;
mod events;
mod layered;
mod monitors;
mod overlay;
mod runtime;
mod text;
mod timer;
mod window;

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows::Win32::Foundation::{LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, PostThreadMessageW,
    TranslateMessage, MSG, MWMO_INPUTAVAILABLE, PM_NOREMOVE, PM_REMOVE, QS_ALLINPUT, WM_APP,
    WM_QUIT, WM_USER,
};

use runtime::Stage;

/// Requests from the app (tray menu) to the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    SetCompanionVisible(bool),
    SetDebugOverlay(bool),
    BringCompanionHome,
    CopyDiagnostics,
    Shutdown,
}

/// Things the stage reports back to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    DiagnosticsCopied,
    Error(String),
}

pub type Notifier = Box<dyn Fn(Notice) + Send + 'static>;

/// Thread message that only wakes the loop so it drains the command channel.
const WM_APP_WAKE: u32 = WM_APP + 1;

pub struct StageHandle {
    commands: Sender<Command>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl StageHandle {
    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_APP_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Asks the stage to close its windows and waits for the thread to finish.
    pub fn shutdown(mut self) {
        self.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Starts the stage thread and waits until its windows exist.
pub fn spawn(pack: kawaii_core::pack::Pack, notify: Notifier) -> Result<StageHandle, String> {
    let (commands, inbox) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("kawaii-stage".into())
        .spawn(move || run(pack, inbox, ready_tx, notify))
        .map_err(|e| format!("could not start the stage thread: {e}"))?;
    match ready_rx.recv() {
        Ok(Ok(thread_id)) => Ok(StageHandle {
            commands,
            thread_id,
            thread: Some(thread),
        }),
        Ok(Err(message)) => {
            let _ = thread.join();
            Err(message)
        }
        Err(_) => {
            let _ = thread.join();
            Err("the stage thread stopped during start-up".into())
        }
    }
}

fn run(
    pack: kawaii_core::pack::Pack,
    inbox: Receiver<Command>,
    ready: Sender<Result<u32, String>>,
    notify: Notifier,
) {
    // Physical pixels everywhere on this thread, whatever the monitor's scale.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    // Create the thread's message queue before anyone posts to it.
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }

    let mut stage = match Stage::new(pack, notify) {
        Ok(stage) => stage,
        Err(e) => {
            let _ = ready.send(Err(format!("could not create the companion window: {e}")));
            return;
        }
    };
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    drop(ready);

    loop {
        stage.arm_timer(Instant::now());
        let handles = [stage.timer_handle()];
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if woke == WAIT_OBJECT_0 {
            stage.timer_fired();
        }
        let started = Instant::now();

        let mut quit = false;
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    quit = true;
                    break;
                }
                if msg.hwnd.is_invalid() && msg.message == WM_APP_WAKE {
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        stage.handle_events(events::drain(), started);
        loop {
            match inbox.try_recv() {
                Ok(command) => stage.handle_command(command, started),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    stage.request_shutdown();
                    break;
                }
            }
        }
        if quit || stage.is_shutting_down() {
            break;
        }
        stage.tick(Instant::now());
        stage.record_wake(started, started.elapsed());
    }
    // Dropping the stage destroys its windows on the thread that created them.
    drop(stage);
}
