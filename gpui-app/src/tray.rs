//! Minimize to tray, and the controller's Home (Guide) button while the window
//! is in the tray. Windows only.
//!
//! The window is hidden with `SW_HIDE` and a notification-area icon stands in
//! for it. The window comes back from three places: a click on the icon, its
//! menu, or a Home press. A background thread watches Home through the
//! undocumented `XInputGetStateEx` (ordinal 100), because the public
//! `XInputGetState` hides the Guide button and the UI poll loop does not run
//! for a hidden window.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Threading::{AttachThreadInput, GetCurrentThreadId},
        },
        UI::{
            Input::XboxController::XINPUT_STATE,
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, BringWindowToTop, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
                DestroyMenu, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
                HWND_MESSAGE, IDI_APPLICATION, IMAGE_ICON, IsIconic, LR_DEFAULTCOLOR, LoadIconW,
                LoadImageW, MF_STRING, PostMessageW, RegisterClassW, SW_HIDE, SW_RESTORE, SW_SHOW,
                SetForegroundWindow, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
                WNDCLASSW,
            },
        },
    },
    core::{PCSTR, PCWSTR, w},
};

/// Guide (Xbox / Home) bit reported by `XInputGetStateEx` only.
const XINPUT_GUIDE: u16 = 0x0400;
const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const MENU_OPEN: i32 = 1;
const MENU_QUIT: i32 = 2;

/// Strings for the tray icon and its menu, in the current language.
#[derive(Clone, Debug, Default)]
pub struct Labels {
    pub open: String,
    pub quit: String,
    pub tip: String,
}

static IN_TRAY: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
static ICON_SHOWN: AtomicBool = AtomicBool::new(false);
/// The main window's HWND, stored when it is hidden.
static MAIN: AtomicIsize = AtomicIsize::new(0);
/// Hidden message-only window that receives the icon's mouse messages.
static MESSAGE_WINDOW: AtomicIsize = AtomicIsize::new(0);
static LABELS: Mutex<Option<Labels>> = Mutex::new(None);

/// Remembers the main window so `restore` can bring it back from a plain
/// minimize too, not only from the tray.
pub fn remember_window(hwnd: isize) {
    MAIN.store(hwnd, Ordering::SeqCst);
}

pub fn in_tray() -> bool {
    IN_TRAY.load(Ordering::SeqCst)
}

/// True once after "Quit" was chosen from the tray menu. The UI thread then exits.
pub fn take_quit() -> bool {
    QUIT.swap(false, Ordering::SeqCst)
}

/// Shows the tray icon, then hides the main window. `hwnd` is the GPUI window's
/// handle. Returns false, leaving the window visible, if no icon could be added:
/// a hidden window with no icon would have no way back.
pub fn hide(hwnd: isize, labels: Labels) -> bool {
    MAIN.store(hwnd, Ordering::SeqCst);
    *LABELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(labels);
    if !add_icon() {
        return false;
    }
    IN_TRAY.store(true, Ordering::SeqCst);
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut c_void), SW_HIDE);
    }
    true
}

/// Shows the window again and brings it to the front. Safe from any thread.
pub fn restore() {
    IN_TRAY.store(false, Ordering::SeqCst);
    let hwnd = HWND(MAIN.load(Ordering::SeqCst) as *mut c_void);
    if !hwnd.0.is_null() {
        unsafe {
            let command = if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(hwnd, command);
            bring_to_front(hwnd);
        }
    }
    remove_icon();
}

