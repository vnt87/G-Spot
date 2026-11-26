# Keep Display Awake Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a persisted Settings toggle that keeps the Windows display awake only while G-Spot is visible and not minimized.

**Architecture:** Persist `keepDisplayAwake` in the Rust-managed `StateFile`, expose it on `ShelfView`, and provide a setter command. Use Windows `SetThreadExecutionState` with `ES_CONTINUOUS | ES_DISPLAY_REQUIRED` while the preference is on and the window is visible; clear it when the preference is off, the window is hidden/minimized, or the app exits. Add the setting to the existing Settings row and keyboard/gamepad navigation.

**Tech Stack:** Tauri 2, Rust, `windows` 0.61, React 19, TypeScript, existing English/Vietnamese translations.

**Spec:** `docs/superpowers/specs/2026-11-25-keep-display-awake-design.md`

## Global Constraints

- This is a Windows-only Tauri 2 app; browser preview must remain safe and must not claim to control Windows power behavior.
- Keep the feature display-only: do not prevent system sleep.
- Persist preferences through the Rust state file and Tauri command path.
- Preserve keyboard/gamepad reachability, accessibility semantics, couch readability, and English/Vietnamese localization.
- Do not add dependencies.

## Review Focus

- Existing state files without the new field must load with the feature off; test `StateFile` deserialization.
- Disabled preference must clear any prior display request; test the request-state mapping/helper.
- Minimize/hide and restore transitions must release/reapply the request; verify manually on Windows.
- Closing the app must not leave the display request active; verify manually on Windows.
- Browser preview must not invoke native power APIs; verify the preview setter path and production frontend build.

---

### Task 1: Persist and apply the Windows display request

**Files:**
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/src/lib.rs`
- Test: Rust unit tests in `src-tauri/src/lib.rs`

**Interfaces:**
- Produces `StateFile.keep_display_awake: bool`, defaulting to `false` for old or missing state.
- Produces `set_keep_display_awake(app: AppHandle, keep: bool) -> Result<(), String>`.
- Produces a Windows-only helper that applies or clears the display execution-state request.

- [x] **Step 1: Write failing Rust tests**

Add `state_file_defaults_keep_display_awake_to_false`, which deserializes state JSON lacking `keep_display_awake` and asserts `false`; add `state_file_preserves_keep_display_awake`, which asserts an explicit `true` is retained. Add `execution_state_flags_follow_keep_awake_preference`, asserting enabled maps to `ES_CONTINUOUS | ES_DISPLAY_REQUIRED` and disabled maps to `ES_CONTINUOUS`.

- [x] **Step 2: Run the targeted tests and verify they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml keep_display_awake`

Expected: FAIL because the persisted field/helper does not exist yet.

- [x] **Step 3: Implement persistence and native request**

Add `keep_display_awake` to `StateFile` with serde default and `Default` value `false`; expose it through `ShelfView` and `view_for`; implement/register the setter command, persisting the value and applying it. Add the `Win32_System_Power` feature to the existing `windows` dependency and call `SetThreadExecutionState` with continuous display-required flags when enabled, or continuous-only to clear it. Wire window minimize/hide/restore and destruction lifecycle to apply or clear according to the persisted preference and current visibility. Ensure the initial request is synchronized at startup and the final state is cleared on exit.

- [x] **Step 4: Run targeted Rust tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml keep_display_awake`

Expected: PASS for missing-field default, persisted true value, and enabled/disabled flag mapping.

### Task 2: Add the accessible Settings toggle

**Files:**
- Modify: `src/types.ts`
- Modify: `src/shelf.ts`
- Modify: `src/App.tsx`
- Modify: `src/Settings.tsx`
- Modify: `src/i18n.ts`
- Modify: `README.md`

**Interfaces:**
- Consumes `Shelf.keepDisplayAwake` from Task 1.
- Produces `saveKeepDisplayAwake(keep: boolean): Promise<void>` in `src/shelf.ts`.
- Produces an accessible Settings switch with stable id `keep-display-awake`.

- [x] **Step 1: Add the setting to the frontend shelf and preview preference**

Extend `Shelf`, desktop result handling, and the in-memory browser preview with `keepDisplayAwake`, defaulting to `false`.

- [x] **Step 2: Add the Tauri persistence bridge and app state handler**

Implement `saveKeepDisplayAwake` in `src/shelf.ts`; call `set_keep_display_awake` only in desktop mode. Load the setting into React state and persist changes using the same immediate-update/error-toast pattern as cover-label visibility.

- [x] **Step 3: Add the switch, navigation, and translations**

Add a labelled `role="switch"` row in `src/Settings.tsx`, English and Vietnamese strings, and keyboard/gamepad activation/focus mapping in `src/App.tsx`. Keep all existing rows and controls reachable and update the settings count.

- [x] **Step 4: Document the setting**

Update the README Settings instructions to explain that the toggle prevents display idle only while G-Spot is visible and does not prevent system sleep.

- [x] **Step 5: Run frontend verification**

Run: `npm run build`

Expected: strict TypeScript check and Vite production build pass.

### Task 3: Verify Windows lifecycle behavior

**Files:**
- No additional files unless verification reveals a defect.

- [x] **Step 1: Run all Rust tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`

Expected: all Rust unit tests pass.

- [x] **Step 2: Build the Windows app**

Run: `npm run desktop:build`

Expected: Tauri release build and deployment succeed.

- [ ] **Step 3: Manually verify the Windows app lifecycle**

In the app, enable the toggle and confirm the display stays on while G-Spot is visible; minimize it by launching a game or minimizing the window and confirm Windows idle behavior is no longer suppressed; restore G-Spot and confirm the request resumes; disable the toggle and confirm it stays released. Exit with the setting enabled and confirm closing G-Spot releases the request. Also confirm the setting survives restart and keyboard/gamepad navigation reaches it. In `npm run dev` preview, toggle the preference and confirm the UI remains functional without a native invocation.

Manual Windows lifecycle verification was deferred after desktop input focus shifted to unrelated browser content; the saved G-Spot preference remained off.
