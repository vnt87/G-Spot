# Controller Details and Battery Status Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show a trustworthy Windows controller name and battery percentage when available, with a redesigned animated, segmented status meter.

**Architecture:** Keep browser Gamepad API input and mappings unchanged. Add a small Tauri command that reads Windows Gaming Input `RawGameController` metadata and battery reports, then merge native details only when a browser device can be associated safely. The React panel renders those details with an unavailable fallback.

**Tech Stack:** Tauri 2, Rust 2024, `windows` 0.61, React 19, TypeScript, CSS, Node built-in test runner, Rust unit tests.

**Spec:** `docs/superpowers/specs/2026-11-26-controller-details-design.md`

## Global Constraints

- Use Windows-native controller metadata for a richer name and battery report, while keeping the browser Gamepad API for live input and mapping.
- Do not attach native metadata to the wrong browser gamepad; when association is ambiguous, keep the browser-reported name and do not claim a native battery reading for it.
- If Windows does not report battery data, show a clear unavailable state without a misleading empty/0% meter.
- Battery colors: red for low (≤20%), yellow for medium (21–49%), and green for good (≥50%).
- Animate the meter when a value first appears or changes; respect reduced motion and avoid decorative looping.
- Preserve English/Vietnamese localization, accessibility semantics, and the Night, Physical, and Famicom themes.
- Browser preview has no native device access and must retain its graceful fallback.
- Do not add a dependency or vendor-specific HID protocol.

## Review Focus

- Unsupported battery data is not presented as 0% — test a missing or invalid battery report in the Rust conversion helper and UI state helper.
- A native controller is not paired to the wrong browser device — test exact VID/PID matching and the ambiguous multi-device case in the pure frontend association helper.
- Battery status boundaries have no gaps or contradictory colors — test 20%, 21%, 49%, 50%, 100%, and invalid values.
- Locale/theme/reduced-motion paths do not lose the meaning of the meter — cover localized fallback copy, theme-scoped CSS, and the reduced-motion rule in UI verification.
- Web preview does not call native IPC — test the bridge fallback path without Tauri internals.

---

### Task 1: Windows controller metadata command

**Files:**
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces: `#[tauri::command] fn controller_system_details() -> Result<Vec<NativeControllerDetails>, String>`
- `NativeControllerDetails` serializes as camelCase fields: `displayName`, `vendorId`, `productId`, `isWireless`, `batteryPercent`, and `charging`.
- Produces a pure `battery_percentage(remaining: Option<u64>, full: Option<u64>) -> Option<u8>` helper for safe report conversion.

- [ ] **Step 1: Add failing Rust tests** for valid capacity conversion (rounded and bounded), missing/zero full capacity, and missing remaining capacity.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml battery_percentage`** and verify the tests fail because the helper is not implemented.
- [ ] **Step 3: Add the Windows Gaming Input feature flags and implement the pure battery conversion helper.**
- [ ] **Step 4: Run the focused Rust tests and verify they pass.**
- [ ] **Step 5: Implement `controller_system_details` using `RawGameController` display name, IDs, wireless metadata where exposed, and `TryGetBatteryReport`; return an empty list rather than fabricated information when native enumeration is unavailable.**
- [ ] **Step 6: Register the Tauri command and run `cargo test --manifest-path src-tauri/Cargo.toml`.**

### Task 2: Safe frontend association and native-data bridge

**Files:**
- Create: `src/controllerDetails.ts`
- Create: `tests/controllerDetails.test.ts`
- Modify: `src/shelf.ts`
- Modify: `src/types.ts` only if a shared serialized type belongs there

**Interfaces:**
- Consumes: Rust command `controller_system_details`.
- Produces: `readControllerSystemDetails(): Promise<NativeControllerDetails[]>`.
- Produces: pure helpers to associate browser pads with native details only by exact available vendor/product IDs, or when there is exactly one browser pad and one native device; ambiguous matches return no native association.
- Browser preview returns an empty native-details list without calling `invoke`.

- [ ] **Step 1: Write failing Node tests** for exact VID/PID association, the single-device fallback, ambiguous multi-device non-association, and missing native data.
- [ ] **Step 2: Run `node --test --experimental-strip-types tests/controllerDetails.test.ts`** and verify the expected missing-helper failures.
- [ ] **Step 3: Implement the association helpers and Tauri/browser bridge with the exact fallback rules above.**
- [ ] **Step 4: Run the focused Node test and verify it passes.**

### Task 3: Controller panel, battery meter, and localization

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/App.css`
- Modify: `src/i18n.ts`
- Modify: `tests/controllerDetails.test.ts`

**Interfaces:**
- Consumes: `readControllerSystemDetails`, the association helpers, and existing `Gamepad` input/mapping data.
- Produces: per-controller panel data with native name/battery only when safely associated.
- Produces: `batteryStatusForLevel(level: number | null): "low" | "medium" | "good" | null`.

- [ ] **Step 1: Add failing battery-status tests** for thresholds 20%, 21%, 49%, 50%, 100%, `null`, and out-of-range input.
- [ ] **Step 2: Run the focused Node test and verify the expected failures.**
- [ ] **Step 3: Implement the status helper and retrieve native details when the controller-details panel opens; retain browser names and mapping as fallback.**
- [ ] **Step 4: Rebuild the dialog using the approved option-1 composition: device identity, prominent battery panel, segmented meter, right-aligned percentage, compact connection/mapping details.**
- [ ] **Step 5: Show a localized unavailable state without a meter when battery is not reported. Add English and Vietnamese strings.**
- [ ] **Step 6: Animate only reported fill changes, use the red/yellow/green status class, scope theme adjustments to the three existing theme selectors, and disable meter interpolation under `prefers-reduced-motion`. Preserve dialog roles, focus behavior, keyboard/gamepad controls, and accessible percentage text.**
- [ ] **Step 7: Run the focused Node tests and `npm run build`.**

### Task 4: Integration verification and delivery

**Files:**
- Verify: `src/App.tsx`, `src/App.css`, `src/i18n.ts`, `src/shelf.ts`, `src/controllerDetails.ts`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`
- Update: `ROADMAP.md` only if the shipped milestone changes tracked scope

- [ ] **Step 1: Run all existing frontend test scripts and the full Rust test suite.**
- [ ] **Step 2: Run `npm run build` and `npm run tauri build`.**
- [ ] **Step 3: Manually verify on Windows with the 8BitDo receiver: native display name, real battery percentage if exposed, honest no-report state, color thresholds, and meter update.**
- [ ] **Step 4: Verify multiple controllers never receive mismatched native metadata; verify keyboard/gamepad operation, reduced motion, English/Vietnamese, and all themes.**
- [ ] **Step 5: Review the final diff and commit only controller-details files.**
- [ ] **Step 6: Merge the feature commit into the current branch `cursor/tv-game-launcher`, push that branch to `origin`, then run `npm run desktop:build` to deploy to `%LOCALAPPDATA%\G-Spot\g-spot.exe`.**
- [ ] **Step 7: Verify the deployed executable exists and report its path and build/test results.**