/// Removes the tray icon. Called on every exit path so no stale icon is left behind.
pub fn remove_icon() {
    if !ICON_SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    let message = HWND(MESSAGE_WINDOW.load(Ordering::SeqCst) as *mut c_void);
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: message,
        uID: ICON_ID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

/// Ends the app through GPUI after removing the tray icon.
pub fn quit(cx: &mut gpui::App) {
    remove_icon();
    cx.quit();
}

/// Starts the thread that restores the window when Home is pressed in the tray,
/// or while the window is minimized with no tracked game running. It sleeps
/// while the window is shown, so it costs nothing in normal use.
pub fn spawn_home_watch() {
    thread::spawn(|| {
        let Some(get_state) = xinput_get_state_ex() else {
            return;
        };
        // `None` until the first sample in tray mode, so a Home press that was
        // already held when the window was hidden does not restore it at once.
        let mut previous: Option<bool> = None;
        loop {
            if !in_tray() && !crate::padmouse::home_restore_armed() {
                previous = None;
                thread::sleep(Duration::from_millis(120));
                continue;
            }
            let down = (0..4u32).any(|slot| {
                let mut state = XINPUT_STATE::default();
                let ok = unsafe { get_state(slot, &mut state) } == 0;
                ok && state.Gamepad.wButtons.0 & XINPUT_GUIDE != 0
            });
            // Act on the press, not the held state, so one press brings it back once.
            if let Some(was_down) = previous
                && down
                && !was_down
            {
                restore();
            }
            previous = Some(down);
            thread::sleep(Duration::from_millis(30));
        }
    });
}

type GetStateEx = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

/// `XInputGetStateEx` by ordinal 100, from whichever XInput DLL is present.
fn xinput_get_state_ex() -> Option<GetStateEx> {
    unsafe {
        for dll in [w!("xinput1_4.dll"), w!("xinput1_3.dll")] {
            let Ok(module) = LoadLibraryW(dll) else {
                continue;
            };
            // GetProcAddress takes an ordinal in the low word of the name pointer.
            if let Some(proc) = GetProcAddress(module, PCSTR(100usize as *const u8)) {
                return Some(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    GetStateEx,
                >(proc));
            }
        }
        None
    }
}

/// Brings `hwnd` to the front. Windows only lets the foreground process hand
/// focus over, so this shares the foreground thread's input for the call.
unsafe fn bring_to_front(hwnd: HWND) {
    unsafe {
        let foreground = GetForegroundWindow();
        let their_thread = GetWindowThreadProcessId(foreground, None);
        let our_thread = GetCurrentThreadId();
        let attached = their_thread != 0
            && their_thread != our_thread
            && AttachThreadInput(our_thread, their_thread, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(our_thread, their_thread, false);
        }
    }
}

fn add_icon() -> bool {
    let Some(message) = message_window() else {
        return false;
    };
    let labels = current_labels();
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: message,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: tray_icon(),
        ..Default::default()
    };
    for (slot, unit) in data
        .szTip
        .iter_mut()
        .take(127)
        .zip(labels.tip.encode_utf16())
    {
        *slot = unit;
    }
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() };
    ICON_SHOWN.store(added, Ordering::SeqCst);
    added
}

/// The app icon is resource 1 (see `app.rc`); fall back to the stock icon.
// `PCWSTR(1 as *const u16)` is MAKEINTRESOURCE(1): the integer is the id, not an address.
#[allow(clippy::manual_dangling_ptr)]
fn tray_icon() -> windows::Win32::UI::WindowsAndMessaging::HICON {
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null())
            .ok()
            .map(|module| HINSTANCE(module.0));
        match LoadImageW(
            instance,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTCOLOR,
        ) {
            Ok(handle) => windows::Win32::UI::WindowsAndMessaging::HICON(handle.0),
            Err(_) => LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        }
    }
}

/// Creates the hidden message window once, on the UI thread.
fn message_window() -> Option<HWND> {
    let existing = MESSAGE_WINDOW.load(Ordering::SeqCst);
    if existing != 0 {
        return Some(HWND(existing as *mut c_void));
    }
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(PCWSTR::null()).ok()?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: instance,
            lpszClassName: w!("GSpotTrayWindow"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("GSpotTrayWindow"),
            w!("G-Spot tray"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
        .ok()?;
        MESSAGE_WINDOW.store(window.0 as isize, Ordering::SeqCst);
        Some(window)
    }
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_TRAY {
        // Without NOTIFYICON_VERSION 4 the mouse message arrives in lParam.
        match lparam.0 as u32 {
            WM_LBUTTONUP => restore(),
            WM_RBUTTONUP => unsafe { show_menu(hwnd) },
            _ => {}
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe fn show_menu(owner: HWND) {
    unsafe {
        let labels = current_labels();
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let open = wide(&labels.open);
        let quit = wide(&labels.quit);
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN as usize, PCWSTR(open.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, PCWSTR(quit.as_ptr()));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // The menu only dismisses properly when its owner is the foreground window.
        let _ = SetForegroundWindow(owner);
        let choice = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            owner,
            None,
        )
        .0;
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match choice {
            MENU_OPEN => restore(),
            MENU_QUIT => {
                QUIT.store(true, Ordering::SeqCst);
                restore();
            }
            _ => {}
        }
    }
}

fn current_labels() -> Labels {
    LABELS
        .lock()
        .ok()
        .and_then(|labels| labels.clone())
        .unwrap_or_default()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
