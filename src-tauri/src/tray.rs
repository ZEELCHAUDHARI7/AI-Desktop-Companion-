//! System-tray icon and menu. Every item drives a real stage command.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, Wry};

use kawaii_core::anim::Clip;
use kawaii_core::pack::Pack;

use crate::stage::{Command, Notice, Notifier};
use crate::StageState;

const TRAY_ID: &str = "kawaiidesk";
const ID_SHOW: &str = "show";
const ID_OVERLAY: &str = "overlay";
const ID_HOME: &str = "home";
const ID_DIAGNOSTICS: &str = "diagnostics";
const ID_QUIT: &str = "quit";

/// Menu items the app updates after creation, plus the toggle states we track ourselves
/// (so the check marks stay right whether or not the platform auto-toggles them).
#[derive(Clone)]
pub struct Tray {
    show: CheckMenuItem<Wry>,
    overlay: CheckMenuItem<Wry>,
    diagnostics: MenuItem<Wry>,
    showing: Arc<AtomicBool>,
    overlay_on: Arc<AtomicBool>,
    copies: Arc<AtomicU32>,
    app: AppHandle,
}

pub fn create(app: &App, pack: &Pack) -> tauri::Result<Tray> {
    let show = CheckMenuItem::with_id(app, ID_SHOW, "Show companion", true, true, None::<&str>)?;
    let overlay = CheckMenuItem::with_id(
        app,
        ID_OVERLAY,
        "Debug overlay (floors, walls, ceilings)",
        true,
        false,
        None::<&str>,
    )?;
    let home = MenuItem::with_id(app, ID_HOME, "Bring companion back", true, None::<&str>)?;
    let diagnostics =
        MenuItem::with_id(app, ID_DIAGNOSTICS, "Copy diagnostics", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, ID_QUIT, "Quit KawaiiDesk", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &home,
            &PredefinedMenuItem::separator(app)?,
            &overlay,
            &diagnostics,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let tray = Tray {
        show,
        overlay,
        diagnostics,
        showing: Arc::new(AtomicBool::new(true)),
        overlay_on: Arc::new(AtomicBool::new(false)),
        copies: Arc::new(AtomicU32::new(0)),
        app: app.handle().clone(),
    };

    // The bundled icon when Tauri provides one; otherwise the character's first idle frame.
    let icon = match app.default_window_icon().cloned() {
        Some(icon) => icon,
        None => {
            let frame = pack
                .frames(Clip::Idle, 64)
                .ok()
                .and_then(|f| f.into_iter().next())
                .ok_or_else(|| tauri::Error::AssetNotFound("tray icon".into()))?;
            Image::new_owned(frame.to_straight_rgba(), frame.width(), frame.height())
        }
    };
    let handler = tray.clone();
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("KawaiiDesk")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| handler.on_menu(app, event.id().as_ref()))
        .build(app)?;
    Ok(tray)
}

impl Tray {
    fn on_menu(&self, app: &AppHandle, id: &str) {
        match id {
            ID_SHOW => {
                let on = !self.showing.load(Ordering::SeqCst);
                self.set_showing(on);
                send(app, Command::SetCompanionVisible(on));
            }
            ID_HOME => {
                self.set_showing(true);
                send(app, Command::BringCompanionHome);
            }
            ID_OVERLAY => {
                let on = !self.overlay_on.fetch_xor(true, Ordering::SeqCst);
                let _ = self.overlay.set_checked(on);
                send(app, Command::SetDebugOverlay(on));
            }
            ID_DIAGNOSTICS => send(app, Command::CopyDiagnostics),
            ID_QUIT => app.exit(0),
            _ => {}
        }
    }

    fn set_showing(&self, on: bool) {
        self.showing.store(on, Ordering::SeqCst);
        let _ = self.show.set_checked(on);
    }

    /// Callback the stage uses to report back.
    pub fn notifier(&self) -> Notifier {
        let tray = self.clone();
        Box::new(move |notice| match notice {
            Notice::DiagnosticsCopied => {
                let n = tray.copies.fetch_add(1, Ordering::SeqCst) + 1;
                let label = if n == 1 {
                    "Copy diagnostics (copied ✓)".to_string()
                } else {
                    format!("Copy diagnostics (copied ✓ ×{n})")
                };
                let _ = tray.diagnostics.set_text(label);
            }
            Notice::Error(message) => {
                if let Some(icon) = tray.app.tray_by_id(TRAY_ID) {
                    let _ = icon.set_tooltip(Some(format!("KawaiiDesk — {message}")));
                }
            }
        })
    }
}

fn send(app: &AppHandle, command: Command) {
    if let Some(state) = app.try_state::<StageState>() {
        if let Some(stage) = state.0.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            stage.send(command);
        }
    }
}
