# 0003 Controller cursor while minimized

Date: 2026-12-02. Status: accepted.

## Context

After a store handoff (for example a Steam URL) G-Spot stays minimized with nothing to wait on, and the user is on the desktop with only a controller. The web view's Gamepad API pauses while the window is hidden, so nothing in G-Spot can help, and the Windows desktop has no controller navigation.

## Decision

On Windows, an opt-in mode lets the controller drive the desktop while G-Spot is minimized or hidden to the tray: right stick moves the cursor, A left-clicks and B right-clicks (held, so drag works), the left stick scrolls, and holding Select opens the Alt+Tab switcher (stepping with D-pad, left stick or bumpers, releasing commits). A native overlay toast, "G-Spot Cursor is Active", shows once on entry.

- **Shared crate.** The logic lives in `crates/padmouse` (XInput polling, `SendInput`, a pure engine tested with fakes, the toast). Each edition only reports three facts: the setting, whether the launcher is minimized or in the tray, and whether a tracked game is running. It is Windows only; other platforms report it as unsupported.
- **Off by default**, stored as `pad_mouse` in `state.json`, shared by both editions.
- **Never during a tracked game.** A tracked game owns the pad, so the mode stays off and the launcher restores itself when the game exits. Untracked launches (Steam URLs) leave the launcher minimized, so the mode is on there. If the user is playing such a game, the mode and Home can still act on it; that is why it is opt-in.
- **Home restores from a plain minimize**, not only from the tray, unless a tracked game runs, so there is always a controller-only way back.
- **Failsafe.** Anything held (Alt, mouse buttons) is released when the mode turns off, the pad disconnects, or the thread stops.

## Consequences

- Synthetic input cannot reach elevated windows from a non-elevated G-Spot.
- The existing XInput code in each edition (the Home watchers and the GPUI gamepad module) is not merged into the crate; that is a separate cleanup.
- Quitting from the tray while the mode is active and Select is held could leave Alt down; the thread is not stopped on quit.
- Right-click, scroll and Alt+Tab are the only extra actions. An on-screen keyboard, remapping and other platforms are out of scope.
