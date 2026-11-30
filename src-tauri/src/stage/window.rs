//! Window classes and procedures for the stage's layered windows.

use kawaii_core::geom::Point;
use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetMessagePos, LoadCursorW, RegisterClassExW,
    HCURSOR, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, SPI_SETWORKAREA, WINDOW_EX_STYLE,
    WM_CAPTURECHANGED, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETTINGCHANGE, WNDCLASSEXW, WNDPROC, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::events::{self, WinEvent};

pub const COMPANION_CLASS: PCWSTR = w!("KawaiiDeskCompanion");
pub const OVERLAY_CLASS: PCWSTR = w!("KawaiiDeskOverlay");

pub fn register_classes(instance: HINSTANCE) -> Result<()> {
    unsafe {
        register(
            instance,
            COMPANION_CLASS,
            Some(companion_proc),
            LoadCursorW(None, IDC_HAND)?,
        )?;
        register(
            instance,
            OVERLAY_CLASS,
            Some(overlay_proc),
            LoadCursorW(None, IDC_ARROW)?,
        )?;
    }
    Ok(())
}

unsafe fn register(
    instance: HINSTANCE,
    name: PCWSTR,
    proc: WNDPROC,
    cursor: HCURSOR,
) -> Result<()> {
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc,
        hInstance: instance,
        hCursor: cursor,
        lpszClassName: name,
        ..Default::default()
    };
    if RegisterClassExW(&class) == 0 {
        let err = Error::from_thread();
        if err.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
            return Err(err);
        }
    }
    Ok(())
}

/// Creates a hidden borderless layered window that floats above apps, stays out of the
/// taskbar and Alt-Tab, and never takes keyboard focus.
pub fn create_layered(
    instance: HINSTANCE,
    class: PCWSTR,
    title: PCWSTR,
    extra_style: WINDOW_EX_STYLE,
    origin: Point,
    width: u32,
    height: u32,
) -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra_style,
            class,
            title,
            WS_POPUP,
            origin.x,
            origin.y,
            width as i32,
            height as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// Cursor position in physical screen pixels.
pub fn cursor_pos() -> Result<Point> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p)? };
    Ok(Point::new(p.x, p.y))
}

/// Cursor position recorded with the message being processed.
fn message_pos() -> Point {
    let packed = unsafe { GetMessagePos() };
    Point::new(
        (packed & 0xFFFF) as u16 as i16 as i32,
        (packed >> 16) as u16 as i16 as i32,
    )
}

unsafe extern "system" fn companion_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        // Clicking the companion must never steal focus from the app the user is typing in.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            events::push(WinEvent::PointerDown(message_pos()));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            events::push(WinEvent::PointerMove);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            events::push(WinEvent::PointerUp(message_pos()));
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            events::push(WinEvent::CaptureLost);
            LRESULT(0)
        }
        _ => display_aware_default(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => display_aware_default(hwnd, msg, wparam, lparam),
    }
}

/// Turns display/DPI/work-area notifications into a `DisplayChanged` event.
unsafe fn display_aware_default(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE => {
            events::push(WinEvent::DisplayChanged);
            LRESULT(0)
        }
        // We size our windows ourselves, so the suggested rectangle is ignored.
        WM_DPICHANGED => {
            events::push(WinEvent::DisplayChanged);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wparam.0 as u32 == SPI_SETWORKAREA.0 {
                events::push(WinEvent::DisplayChanged);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
