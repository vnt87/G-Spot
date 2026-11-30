# Hide the pointer in keyboard and gamepad mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hide the OS mouse pointer while a controller or the keyboard drives either edition of G-Spot, and bring it back on real mouse movement.

**Architecture:** Both editions keep one "hands-off" mode flag. The Tauri edition writes it to `<html data-input="pad"|"keys">` and hides via one CSS rule; the GPUI edition keeps a small `PointerMode` beside the pad state and hides with Win32 `SetCursor(None)` from its existing 16 ms tick. Pointer input clears the mode and lets the platform draw the cursor again.

**Tech Stack:** React 19 + TypeScript, CSS; Rust 2024 + GPUI + `windows` 0.61 (Win32).

**Spec:** `docs/superpowers/specs/2026-11-30-hide-pointer-in-keyboard-and-gamepad-mode-design.md`

## Global Constraints

- Pad input means any pressed button or any stick axis at or past `0.5`; a connected pad alone is not input.
- Keyboard input means any `keydown` the app receives, including keys typed into text fields.
- Pointer input means `mousemove`, `pointerdown` or `wheel`; movement of 2 physical pixels or more counts in the GPUI edition, any movement counts in the Tauri edition.
- Nothing is persisted: every launch starts with a visible pointer.
- The pointer is hidden, never blocked: clicks still land on the element under it.
- The mode is only maintained while G-Spot is the active window.

## Review Focus

- **The pointer comes back.** After hiding, the first real mouse movement must show it; a hide loop that re-hides after the movement would strand the pointer the other way. Pinned by `shows_again_after_real_movement` and the manual smoke step.
- **A dialog cannot resurrect the arrow.** Opening Settings or a dialog while the pointer is hidden must not leave an arrow on screen. Pinned by the GPUI tick re-hiding every hidden tick and the manual smoke step.
- **Typing still works.** Hiding on keys must not swallow the SteamGridDB key, device name, or browser search text. Pinned by the manual smoke step (the listeners are passive).
- **Hybrid users keep their pointer.** A mouse user with a pad and keyboard plugged in must see no change until they touch either. Pinned by `sees_no_hands_off_input_and_keeps_the_pointer` and the manual smoke step.
- **Another window is not affected.** While a game runs or the app is behind another window, neither edition hides or moves the pointer. Pinned by `a_reset_shows_the_pointer` and the manual smoke step.

---

### Task 1: Tauri pointer mode

**Files:**
- Create: `src/pointerMode.ts`
- Create: `tests/pointerMode.test.ts`
- Modify: `src/App.tsx` (gamepad effect, new listener effect)
- Modify: `src/App.css` (base `html` rules)
- Modify: `package.json` (`test:pointer` script)

**Interfaces:**
- Produces: `padInputActive(pads: readonly (Gamepad | null)[]): boolean`
- Produces: `markHandsOff(source: HandsOffSource): void`, `clearHandsOff(): void`
- Produces: `type HandsOffSource = "pad" | "keys"`

- [ ] **Step 1: Write the failing test**

```ts
// tests/pointerMode.test.ts
import assert from "node:assert/strict";
import test from "node:test";
import { padInputActive } from "../src/pointerMode.ts";

const pad = (overrides: { buttons?: boolean[]; axes?: number[]; connected?: boolean } = {}) =>
  ({
    connected: overrides.connected ?? true,
    buttons: (overrides.buttons ?? []).map((pressed) => ({ pressed })),
    axes: overrides.axes ?? [0, 0, 0, 0],
  }) as unknown as Gamepad;

test("a pressed button counts as pad input", () => {
  assert.equal(padInputActive([pad({ buttons: [false, true] })]), true);
});

test("a stick past the threshold counts as pad input", () => {
  assert.equal(padInputActive([pad({ axes: [0, 0, 0.5, 0] })]), true);
  assert.equal(padInputActive([pad({ axes: [0, 0, 0.49, 0] })]), false);
});

test("a disconnected or missing pad is not input", () => {
  assert.equal(padInputActive([pad({ connected: false, buttons: [true] }), null]), false);
  assert.equal(padInputActive([]), false);
});
```

