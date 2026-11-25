# Keep Display Awake — Design

## Intent

Let users prevent Windows from turning off the display while G-Spot is visible and idle, without changing their system-wide power plan.

## Goals and boundaries

- Add a persisted, keyboard/gamepad-accessible Settings toggle.
- When enabled, request that Windows keep the display on only while the G-Spot window is visible; release the request when disabled, hidden, minimized, or closed.
- Keep normal system sleep behavior unchanged. Do not prevent sleep or apply the request while a game is running with G-Spot minimized.
- No-op safely if the Windows request cannot be applied; do not add dependencies or change browser-preview behavior.

## Approaches

- **Chosen: `SetThreadExecutionState`** — a lightweight Windows API request, refreshed while the window is visible and cleared on hide/minimize/disable. It fits this Windows-only Tauri app and avoids extra dependencies.
- **Windows power request handle** — more explicit handle lifecycle, but unnecessary for this display-only, window-scoped request.

## Design

Persist the boolean alongside G-Spot's existing Rust-managed settings and expose it through a Tauri command. Add a translated, accessible switch to Settings, include it in keyboard/gamepad row navigation, and synchronize the Windows display request with the preference and window visibility. Leave system sleep permitted.

## Acceptance

- The setting survives app restarts.
- With the setting enabled, an idle visible G-Spot window requests that the display remain on.
- Disabling the setting, minimizing/hiding G-Spot, or exiting releases the request.
- Keyboard/gamepad navigation and English/Vietnamese labels work; frontend build and Rust tests pass.
