//! Small Windows helpers that are not specific to the stage.

pub mod clipboard;
pub mod process;

use windows::core::{w, HSTRING};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};

/// Shows a blocking error dialog. Used when the app cannot start or hits a fatal error,
/// because release builds have no console.
pub fn error_box(message: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("KawaiiDesk"),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}
