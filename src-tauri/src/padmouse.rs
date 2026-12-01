//! Glue between the shared `gspot-padmouse` crate and this edition's window state.
//!
//! The mode is active only when the setting is on, the launcher is out of the way
//! (minimized, or hidden to the tray) and no tracked game is running. Every place
//! that changes one of those inputs calls [`refresh`].

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

#[cfg(windows)]
use std::sync::Arc;

const TOAST_EN: &str = "G-Spot Cursor is Active";
const TOAST_VI: &str = "Con trỏ G-Spot đang hoạt động";

pub struct PadMouseController {
    enabled: AtomicBool,
    game_running: AtomicBool,
    #[cfg(windows)]
    vietnamese: Arc<AtomicBool>,
    #[cfg(windows)]
    mouse: gspot_padmouse::PadMouse,
}

impl PadMouseController {
    pub fn new(enabled: bool, vietnamese: bool) -> Self {
        #[cfg(windows)]
        {
            let vietnamese = Arc::new(AtomicBool::new(vietnamese));
            let for_toast = Arc::clone(&vietnamese);
            let mouse = gspot_padmouse::PadMouse::spawn_windows(move || {
                let text = if for_toast.load(Ordering::Relaxed) {
                    TOAST_VI
                } else {
                    TOAST_EN
                };
                gspot_padmouse::show_toast(text);
            });
            Self {
                enabled: AtomicBool::new(enabled),
                game_running: AtomicBool::new(false),
                vietnamese,
                mouse,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (vietnamese, TOAST_EN, TOAST_VI);
            Self {
                enabled: AtomicBool::new(enabled),
                game_running: AtomicBool::new(false),
            }
        }
    }
}

/// Whether the platform supports the feature (advertised through `platform_info`).
pub const SUPPORTED: bool = cfg!(windows);

/// True when the launcher is minimized or hidden to the tray.
fn launcher_away(app: &AppHandle) -> bool {
    let minimized = app
        .get_webview_window("main")
        .and_then(|window| window.is_minimized().ok())
        .unwrap_or(false);
    minimized || crate::tray::is_hidden(app)
}

/// Pure rule for when the cursor mode runs.
fn should_be_active(enabled: bool, away: bool, game_running: bool) -> bool {
    enabled && away && !game_running
}

/// Whether the Home button should bring the launcher back: always from the tray,
/// and from a plain minimize unless a tracked game is running (Home belongs to
/// the game and its overlays then).
pub fn home_restore_armed(app: &AppHandle) -> bool {
    if crate::tray::is_hidden(app) {
        return true;
    }
    let game_running = app
        .try_state::<PadMouseController>()
        .is_some_and(|controller| controller.game_running.load(Ordering::SeqCst));
    launcher_away(app) && !game_running
}

/// Re-evaluates whether the mode should be on and tells the pad-mouse thread.
pub fn refresh(app: &AppHandle) {
    let Some(controller) = app.try_state::<PadMouseController>() else {
        return;
    };
    let active = should_be_active(
        controller.enabled.load(Ordering::SeqCst),
        launcher_away(app),
        controller.game_running.load(Ordering::SeqCst),
    );
    #[cfg(windows)]
    controller.mouse.set_active(active);
    #[cfg(not(windows))]
    let _ = active;
}

pub fn set_enabled(app: &AppHandle, enabled: bool) {
    if let Some(controller) = app.try_state::<PadMouseController>() {
        controller.enabled.store(enabled, Ordering::SeqCst);
    }
    refresh(app);
}

pub fn set_game_running(app: &AppHandle, running: bool) {
    if let Some(controller) = app.try_state::<PadMouseController>() {
        controller.game_running.store(running, Ordering::SeqCst);
    }
    refresh(app);
}

pub fn set_vietnamese(app: &AppHandle, vietnamese: bool) {
    #[cfg(windows)]
    if let Some(controller) = app.try_state::<PadMouseController>() {
        controller.vietnamese.store(vietnamese, Ordering::Relaxed);
    }
    #[cfg(not(windows))]
    let _ = (app, vietnamese);
}

#[cfg(test)]
mod tests {
    use super::should_be_active;

    #[test]
    fn active_only_when_enabled_away_and_no_game() {
        assert!(should_be_active(true, true, false));
        assert!(!should_be_active(false, true, false));
        assert!(!should_be_active(true, false, false));
        assert!(!should_be_active(true, true, true));
    }
}
