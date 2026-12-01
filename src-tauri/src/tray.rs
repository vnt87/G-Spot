//! Minimize-to-tray: hides the main window into a notification-area icon, and
//! brings it back from the icon, its menu, or the controller Home button.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

/// Shared by the tray, the Home listener and the window commands.
#[derive(Default)]
pub struct TrayState {
    /// True while the window is hidden to the tray.
    hidden: AtomicBool,
    /// Whether the window was fullscreen when it was hidden.
    was_fullscreen: AtomicBool,
}

/// Creates the tray icon and starts the Home listener for tray mode.
pub fn setup(app: &AppHandle, vietnamese: bool) -> tauri::Result<()> {
    app.manage(TrayState::default());

    let (show_label, quit_label) = if vietnamese {
        ("Hiện G-spot", "Thoát")
    } else {
        ("Show G-spot", "Quit")
    };
    let show = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("g-spot-tray")
        .tooltip("G-spot")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => restore_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                restore_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    let armed = app.clone();
    let restore = app.clone();
    crate::home_button::watch_guide(
        move || crate::padmouse::home_restore_armed(&armed),
        move || restore_window(&restore),
    );
    Ok(())
}

/// True while the main window is hidden to the tray.
pub fn is_hidden(app: &AppHandle) -> bool {
    app.try_state::<TrayState>()
        .is_some_and(|state| state.hidden.load(Ordering::SeqCst))
}

/// Hides the main window to the tray. The window is hidden rather than minimized,
/// so it leaves the taskbar and only the tray icon or Home button brings it back.
#[tauri::command]
pub fn minimize_to_tray(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "The G-spot window is not available.".to_string())?;
    let fullscreen = window.is_fullscreen().unwrap_or(false);
    let state = app.state::<TrayState>();
    state.was_fullscreen.store(fullscreen, Ordering::SeqCst);
    state.hidden.store(true, Ordering::SeqCst);
    if let Err(error) = window.hide() {
        state.hidden.store(false, Ordering::SeqCst);
        return Err(error.to_string());
    }
    crate::sync_display_execution_state_from_app(&app, &window);
    crate::padmouse::refresh(&app);
    Ok(())
}

/// Shows the window again, re-enters fullscreen if it was fullscreen before it
/// was hidden, and takes focus. Safe to call when the window is already visible.
pub fn restore_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<TrayState>();
    let was_hidden = state.hidden.swap(false, Ordering::SeqCst);
    let fullscreen = state.was_fullscreen.load(Ordering::SeqCst);

    let _ = window.show();
    let _ = window.unminimize();
    if was_hidden && fullscreen {
        let _ = window.set_fullscreen(true);
    }
    let _ = window.set_focus();
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        force_foreground(hwnd.0 as isize);
    }
    crate::sync_display_execution_state_from_app(app, &window);
    crate::padmouse::refresh(app);
}

/// Windows only lets a background process take focus if it was the last to
/// receive input. Attaching to the foreground thread's input queue for the
/// duration of the call lifts that restriction.
#[cfg(windows)]
fn force_foreground(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    unsafe {
        let target = HWND(hwnd as *mut core::ffi::c_void);
        let foreground_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let this_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != this_thread
            && AttachThreadInput(this_thread, foreground_thread, true).as_bool();
        let _ = SetForegroundWindow(target);
        if attached {
            let _ = AttachThreadInput(this_thread, foreground_thread, false);
        }
    }
}
