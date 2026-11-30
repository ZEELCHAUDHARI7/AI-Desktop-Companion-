//! KawaiiDesk — an AI desktop companion for Windows.
//!
//! Phase 2: a tray app plus the native "stage" thread that shows one companion in a
//! per-pixel-transparent, click-through, always-on-top window you can drag between monitors.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("KawaiiDesk targets Windows 10 and 11 only.");

mod stage;
mod sys;
mod tray;

use std::sync::Mutex;

use tauri::{Manager, RunEvent};

/// The running stage, reachable from tray handlers.
pub struct StageState(pub Mutex<Option<stage::StageHandle>>);

fn main() {
    install_panic_dialog();

    let app = tauri::Builder::default()
        .setup(|app| {
            let tray = tray::create(app)?;
            let stage = stage::spawn(tray.notifier()).map_err(|e| {
                sys::error_box(&format!("KawaiiDesk could not start.\n\n{e}"));
                e
            })?;
            app.manage(StageState(Mutex::new(Some(stage))));
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            sys::error_box(&format!("KawaiiDesk could not start.\n\n{e}"));
            std::process::exit(1);
        });

    app.run(|app, event| match event {
        // There are no app windows; stay alive in the tray until "Quit" (which passes a code).
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<StageState>() {
                let handle = state.0.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(stage) = handle {
                    stage.shutdown();
                }
            }
        }
        _ => {}
    });
}

/// Release builds have no console, so show panics in a dialog as well as on stderr.
fn install_panic_dialog() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        sys::error_box(&format!(
            "KawaiiDesk hit an unexpected error on the '{name}' thread.\n\n{info}"
        ));
    }));
}
