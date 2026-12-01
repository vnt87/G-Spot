# Pad mouse: control the desktop from the controller while G-Spot is minimized

Status: implemented in both editions (steps 1-7). Manual smoke test on a real controller is still pending. Decisions are recorded in [ADR 0003](../adr/0003-pad-mouse-while-minimized.md).

## Goal

While the launcher is minimized or hidden to the tray (and no tracked game is running), the controller acts as a mouse and window switcher:

| Input | Action |
| --- | --- |
| Right stick | Move the cursor (dead zone, speed curve scaled to the monitor) |
| A | Left click. Held while A is held, so drag works |
| B | Right click. Held while B is held |
| Left stick | Scroll, vertical and horizontal |
| Select (Back), held | Alt+Tab switcher: Select down presses Alt and Tab. D-pad or left stick left/right and LB/RB step the selection (Tab / Shift+Tab). Releasing Select releases Alt and commits |

A brief toast, "G-Spot Cursor is Active" (en/vi), appears once each time the mode becomes active.

## Decisions

- **Editions:** Tauri and GPUI. Windows only. Other OSes report unsupported through `platform_info` (the same pattern as display-awake). iced prototype is out of scope.
- **Active when:** setting on AND launcher minimized or hidden to the tray AND no tracked game process running. The edition calls `set_active(bool)`. The crate never polls window state.
- **Setting:** off by default, persisted in `state.json` (`pad_mouse`, name to confirm), en/vi strings, shown only where supported.
- **Shared crate:** new Windows-only `crates/padmouse`. It owns XInput polling (its own ~8 ms loop), dead zone and speed curve, Select/Alt+Tab sequencing, `SendInput` injection and the toast overlay. The existing Home watchers (`src-tauri/src/home_button.rs`, `gpui-app/src/tray.rs`) and `gpui-app/src/gamepad.rs` are left alone; merging the duplicated XInput code is a separate cleanup.
- **Multiple pads:** merge all four slots. Take the largest stick deflection per stick and OR the buttons.
- **Toast:** native Win32 overlay inside `padmouse`: topmost, no-activate, click-through, layered window, bottom-centre of the primary monitor, about 3 s then fade. Text is passed in by the edition so it stays localized. It shows once per entry into the active state, not while active, and not when the mode is off.
- **Failsafe:** on deactivate, pad disconnect or exit, release Alt, Tab, and both mouse buttons. A restore while Select is held releases Alt, so the switcher commits.
- **Home button in Tauri:** the Home watcher is armed only while hidden to the tray (`TrayState.hidden`). Extend arming to also cover the launch-minimized state (`window.minimize()` in `lib.rs`), so Home always brings the launcher back. Check that GPUI covers its plain-minimize case too.
- **Not included:** on-screen keyboard, other buttons, Linux/macOS, any change to in-launcher input.

## Plan

1. **Crate skeleton.** Add `crates/padmouse`, cfg(windows), with traits `PadSource` (reads merged pad state) and `Injector` (mouse move, buttons, wheel, key down/up), plus the real XInput and `SendInput` implementations. Add it to the workspace and both editions' dependencies.
2. **Pure logic, test-first.** A state machine that takes a pad snapshot and a time step and emits injector calls: cursor movement with dead zone and curve, click and drag, right click, scroll, the Select/Alt+Tab sequence, and release-all on deactivate. Unit-test it with a fake pad and a recording injector.
3. **Runtime.** A poll thread with `set_active(bool)`. It idles cheaply when inactive. Connect and disconnect handling runs the failsafe. The toast fires on each inactive-to-active edge.
4. **Toast overlay.** Layered topmost no-activate click-through window with a fade, drawn natively. A manual check confirms it never takes focus.
5. **Tauri wiring.** Add a `pad_mouse` setting, `set_pad_mouse` command and `platform_info` flag, and register it in `lib.rs` and `shelf.ts`. Add a Settings row (keyboard and gamepad reachable, en/vi). Call `set_active` from the minimize, tray-hide, restore and game start/exit points. Extend Home arming to the launch-minimized state.
6. **GPUI wiring.** Add a settings row, and call `set_active` from `minimize_to_tray`, the game-launch minimize, restore and game-exit paths in `main.rs`. Verify Home covers a plain minimize.
7. **Docs.** Update `AGENTS.md` (command table, `state.json` keys, layout), `ROADMAP.md`, and the README feature summary. Consider a short ADR for the shared-crate and "no auto-engage during a tracked game" decisions.

## Verification

- `cargo test` for `padmouse` (fake pad and injector) and `src-tauri`; `npm run build`; build GPUI.
- Manual on Windows, in both editions: cursor, click, drag, right click, scroll; Alt+Tab with Select (step, commit, restore into G-Spot while held, nothing stuck); toast appears once and does not take focus; mode is off while a tracked game runs and when the launcher is focused; toggle off disables it; Home restores from a plain minimize and from the tray.
- Check an XInput game for double input at the moment a game exits and the launcher goes back to the minimized state.

## Risks

- Synthetic Alt+Tab through `SendInput` should open the Windows 11 switcher; confirm it, and fall back to key sequences if not.
- Games that read the pad exclusively may still react to A or the right stick if tracking misses the process (for example, Steam handoffs are untracked). The setting is off by default for this reason.
- Elevated windows ignore injected input from a non-elevated process.
