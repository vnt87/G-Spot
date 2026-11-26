# Epic Uninstall Recovery and Manual Shelf Removal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Recover Epic uninstall outcomes after G-Spot exits and let users remove shelf entries without uninstalling their games.

**Architecture:** Persist pending Epic uninstall records (`game_id` plus original `install_location`) in `StateFile`. Reconcile them against a complete Epic manifest scan when loading the shelf and when launcher scanning runs; delete only on confirmed absence, and clear stale pending state if the app is reinstalled elsewhere. Add a distinct remove-from-shelf action using the existing management dialog and a backend command that deletes only G-Spot library records and managed artwork.

**Tech Stack:** Tauri 2 / Rust, React 19 / TypeScript, Node `node:test`, existing JSON state and shelf storage.

**Spec:** `docs/superpowers/specs/2026-11-26-epic-uninstall-recovery-design.md`

## Global Constraints

- Never remove a game merely because its Epic uninstaller was launched.
- Persist Epic app ID and current install location before starting its uninstaller.
- Reconcile on shelf load and launcher scanning; preserve pending state when Epic status is inconclusive.
- A readable manifest scan with no matching app confirms removal; an inaccessible manifest directory or unreadable manifest is inconclusive.
- A different install location for the same Epic app ID indicates a reinstall; clear pending state and keep the shelf entry.
- **Remove from G-Spot** never invokes an uninstaller or deletes game files, and clearly says it only removes the shelf entry.
- Cancel is the default focused action; uninstall and removal remain keyboard- and gamepad-accessible.
- Manual removal also removes associated hidden GOG DLC records and G-Spot-managed artwork.
- No new dependencies, permissions, or executable-launch capabilities.

## Review Focus

- Epic manifest directory unavailable or a manifest unreadable → pending entry stays; test incomplete scans.
- Same Epic app ID reinstalled in another location → shelf entry stays and pending marker clears; test location mismatch.
- G-Spot exits while the Epic uninstaller is active → pending marker survives and a later load reconciles; test state persistence and reconciliation separately.
- Removing a shortcut while its game is still installed → only the G-Spot entry/artwork/DLC records are removed; test that no uninstaller path is invoked.
- No uninstaller found or controller-only navigation → Remove from G-Spot remains available and reachable; test disabled uninstall plus remove action and navigation.

---

### Task 1: Model and test pending Epic uninstall reconciliation

**Files:**
- Modify: `src-tauri/src/lib.rs` (`StateFile`, Epic manifest parsing, pure reconciliation helpers, Rust tests)

**Interfaces:**
- Produce `EpicPendingUninstall { game_id: String, install_location: String }`.
- Produce an explicit complete/incomplete manifest-scan result and a pure reconciliation result containing removed game IDs, retained pending records, and reinstalled IDs.
- Older state JSON without pending records deserializes to an empty list.

- [x] **Step 1: Write failing Rust tests** for old-state compatibility, pending-record round-trip, confirmed manifest absence, same-location presence, incomplete scans, and same-app/different-location reinstall.
- [x] **Step 2: Run the targeted Rust tests** with `cargo test --manifest-path src-tauri/Cargo.toml epic_pending`; verify they fail because the pending model/reconciler is absent.
- [x] **Step 3: Implement the pending model and pure reconciler** in `src-tauri/src/lib.rs`. Normalize Windows install paths case-insensitively and do not delete on incomplete scans.
- [x] **Step 4: Run the targeted Rust tests**; verify all cases pass.

### Task 2: Persist lifecycle, reconcile on load/scan, and add safe removal command

**Files:**
- Modify: `src-tauri/src/lib.rs` (Epic uninstall start/completion, `load_shelf`, `scan_installed_games`, removal command, tests)
- Modify: `src-tauri/src/lib.rs` Tauri handler registration

**Interfaces:**
- Add `remove_game(app, game_id) -> Result<ShelfView, String>`; it removes the game, associated hidden GOG DLC records, and now-orphaned artwork, without launching programs.
- Persist pending state before invoking an Epic uninstaller; retain it across app termination, and clear it only after confirmed removal, a detected reinstall, or explicit manual removal.
- Reconcile with a manifest scan that distinguishes complete absence from filesystem/read errors.

- [x] **Step 1: Write failing Rust tests** for pending-state lifecycle, failed/inconclusive scans preserving the library, completed Epic removal clearing state, and explicit removal deleting only the selected game plus dependent GOG DLC.
- [x] **Step 2: Run the targeted Rust tests**; verify failures identify the missing lifecycle/removal behavior.
- [x] **Step 3: Implement persistence and reconciliation** before `load_shelf` returns and before launcher scan results are produced. On Epic uninstall, save the original manifest install location before process launch; preserve existing Steam/GOG flows.
- [x] **Step 4: Implement and register `remove_game`** using existing shelf-lock, validation, write, and artwork-pruning patterns. Ensure it has no call path to an uninstaller.
- [x] **Step 5: Run the targeted Rust tests** and `cargo test --manifest-path src-tauri/Cargo.toml`; verify all pass.

### Task 3: Expose distinct removal and uninstall actions in the couch UI

**Files:**
- Modify: `src/types.ts` if a returned type is needed
- Modify: `src/shelf.ts` (typed `removeGame` invoke)
- Modify: `src/App.tsx` (management action choices, remove handler, focus/input state)
- Modify: `src/i18n.ts` (English and Vietnamese copy)
- Test: `tests/epicUninstallRecovery.test.mjs`

**Interfaces:**
- Add `removeGame(id: string): Promise<Shelf>` in `src/shelf.ts`, normalizing the returned theme as existing shelf mutations do.
- Management choices are `"cancel" | "remove" | "uninstall"`; Cancel is initially selected.
- The removal action says it removes the entry from G-Spot only and does not uninstall the game.

- [x] **Step 1: Write failing frontend tests** for localized action copy, removal/uninstall separation, the no-uninstaller removal path, and keyboard/gamepad-accessible three-choice navigation with Cancel as default.
- [x] **Step 2: Run `node --test --experimental-strip-types tests/epicUninstallRecovery.test.mjs`**; verify expected missing-action failures.
- [x] **Step 3: Implement the typed IPC wrapper and UI flow**. Keep uninstall disabled when no plan exists but leave removal enabled; on removal apply the returned shelf, recover focus/selection, and clear artwork request caches.
- [x] **Step 4: Run the focused frontend test**; verify all assertions pass.

### Task 4: Full regression and build

**Files:**
- Verify only; update docs if implementation details require changing the approved spec.

- [x] **Step 1: Run all frontend tests** with `node --test --experimental-strip-types tests/*`.
- [x] **Step 2: Run `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml`.**
- [x] **Step 3: Run `git diff --check` and inspect the final diff** for unintended capability or launch behavior changes.
- [ ] **Step 4: In the desktop app, verify Epic uninstall pending/retry, successful cleanup after Epic exits, manual remove while installed, no-uninstaller removal, Cancel default, and keyboard/gamepad operation.**
