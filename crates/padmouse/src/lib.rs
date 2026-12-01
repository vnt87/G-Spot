//! Pad mouse: while G-Spot is minimized, the controller moves the cursor, clicks,
//! scrolls and opens the Alt+Tab switcher. See `docs/plans/padmouse.md`.
//!
//! The logic is written against two small seams so it can be tested anywhere:
//! [`PadSource`] (what the controllers are doing) and [`Injector`] (what we do to
//! the desktop). The real Windows implementations are in [`xinput`] and [`sendinput`].

mod engine;
mod runtime;
pub use engine::{Config, Engine};
pub use runtime::PadMouse;

#[cfg(windows)]
pub mod sendinput;
#[cfg(windows)]
mod toast;
#[cfg(windows)]
pub use toast::show_toast;
#[cfg(windows)]
pub mod xinput;

/// One stick, each axis in `-1.0..=1.0`. Positive y is up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stick {
    pub x: f32,
    pub y: f32,
}

/// The merged state of every connected pad at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub left: Stick,
    pub right: Stick,
    pub a: bool,
    pub b: bool,
    /// The Select / Back button.
    pub select: bool,
    pub left_bumper: bool,
    pub right_bumper: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
}

/// Source of merged pad state. `None` means no controller is connected.
pub trait PadSource {
    fn read(&mut self) -> Option<PadState>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Alt,
    Tab,
    Shift,
}

/// Everything the feature does to the desktop.
pub trait Injector {
    /// Moves the cursor by whole pixels relative to where it is now.
    fn move_relative(&mut self, dx: i32, dy: i32);
    fn button(&mut self, button: MouseButton, down: bool);
    /// Wheel movement in `WHEEL_DELTA` units (120 = one notch). Positive is up / right.
    fn wheel(&mut self, vertical: i32, horizontal: i32);
    fn key(&mut self, key: Key, down: bool);
}