- [ ] **Step 2: Run test to verify it fails**

Run: `node --test --experimental-strip-types tests/pointerMode.test.ts`
Expected: FAIL — cannot find module `../src/pointerMode.ts`.

- [ ] **Step 3: Implement `src/pointerMode.ts`**

```ts
/** What last drove the UI by hands: a controller or the keyboard. */
export type HandsOffSource = "pad" | "keys";

const PAD_AXIS_THRESHOLD = 0.5;

export function padInputActive(pads: readonly (Gamepad | null)[]): boolean {
  return pads.some(
    (pad) =>
      pad?.connected &&
      (pad.buttons.some((button) => button.pressed) ||
        pad.axes.some((axis) => Math.abs(axis) >= PAD_AXIS_THRESHOLD)),
  );
}

export function markHandsOff(source: HandsOffSource): void {
  const root = document.documentElement;
  if (root.dataset.input !== source) root.dataset.input = source;
}

export function clearHandsOff(): void {
  const root = document.documentElement;
  if (root.dataset.input) delete root.dataset.input;
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `node --test --experimental-strip-types tests/pointerMode.test.ts`
Expected: PASS, 3 tests.

- [ ] **Step 5: Wire the gamepad loop and the listeners in `src/App.tsx`**

- Import `clearHandsOff, markHandsOff, padInputActive` from `./pointerMode`.
- In the gamepad effect, call `navigator.getGamepads()` once into `const pads`, iterate it, and inside the `!document.hidden` branch call `if (padInputActive(pads)) markHandsOff("pad");`.
- Add a `useEffect` with no deps: capture-phase `keydown` → `markHandsOff("keys")`; `mousemove`, `pointerdown`, and passive `wheel` → `clearHandsOff()`; remove all four on cleanup.

- [ ] **Step 6: Add the CSS rule to `src/App.css` after the `body` block**

```css
/* A pad or the keyboard is driving: the pointer leaves the screen. */
html[data-input],
html[data-input] * {
  cursor: none !important;
}
```

- [ ] **Step 7: Verify the frontend builds**

Run: `npm run build`
Expected: `tsc` and Vite finish with no errors.

- [ ] **Step 8: Commit**

```bash
git add src/pointerMode.ts tests/pointerMode.test.ts src/App.tsx src/App.css package.json
git commit -m "feat: hide the pointer while a pad or the keyboard drives the app"
```

### Task 2: GPUI pointer mode

**Files:**
- Create: `gpui-app/src/cursor.rs`
- Modify: `gpui-app/src/main.rs` (module list, `Shelf` fields, `Shelf::new`, `on_key`, `tick`, Win32 imports)

**Interfaces:**
- Consumes: `Pad` events from `gamepad::Gamepad::poll()`.
- Produces: `PointerMode::observe(&mut self, hands_off: bool, pos: Option<(i32, i32)>) -> bool`
- Produces: `PointerMode::reset(&mut self)`

- [ ] **Step 1: Write the failing test**

```rust
// gpui-app/src/cursor.rs (tests at the bottom)
#[cfg(test)]
mod tests {
    use super::PointerMode;

    #[test]
    fn sees_no_hands_off_input_and_keeps_the_pointer() {
        let mut mode = PointerMode::default();
        assert!(!mode.observe(false, Some((100, 100))));
    }

