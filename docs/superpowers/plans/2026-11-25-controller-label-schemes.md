# Controller Label Schemes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users select PlayStation, Xbox, or Nintendo controller labels, defaulting to PlayStation, and show matching help labels and an accessible controller diagram.

**Architecture:** Persist a validated `ControllerScheme` through the existing shelf state/Tauri command path, with PlayStation as the default for old state and browser preview. Centralize standard-button-index-to-label mapping in a frontend module and render an original local vector diagram in Settings; do not alter button indices or actions.

**Tech Stack:** Rust, Tauri 2, React 19, TypeScript, CSS, SVG.

**Spec:** `docs/superpowers/specs/2026-11-25-controller-label-schemes-design.md`

## Global Constraints

- Do not remap inputs or infer a controller brand from `Gamepad.id`.
- Do not alter keyboard hints or game-specific controls.
- Do not add external image or UI dependencies.
- PlayStation face buttons use Cross blue, Circle red, Square magenta, Triangle green.
- Xbox uses A/B/X/Y; Nintendo uses Y/X/B/A; shoulder and trigger labels follow the selected scheme.
- The preference defaults to PlayStation for old state files and browser preview.

## Review Focus

- Old state files without the new value must load as PlayStation; add a `StateFile` deserialization test.
- Invalid scheme values must not enter persisted state; add a Rust validation test.
- Standard indices must map consistently to all three face-button layouts and shoulder/trigger labels; verify the label helper in browser preview.
- Keyboard and gamepad focus must reach and operate the new setting without skipping rows; manually verify both paths.
- Scheme changes must update shelf, modal, and settings hints without changing the underlying gamepad actions; manually verify with a connected controller if available.

---

### Task 1: Persist and expose the controller scheme

**Files:**
- Modify: `src-tauri/src/lib.rs` (`StateFile`, `ShelfView`, `view_for`, command registration, setter, and unit tests)
- Modify: `src/types.ts` (`ControllerScheme`, `Shelf`)
- Modify: `src/shelf.ts` (preview state, load normalization, and setter bridge)

**Interfaces:**
- Produces: `ControllerScheme = "playstation" | "xbox" | "nintendo"` in `src/types.ts` and `Shelf.controllerScheme`.
- Produces: `set_controller_scheme({ scheme })` Tauri command and `saveControllerScheme(scheme)` frontend bridge.
- Default: `"playstation"` for missing/invalid state and browser preview.

- [ ] **Step 1: Write failing Rust state and validation tests**

Add tests proving missing controller-scheme state defaults to PlayStation, valid values round-trip, and unsupported values are rejected by the setter validation helper.

- [ ] **Step 2: Run focused tests to confirm failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml controller_scheme`

Expected: new tests fail because the state field, validation, and setter are not implemented.

- [ ] **Step 3: Add backend persistence and command**

Implement the state default, `ShelfView` field, validator, `set_controller_scheme` command, and command registration. Return the selected scheme in every shelf view.

- [ ] **Step 4: Add the typed frontend bridge and preview fallback**

Implement `ControllerScheme`, `Shelf.controllerScheme`, `saveControllerScheme`, and in-memory preview behavior. Normalize loaded values to PlayStation/Xbox/Nintendo, defaulting invalid values to PlayStation.

- [ ] **Step 5: Run focused and full verification**

Run: `cargo test --manifest-path src-tauri/Cargo.toml controller_scheme`

Expected: focused tests pass.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`

Expected: all Rust tests pass.

### Task 2: Centralize button labels and add the diagram

**Files:**
- Create: `src/controllerLabels.ts`
- Create: `src/ControllerDiagram.tsx`
- Modify: `src/App.css`

**Interfaces:**
- `controllerLabels.ts` imports `ControllerScheme` from `src/types.ts` and exports a pure function `gamepadButtonLabel(index: number, scheme: ControllerScheme): string` plus scheme display names/colors.
- `ControllerDiagram` accepts `{ scheme: ControllerScheme; language: Language }` and renders an accessible original vector controller illustration.

- [ ] **Step 1: Implement the pure label map**

Map standard face indices 0–3 as bottom/right/left/top: PlayStation Cross/Circle/Square/Triangle; Xbox A/B/X/Y; Nintendo B/A/Y/X. Map index 4 to L1/LB/L, 5 to R1/RB/R, 6 to L2/LT/ZL, and 7 to R2/RT/ZR.

- [ ] **Step 2: Add the original vector diagram**

Create a local SVG-style controller diagram with labeled face, shoulder, and trigger controls. Apply the selected scheme’s label colors and provide translated accessible text. Do not use external image assets.

- [ ] **Step 3: Build**

Run: `npm run build`

Expected: strict TypeScript and Vite build pass.

### Task 3: Add Settings selection and update every gamepad hint

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/Settings.tsx`
- Modify: `src/i18n.ts`
- Modify: `src/App.css`

**Interfaces:**
- `App` owns and persists `controllerScheme`, passing it and its setter into `Settings`.
- `Settings` displays a three-option accessible scheme selector and `ControllerDiagram`.
- All gamepad hint text uses `gamepadButtonLabel` or translated placeholders; actual gamepad button-index checks remain unchanged.

- [ ] **Step 1: Add English/Vietnamese strings**

Add scheme setting title/description, option labels, and accessible diagram descriptions; update the settings count from nine to ten.

- [ ] **Step 2: Add the Settings selector and diagram**

Place the new row after Language and before SteamGridDB. Keep the visible selection, accessible selected state, and keyboard/gamepad activation consistent with existing Settings controls.

- [ ] **Step 3: Wire preference persistence and row focus**

Add App state initialized from `Shelf.controllerScheme`, save changes with `saveControllerScheme`, and update all row bounds, focus routing, and subsequent setting indices for the inserted row. Done remains reachable.

- [ ] **Step 4: Replace hard-coded gamepad labels**

Use the selected scheme in shelf/settings/footer hints, controller details, exit/uninstall dialogs, and cover-art picker hints. Leave keyboard hints and all `Gamepad.buttons[index]` action checks unchanged.

- [ ] **Step 5: Build and manually verify**

Run: `npm run build`

Expected: strict TypeScript and Vite build pass.

In browser preview, cycle all three schemes and verify the diagram, face/shoulder/trigger labels, and gamepad hints update; verify keyboard focus and directional/gamepad row navigation still reach every Settings control. In the desktop app, verify a selected scheme survives restart.

### Task 4: Final verification

**Files:**
- Verify all files above.

- [ ] **Step 1: Run formatting and complete automated checks**

Run: `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run build`, and `git diff --check`.

Expected: every command passes.

- [ ] **Step 2: Verify controller behavior**

In the desktop app, select each scheme and verify standard gamepad actions remain identical while displayed names and colors change. Verify reduced-motion and keyboard-only navigation remain unaffected.
