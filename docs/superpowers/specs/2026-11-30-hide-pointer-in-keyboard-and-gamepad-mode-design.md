# Hide the mouse pointer in keyboard and gamepad mode design

Status: approved in a design interview on 2026-11-30.

## Goal

When someone uses a controller or the keyboard, the OS pointer must leave the screen, and it must come back the moment they touch the mouse again. Both editions (Tauri and GPUI).

## Why

On a TV the pointer has no job: every shelf, Settings and dialog action is reachable with the D-pad or the keyboard. A pointer left in the middle of the screen after a mouse was used once looks broken, and a couch user cannot usefully move it.

## Definition

- **Hands-off mode** starts when a controller button or stick drives the UI, or when the app receives a key press. Merely having a controller connected does not start it, so a hybrid user with a pad on the desk keeps the pointer until they touch the pad or keyboard.
- **Hidden** means invisible, not disabled: a click still lands on whatever is under the pointer.
- **Restored** by real pointer input: movement, a click, or the wheel.
- Only while G-Spot has the screen. A launched game owns its own pointer.

## Approaches considered

- **A. Hide on pad or key input, restore on pointer input (chosen).** One mode flag and a DOM attribute in the Tauri edition; a Win32 `SetCursor(None)` from the existing 16 ms poll loop in the GPUI edition. Small, covers every screen because it lives at the root, and restores instantly for mouse users.
- **B. Right thumbstick moves the cursor.** A webview cannot move the OS pointer, so Tauri needs `SetCursorPos` on Windows, `CGWarpMouseCursorPosition` on macOS, and has no answer on Wayland (where the pointer cannot be warped at all, only a drawn fake pointer with hit testing would work). It adds a second interaction model beside focus navigation, for a shelf that is already fully pad-reachable. Rejected for v1.
- **C. Hide after a few idle seconds.** Cheapest, but it surprises a mouse user who pauses and has no notion of "mode". Rejected.

## Tauri edition (React)

- The existing `requestAnimationFrame` gamepad loop already walks every pad each frame. Add mode handling to it: pad input is any pressed button or any stick axis past `0.5`.
- A `window` `keydown` listener counts as hands-off input on every key, including keys typed into the SteamGridDB key, device name, and file-browser search fields.
- On hands-off input while the pointer is shown, set `document.documentElement.dataset.input = "pad"` (or `"keys"`); on pointer input, delete the attribute. The pad loop writes the DOM attribute directly (guarded by a ref), so hiding costs no React render.
- Global `mousemove` / `pointerdown` / `wheel` listeners on `window` clear the mode. No pixel threshold: the first real movement is exactly when the pointer should come back. The app synthesizes no pointer events that could trip these.
- CSS near the base `html` rules:

  ```css
  html[data-input],
  html[data-input] * {
    cursor: none !important;
  }
  ```

  The descendant rule with `!important` is required because buttons, cards, dialogs and Settings rows set their own `cursor`.
- Nothing is persisted: every launch starts with a visible pointer.

## GPUI edition (Rust, Windows)

- GPUI at the pinned revision hides the cursor only for keyboard typing and dispatched keyboard actions, and exposes no public trigger. The edition already links the `windows` crate, so the poll loop calls `SetCursor(None)` itself — the same call GPUI's own `hide_cursor_until_mouse_moves` makes on Windows.
- New small module `gpui-app/src/cursor.rs` with the pure decision: given `hands_off_input`, the current `GetCursorPos` and the last position, return whether the pointer stays hidden. Movements of 2 px or more count; a still cursor does not. Unit-tested.
- `on_key` marks hands-off input at the top, so every key the app receives counts, typing included. This makes the behaviour deterministic instead of depending on GPUI's own typing/action heuristics.
- In `tick`, while the window is active: sample the cursor position **before** deciding, clear the mode on movement, set it when that tick had a pad event, then, while hidden, call `SetCursor(None)` after the sample. Re-applying every tick matters: opening Settings or a dialog changes the hitbox under the still cursor and GPUI re-sets the arrow, which is the exact stranded-pointer case.
- While inactive (a game is running or the window is behind another app) the mode is cleared and the pointer untouched; the first pad or key input after returning re-hides it.
- Restoring does not call `SetCursor(Arrow)`: GPUI's `WM_SETCURSOR` sets the correct shape on the next real movement, so a hand-shaped hover is never clobbered.
- The edition is Windows-only, so no per-OS cursor work is needed.

## Non-goals

- A right-stick cursor, pointer acceleration or click affordances.
- Hiding the pointer inside a game G-Spot launched, or while the app is in the tray.
- A Settings toggle: the behaviour is always on.

## Done when

- On both editions, a button, stick, arrow key, shortcut or typed character hides the pointer, and it hides again after each re-appearance caused by a dialog or repaint.
- The first mouse movement, click or wheel shows it again, on the shelf, Settings, controller details, exit / uninstall / cover art / Save sync dialogs and the file browser.
- A mouse user with a pad and keyboard connected sees no change until they touch either.
- `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml` pass; the GPUI crate's unit tests pass.
- Manual smoke pass on `npm run tauri dev` and the GPUI build with both a pad and a mouse.
- `AGENTS.md` (frontend behaviour and input map) and `CHANGELOG.md` describe the behaviour.