    #[test]
    fn hides_for_pad_or_key_input() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
    }

    #[test]
    fn stays_hidden_while_the_cursor_is_still() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(mode.observe(false, Some((10, 10))));
    }

    #[test]
    fn shows_again_after_real_movement() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(!mode.observe(false, Some((10, 12))));
    }

    #[test]
    fn ignores_one_pixel_of_jitter() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(mode.observe(false, Some((10, 11))));
    }

    #[test]
    fn a_reset_shows_the_pointer() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        mode.reset();
        assert!(!mode.observe(false, Some((10, 10))));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path gpui-app/Cargo.toml cursor`
Expected: FAIL — `PointerMode` not found.

- [ ] **Step 3: Implement `PointerMode` in `gpui-app/src/cursor.rs`**

State: `hidden: bool`, `last_pos: Option<(i32, i32)>` (derive `Default`). `observe` clears `hidden` when the Manhattan distance from the last sample is `>= 2`, records the sample, sets `hidden` when `hands_off`, and returns `hidden`. A `None` sample never counts as movement. `reset` clears both fields. Add the module doc comment: the pointer disappears while a pad or the keyboard drives the UI and returns on the next real mouse movement.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --manifest-path gpui-app/Cargo.toml cursor`
Expected: PASS, 6 tests.

- [ ] **Step 5: Wire `Shelf`**

- `mod cursor;` in the module list; `use cursor::PointerMode;`.
- Add private fields `cursor: PointerMode` and `hands_off: bool` to `Shelf`, initialise both to defaults.
- At the top of `on_key`, set `self.hands_off = true`.
- Add `fn cursor_position() -> Option<(i32, i32)>` using Win32 `GetCursorPos` and `POINT`; import `SetCursor` too.
- In `tick`, after `let events = self.pad.poll();`, run:
  ```rust
  let hands_off = std::mem::take(&mut self.hands_off) || !events.is_empty();
  if self.cursor.observe(hands_off, cursor_position()) {
      unsafe { SetCursor(None) };
  }
  ```
- On both inactive exits (`running.is_some()` and `!active`) call `self.cursor.reset()` and `self.hands_off = false`.

- [ ] **Step 6: Run the GPUI tests**

Run: `cargo test --manifest-path gpui-app/Cargo.toml`
Expected: all tests pass, including `cursor`.

- [ ] **Step 7: Commit**

```bash
git add gpui-app/src/cursor.rs gpui-app/src/main.rs
git commit -m "feat(gpui): hide the pointer while a pad or the keyboard drives the app"
```

### Task 3: Documentation and full verification

**Files:**
- Modify: `AGENTS.md` (frontend behaviour, input map note)
- Modify: `CHANGELOG.md` (Unreleased)
- Modify: `docs/superpowers/specs/2026-11-30-hide-pointer-in-keyboard-and-gamepad-mode-design.md` (status)

- [ ] **Step 1: Document the behaviour**

AGENTS.md: one frontend-behaviour bullet and one line under the input map table saying the pointer hides on the first pad or key input and returns on mouse movement, click, or wheel, in both editions.

CHANGELOG.md, under `## [Unreleased]`: `The mouse pointer now leaves the screen while a controller or the keyboard drives the launcher (both editions), and returns on the first mouse movement, click or wheel.`

- [ ] **Step 2: Run the full verification**

Run: `npm run build`
Expected: PASS.

Run: `node --test --experimental-strip-types tests/pointerMode.test.ts`
Expected: 3 tests pass.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS.

Run: `cargo test --manifest-path gpui-app/Cargo.toml`
Expected: PASS.

- [ ] **Step 3: Manual smoke (needs a pad and a mouse)**

In `npm run tauri dev` and the built GPUI app: move the mouse, press a pad button (pointer hides), open Settings with Start/,, navigate with the D-pad (pointer stays hidden), move the mouse (pointer returns), type in a text field (pointer hides, text arrives), press an arrow key (pointer hides), leave the app running a game and return (no hidden pointer with no way back).

- [ ] **Step 4: Commit**

```bash
git add AGENTS.md CHANGELOG.md docs/superpowers/specs/2026-11-30-hide-pointer-in-keyboard-and-gamepad-mode-design.md
git commit -m "docs: record pointer hiding in both editions"
```
