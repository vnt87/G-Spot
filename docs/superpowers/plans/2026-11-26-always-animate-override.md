# Always Animate Override Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a persisted Settings switch that makes carousel transitions and rearrangement lift/drop visible even when the OS requests reduced motion.

**Architecture:** Add a default-off `alwaysAnimate` preference to the existing Rust state and `Shelf` IPC model. The frontend applies it immediately using `document.documentElement.dataset.motion`; CSS restores only the relevant card and rearrangement motion inside the reduced-motion media query when the override is on.

**Tech Stack:** Existing Rust/Tauri state commands, React/TypeScript, CSS media queries, Node `node:test`; no dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-always-animate-override-design.md`

## Global Constraints

- Default off; when off, continue respecting `prefers-reduced-motion`.
- When on, override reduced motion only for carousel transitions and rearrangement lift/drop.
- Persist the preference in the existing local state file; do not modify the OS preference.
- Keep the toggle accessible to keyboard and gamepad and localize it in English and Vietnamese.

## Review Focus

- Old state files and missing preference → default to `false` without migration errors.
- Browser preview versus desktop → preview toggle works in memory; desktop setting persists after restart.
- OS reduced-motion on/off × app override on/off → only the intended card/reorder motion is restored.
- Settings row/focus boundaries → all eleven settings and Done remain reachable by keyboard/gamepad.
- Failed persistence → restore prior UI state and show the normal error toast.

---

### Task 1: Persist the motion override

**Files:**
- Modify: `src-tauri/src/lib.rs`
- Modify: `src/types.ts`
- Modify: `src/shelf.ts`
- Modify: `AGENTS.md`
- Test: `src-tauri/src/lib.rs`

**Interfaces:**
- Add `always_animate: bool` to `StateFile` and `always_animate: bool` to serialized `ShelfView` (camelCase on the frontend).
- Register Tauri command `set_always_animate({ alwaysAnimate: boolean })`.
- Add `alwaysAnimate: boolean` to TypeScript `Shelf`; browser preview stores it in memory and defaults it to `false`.

- [x] **Step 1: Add failing state persistence tests**

Add Rust tests proving a legacy state file serializes `always_animate: false` and a state containing `always_animate: true` preserves it through deserialization/serialization.

- [x] **Step 2: Verify RED**

Run: `cargo test --manifest-path src-tauri/Cargo.toml state_file_`
Expected: the new default/preservation assertions fail because the state model does not yet contain the preference.

- [x] **Step 3: Implement persisted state and IPC**

Add the default-false field to `StateFile` and `ShelfView`, include it in `view_for`, implement `set_always_animate` using the existing serialized shelf lock/state-file pattern, and register the command. Extend `Shelf` and `shelf.ts` desktop/preview responses and add `saveAlwaysAnimate(alwaysAnimate: boolean)`.

- [x] **Step 4: Verify GREEN**

Run: `cargo test --manifest-path src-tauri/Cargo.toml state_file_`; `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`; `npm run build`.
Expected: state tests, Rust formatting, and strict frontend build pass.

### Task 2: Add the accessible toggle and scoped animation override

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/Settings.tsx`
- Modify: `src/App.css`
- Modify: `src/i18n.ts`
- Modify: `README.md`
- Test: `tests/motionOverride.test.mjs`
- Test: `tests/i18n.test.mjs`

**Interfaces:**
- `App` owns the `alwaysAnimate` state and an `applyAlwaysAnimate(alwaysAnimate: boolean)` handler that updates the root `data-motion` attribute immediately, persists with `saveAlwaysAnimate`, and reverts with the existing toast behavior if persistence fails.
- `Settings` receives `alwaysAnimate` and `onAlwaysAnimate`; expose a `role="switch"` toggle with id `always-animate`.
- Insert the toggle at row 9; move Keep display awake to row 10, Done to row 11, and update keyboard/gamepad bounds and activation targets.
- Add localized English/Vietnamese label, description, on/off text, and an eleven-setting count.

- [x] **Step 1: Add failing frontend regression tests**

In `tests/motionOverride.test.mjs`, assert the switch's accessible markup and localized strings, the Settings focus/activation row updates, immediate application of `data-motion="always"`, and that CSS restores normal card transitions/shuffle/reorder keyframes only when both reduced motion and the override are active. Assert that the default reduced-motion rules remain in effect otherwise.

- [x] **Step 2: Verify RED**

Run: `node --test --experimental-strip-types tests/motionOverride.test.mjs tests/i18n.test.mjs`
Expected: missing setting, root attribute, translations, and scoped CSS override fail.

- [x] **Step 3: Implement toggle and motion behavior**

Load `alwaysAnimate` from `Shelf` and apply it to the root. Add the toggle and update the settings count/focus limits. Update existing media-query behavior only under `html[data-motion="always"]`: restore card transitions, track transform transition, normal shuffle animations, and reorder raise/drop animations. Preserve reduced-motion rules for all other states and animations.

- [x] **Step 4: Verify GREEN and full checks**

Run: `node --test --experimental-strip-types tests/*`; `npm run build`; `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`; `cargo test --manifest-path src-tauri/Cargo.toml`.
Expected: all frontend tests, strict build, formatting, and Rust tests pass. Browser-check both reduced-motion modes, toggle on/off, card selection, rearrange raise/drop, and Settings keyboard/gamepad row navigation.

### Task 3: Commit, push, and deploy

- [x] Confirm G-Spot is closed.
- [x] Run `npm run desktop:build`; verify the deployed executable and SHA-256.
- [x] Mark this plan complete, commit implementation/deployment notes, and push `cursor/tv-game-launcher`.

## Deployment

- Built and deployed with `npm run desktop:build`.
- Executable: `%LOCALAPPDATA%\G-Spot\g-spot.exe`
- SHA-256: `825DC6A05B1FDD63C1DE77C5E591D6C923731C1693A035067A6EB403F003B9F5`
- Browser preview check with reduced motion active: toggle on restored card/track transitions; toggle off removed the override and set both transition durations to `0s`. ArrowDown moved focus from Always animate to Keep display awake and then Done. No console errors.
