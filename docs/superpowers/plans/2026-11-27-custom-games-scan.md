# Custom Games Scan With Review Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Discover `.exe` and `.lnk` games under each drive's root `Games` directory at startup and require the user to approve each import.

**Architecture:** Keep the existing Steam/Epic/GOG scan and automatic import behavior unchanged. Add a native custom-game discovery command, then show its candidates in a keyboard/gamepad-accessible review dialog; only selected candidates are persisted.

**Tech Stack:** Tauri 2 Rust commands and filesystem APIs; React 19/TypeScript; existing i18n, shelf IPC, and CSS conventions.

**Spec:** `docs/superpowers/specs/2026-11-27-custom-games-scan-design.md`

## Global Constraints

- Scan only root-level `Games` directories on available drives; recurse only within those directories.
- Discover only `.exe` and `.lnk` candidates, and do not execute or modify files during scanning.
- Do not persist custom candidates before explicit user confirmation.
- Leave Steam, Epic, and GOG discovery/import behavior unchanged.
- Preserve shelf ID/path safety, keyboard/gamepad reachability, English/Vietnamese localization, and reduced-motion behavior.
- Do not add dependencies; run `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml`.

## Review Focus

- No drives or no `Games` directories: startup scan completes without blocking launch or showing an empty review dialog. Test scanner returns an empty result.
- Unreadable directories or disappearing files: skip inaccessible entries and continue scanning. Test traversal helper against a missing/unreadable child where feasible.
- Duplicate paths and already-linked games: candidates appear once and existing links are excluded. Test normalized-path deduplication.
- Unsafe/unsupported files: only `.exe` and `.lnk` files are candidates; no file is launched or modified. Test extension filtering.
- User cancels or selects none: no custom game is saved. Test selection/confirmation behavior and manually verify in desktop flow.

---

### Task 1: Native custom-game discovery

**Files:**
- Modify: `src-tauri/src/lib.rs`
- Test: Rust unit tests in `src-tauri/src/lib.rs`

**Interfaces:**
- Produces: Tauri command `scan_custom_games() -> Result<Vec<ScannedGame>, String>`, registered in `tauri::generate_handler!`.
- Candidate records use the existing serialized `ScannedGame` shape. IDs must be deterministic from normalized paths and satisfy `valid_game_id`.

- [ ] **Step 1: Write failing Rust tests** for recursive discovery, `.exe`/`.lnk` filtering, stable IDs across repeat scans, duplicate suppression, and path exclusion when already present in the shelf.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml`** and confirm the new scanner tests fail.
- [ ] **Step 3: Implement drive enumeration and root `Games` traversal** in testable helpers, skipping unavailable drives and inaccessible entries; use existing normalization and `ScannedGame` conventions.
- [ ] **Step 4: Implement and register `scan_custom_games`**, loading existing shelf paths for filtering and running filesystem work on `spawn_blocking`.
- [ ] **Step 5: Run `cargo test --manifest-path src-tauri/Cargo.toml`** and confirm all tests pass.

### Task 2: Explicit custom-candidate review and import

**Files:**
- Modify: `src/shelf.ts`
- Modify: `src/App.tsx`
- Create: `src/CustomGamesReview.tsx`
- Modify: `src/App.css`
- Modify: `src/i18n.ts`

**Interfaces:**
- Consumes: `scan_custom_games` returning `GameDraft[]`-compatible candidates.
- Produces: review dialog props carrying candidates and callbacks for confirm-selected and dismiss; only the confirm callback saves selected drafts.

- [ ] **Step 1: Add translations** for review title/instructions, select-all, add-selected, dismiss, empty selection, and candidate count in English and Vietnamese.
- [ ] **Step 2: Add IPC wrapper** `scanCustomGames(): Promise<GameDraft[]>` in `src/shelf.ts`.
- [ ] **Step 3: Implement the review UI** with individually selectable candidates, select-all, confirm, and dismiss; preserve dialog semantics and keyboard/gamepad focus behavior.
- [ ] **Step 4: Add failing behavior tests where supported**; this project has no frontend test runner, so record manual checks for select/dismiss/no-selection in the verification step.
- [ ] **Step 5: Wire startup flow in `App.tsx`** to run custom discovery after the shelf loads and independently of the existing launcher scan. Do not show an empty dialog. Dismissal or zero selected candidates must not call `saveShelf`; confirmation saves only selected candidates after a fresh shelf read and filters any newly known IDs/links.
- [ ] **Step 6: After saving confirmed candidates**, refresh shelf state, queue automatic artwork for added games, and report the added count without changing existing launcher-scan notifications.
- [ ] **Step 7: Run `npm run build`** and verify strict TypeScript and Vite build pass.
- [ ] **Step 8: Manually verify using `npm run tauri dev`**: startup review appears only when candidates exist; keyboard/gamepad can select, confirm, and dismiss; dismissing or selecting none adds nothing; confirming selected games adds only those games; existing Steam/Epic/GOG imports remain unchanged.
