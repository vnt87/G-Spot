//! A brief native toast ("G-Spot Cursor is Active") for when the launcher window
//! is minimized and an in-app toast can't be seen. It is a topmost, no-activate,
//! click-through layered window at the bottom-centre of the primary monitor.

use std::cell::RefCell;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateRoundRectRgn,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FF_DONTCARE, FW_SEMIBOLD, FillRect, GetDC,
    GetDeviceCaps, HFONT, LOGPIXELSY, OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics,
    HWND_TOPMOST, KillTimer, LWA_ALPHA, MSG, PostQuitMessage, RegisterClassW, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetLayeredWindowAttributes, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, WM_DESTROY, WM_PAINT, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const TOTAL_MS: u32 = 3000;
const FADE_IN_MS: u32 = 150;
const FADE_OUT_MS: u32 = 450;
const MAX_ALPHA: u32 = 235;
const TIMER_ID: usize = 1;

/// True while a toast is on screen, so a second request doesn't stack another.
static SHOWING: AtomicBool = AtomicBool::new(false);
static REGISTER: Once = Once::new();

struct ToastState {
    text: Vec<u16>,
    font: HFONT,
    started: Instant,
}

thread_local! {
    // One toast window per thread, so its state lives here rather than behind a pointer.
    static STATE: RefCell<Option<ToastState>> = const { RefCell::new(None) };
}

/// Window opacity (0-255) `elapsed_ms` after the toast appears.
pub fn alpha_at(elapsed_ms: u32) -> u8 {
    let level = if elapsed_ms >= TOTAL_MS {
        0
    } else if elapsed_ms < FADE_IN_MS {
        MAX_ALPHA * elapsed_ms / FADE_IN_MS
    } else if elapsed_ms > TOTAL_MS - FADE_OUT_MS {
        MAX_ALPHA * (TOTAL_MS - elapsed_ms) / FADE_OUT_MS
    } else {
        MAX_ALPHA
    };
    level as u8
}

/// Shows `text` for about three seconds, then removes it. Returns at once; a
/// toast already on screen is left alone.
pub fn show_toast(text: &str) {
    if SHOWING.swap(true, Ordering::SeqCst) {
        return;
    }
    let text = text.to_owned();
    let spawned = thread::Builder::new().name("padmouse-toast".into()).spawn(move || {
        run(&text);
        SHOWING.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        SHOWING.store(false, Ordering::SeqCst);
    }
}

fn run(text: &str) {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let instance = HINSTANCE(module.0);
        let class = w!("GSpotPadMouseToast");
        REGISTER.call_once(|| {
            let class_def = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&class_def);
        });

        let mut wide: Vec<u16> = text.encode_utf16().collect();

        // Measure the text with the same font the window will paint with.
        let screen = GetDC(None);
        let dpi = GetDeviceCaps(Some(screen), LOGPIXELSY).max(96);
        let font = CreateFontW(
            -(20 * dpi / 72),
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        );
        let previous = SelectObject(screen, font.into());
        let mut measured = RECT::default();
        DrawTextW(screen, &mut wide, &mut measured, DT_CALCRECT | DT_SINGLELINE);
        SelectObject(screen, previous);
        ReleaseDC(None, screen);

        let pad_x = 28 * dpi / 96;
        let pad_y = 16 * dpi / 96;
        let width = (measured.right - measured.left) + pad_x * 2;
        let height = (measured.bottom - measured.top) + pad_y * 2;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = (screen_w - width) / 2;
        let y = screen_h - height - screen_h / 10;

        STATE.with(|state| {
            *state.borrow_mut() = Some(ToastState { text: wide, font, started: Instant::now() });
        });

        let created = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            class,
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        );
        let Ok(hwnd) = created else {
            let _ = DeleteObject(font.into());
            return;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        let radius = height;
        SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius)), true);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE);
        SetTimer(Some(hwnd), TIMER_ID, 16, None);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = DeleteObject(font.into());
        STATE.with(|state| *state.borrow_mut() = None);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                let elapsed = STATE.with(|state| {
                    state.borrow().as_ref().map(|s| s.started.elapsed().as_millis() as u32)
                });
                match elapsed {
                    Some(ms) if ms < TOTAL_MS => {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha_at(ms), LWA_ALPHA);
                    }
                    _ => {
                        let _ = KillTimer(Some(hwnd), TIMER_ID);
                        let _ = DestroyWindow(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut paint);
                let mut client = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
                let brush = CreateSolidBrush(COLORREF(0x0020_1c1a));
                FillRect(hdc, &client, brush);
                let _ = DeleteObject(brush.into());
                STATE.with(|state| {
                    if let Some(state) = state.borrow_mut().as_mut() {
                        SelectObject(hdc, state.font.into());
                        SetBkMode(hdc, TRANSPARENT);
                        SetTextColor(hdc, COLORREF(0x00f4_f1ee));
                        DrawTextW(
                            hdc,
                            &mut state.text,
                            &mut client,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                });
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_in_holds_then_fades_out() {
        assert_eq!(alpha_at(0), 0);
        assert!(alpha_at(75) > 0 && alpha_at(75) < MAX_ALPHA as u8);
        assert_eq!(alpha_at(1000), MAX_ALPHA as u8);
        assert!(alpha_at(TOTAL_MS - 200) < MAX_ALPHA as u8);
        assert_eq!(alpha_at(TOTAL_MS), 0);
        assert_eq!(alpha_at(TOTAL_MS + 500), 0);
    }
}
