# Rearrange Game Shelf Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let keyboard and controller users rearrange the game deck with an insertion-gap flow, remap keyboard Settings to comma, and deploy the pending hero-logo placement correction with the feature.

**Architecture:** Add pure, unit-tested reorder helpers for begin/move/commit. Integrate transient rearrangement state into the existing React carousel and gamepad loop; save confirmed order through existing `saveShelf`/`toDraft` APIs. Keep Add outside the movable list and keep Settings on controller Start.

**Tech Stack:** React 19 + TypeScript ~6, Vite 8, Tauri 2 / Rust 2024, Node built-in `node:test`; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-rearrange-game-shelf-design.md`

## Global Constraints

- Keyboard comma opens Settings; keyboard ↑ enters rearrangement.
- Controller Start opens Settings; controller D-pad ↑ enters rearrangement.
- Confirm with keyboard ↓/Enter or controller D-pad ↓/A; cancel with Esc/Backspace or controller B.
- “The Add card remains last and is not a gap target.”
- Preserve the persisted library schema, game metadata, artwork, source classification, and existing navigation/accessibility semantics.
- Use the existing gamepad polling loop; do not add another polling loop or dependency.
- Save confirmed order through the existing whole-shelf `save_shelf` flow; leave the original order unchanged on cancel or save failure.
- The selected source logo belongs in the hero details after the status line and never overlays cover art.

## Review Focus

- No selection/Add focused or fewer than two games → rearrangement must not start or include Add as a movable item, covered by Task 1 `beginReorder` tests.
- Moving left/right through first and last insertion gaps → wrap among exactly `games.length` gaps, covered by Task 1 wrap tests.
- Moving a first, middle, or last game to another position or its original position → preserve all other relative order and no-op correctly, covered by Task 1 insertion tests.
- Cancel or failed save → preserve original order; confirm saves once and keeps the moved game selected, covered by Task 2 manual checks.
- Settings/remapping and modal states → comma opens Settings, ↑ no longer does, and reorder input does not leak into shelf launch/uninstall actions, covered by Task 2 manual checks.

---

### Task 1: Pure insertion-gap reorder operations

**Files:**
- Create: `src/gameReorder.ts`
- Test: `tests/gameReorder.test.ts`
- Modify: `package.json` (reorder test script)

**Interfaces:**
- Produces `type ReorderState = { gameId: string; originalIndex: number; dropSlot: number }`.
- Produces `beginReorder<T extends { id: string }>(games: readonly T[], selectedIndex: number): ReorderState | null`.
- Produces `moveDropSlot(state: ReorderState, delta: -1 | 1, slotCount: number): ReorderState`.
- Produces `insertGameAt<T>(games: readonly T[], fromIndex: number, dropSlot: number): T[]`.
- `slotCount` is the number of valid insertion gaps; for a deck with `N` games it is `N`.

- [x] **Step 1: Write failing tests**

In `tests/gameReorder.test.ts`, add tests asserting:
- `beginReorder` starts with `dropSlot === selectedIndex`; it returns `null` for an invalid selection and fewer than two games.
- `moveDropSlot` wraps from first to last and last to first for `slotCount === games.length`.
- `insertGameAt` correctly moves a middle game to the first and last gap, preserves other games' relative order, leaves the input unchanged, and preserves order when dropped at its original slot.

- [x] **Step 2: Verify RED**

Run: `node --test --experimental-strip-types tests/gameReorder.test.ts`
Expected: FAIL because `src/gameReorder.ts` does not exist yet.

- [x] **Step 3: Implement the pure helpers**

Implement the declared interfaces in `src/gameReorder.ts`. Clamp invalid indexes defensively or return the unchanged state/list, as appropriate; never mutate the input array.

- [x] **Step 4: Verify GREEN and expose the test command**

Add `test:reorder` to `package.json`.

Run: `npm run test:reorder`
Expected: all reorder helper tests pass.

---

### Task 2: Rearrangement mode, control remap, and deployment

**Files:**
- Modify: `src/App.tsx` (keyboard handlers, gamepad loop, reorder state, save, announcements, footer hints, hero logo correction)
- Modify: `src/App.css` (lifted card, insertion marker, reduced-motion styling)
- Modify: `src/i18n.ts` (English/Vietnamese mode, instruction, confirmation, and failure strings)
- Test: existing `tests/sourceBadgeLayout.test.ts`

**Interfaces:**
- Consumes Task 1 helpers: `beginReorder`, `moveDropSlot`, `insertGameAt`, `ReorderState`.
- Produces a transient `reorderState: ReorderState | null` in `App.tsx`; null means ordinary shelf mode.

- [x] **Step 1: Remap keyboard Settings and enter-reorder controls**

In the shelf keyboard branch, map comma to `openSettings()` and ArrowUp to `beginReorder()`. In the controller shelf branch, map D-pad Up to `beginReorder()` and keep Start mapped to `openSettings()`. Do not change arrow navigation inside Settings.

- [x] **Step 2: Add an explicit rearrangement input branch**

While `reorderState` is active:
- Left/right update only the insertion slot using `moveDropSlot`.
- Down/Enter/A commits; Esc/Backspace/B cancels.
- Ignore normal activation, uninstall, cover, and Settings actions.
- Cancellation discards transient state without changing `games`.

- [x] **Step 3: Render the lifted card, candidate gap, and accessible instructions**

Render the lifted game as a floating card outside the listbox, show a marker at the selected insertion gap among the remaining games, and center the carousel on the active gap. Announce the game and candidate position with a polite live status. Change footer hints to show move/drop/cancel controls during rearrangement. Keep Add after all games and never make it a destination. Honor reduced motion across themes.

- [x] **Step 4: Persist a confirmed reorder**

Use `insertGameAt(games, reorderState.originalIndex, reorderState.dropSlot)`. If the resulting order is unchanged, leave mode without writing. Otherwise save `reordered.map(toDraft)` through `saveShelf`; on success apply the returned shelf and keep `reorderState.gameId` selected. On failure leave the original order intact, exit rearrangement, and use the existing localized error toast.

- [x] **Step 5: Keep the source logo in the selected hero details**

Keep the logo directly after the selected game's status line (e.g. “On this PC”) and remove any source mark from card markup. Run the existing layout regression test.

- [x] **Step 6: Run task verification**

Run: `npm run test:reorder`
Expected: helper tests pass.

Run: `npm run test:shortcuts`
Expected: shortcut and source-logo layout tests pass.

Run: `npm run build`
Expected: strict TypeScript check and Vite build pass.

Browser-preview checks: keyboard ↑ starts reorder and comma opens Settings; left/right cycles and centers the candidate gap; Enter commits and Esc cancels; Add remains last; the lifted card is outside the option list while the gap is active. Physical gamepad input, desktop restart persistence, and induced save failure were not manually exercised; those use the existing gamepad loop and `saveShelf` path.

- [x] **Step 7: Build and deploy**

Confirm G-Spot is closed without terminating it. Run `npm run desktop:build`.
Expected: release build succeeds and deploys to `%LOCALAPPDATA%\G-Spot\g-spot.exe`.

---

### Final verification

- [x] `npm run test:reorder` passes.
- [x] `npm run test:shortcuts` passes.
- [x] `npm run build` passes.
- [x] `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` passes.
- [x] `cargo test --manifest-path src-tauri/Cargo.toml` passes.
- [x] `npm run desktop:build` deploys the verified release executable.
