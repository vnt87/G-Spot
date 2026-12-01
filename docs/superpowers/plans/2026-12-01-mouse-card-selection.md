# Mouse Card Selection Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Allow mouse users to select game cards in both editions without allowing mouse clicks to launch a game.

**Architecture:** Reuse the existing card click targets and selection flows. Tiny pure selection helpers make focused-card clicks no-ops and are exercised with Node/Rust unit tests; hero clicks no longer activate the selected game. Card hover adds a subtle visual cue without affecting keyboard/gamepad focus.

**Tech Stack:** React 19 + TypeScript + CSS; Rust edition 2024 + GPUI.

**Spec:** `docs/superpowers/specs/2026-12-01-mouse-card-selection-design.md`

## Global Constraints

- Cards select on pointer click only; a click must never launch a game.
- Launch remains on the existing explicit keyboard Enter or gamepad confirm action.
- Preserve Add-card click-to-add and all keyboard/gamepad navigation.
- Footer hints remain instructional and are not made clickable.
- Keep the hover treatment subtle and do not replace selected/focus styling.

## Review Focus

- Clicking the selected game cannot launch it: verify card click and former hero click paths.
- Clicking a different game selects it but does not launch it: verify in both editions.
- Keyboard/gamepad confirm still launches the selected game: verify existing activation wiring is unchanged.
- The Add card still opens its existing add flow on click: verify Tauri and GPUI.
- Hover must not obscure selection state or apply to touch-only input: inspect scoped hover styling.

---

### Task 1: Tauri shelf pointer behavior

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/App.css`
- Create: `src/cardPointer.ts`
- Create: `tests/cardPointer.test.ts`
- Modify: `tests/rearrangeIntegration.test.ts`

**Interfaces:**
- Consumes existing `selectIndex(gameIndex)` and `activateRef.current()` keyboard/gamepad wiring.
- Produces `pointerSelection(currentIndex: number, clickedIndex: number): number | null`, pointer-only selection behavior, and a hover treatment for `.card`.

- [x] Add Node tests proving `pointerSelection(2, 2) === null` and `pointerSelection(2, 5) === 5`.
- [x] Run `node --test --experimental-strip-types tests/cardPointer.test.ts`; it failed as expected because the helper was missing.
- [x] Implement `pointerSelection` in `src/cardPointer.ts` and use it in the card click handler; a `null` result does nothing, otherwise call `selectIndex` with the returned index.
- [x] Remove the hero section's click-to-activate handler and update the integration assertion; the new assertion failed when the handler was temporarily restored.
- [x] Preserve Add-card click behavior.
- [x] Add a subtle `:hover` treatment scoped to hover-capable, fine-pointer devices, while retaining focus/selected styling.
- [x] Run `node --test --experimental-strip-types tests/cardPointer.test.ts` (2/2) and `node --test --experimental-strip-types tests/pointerMode.test.ts` (3/3).
- [x] Run `npm run build`; passed.

### Task 2: GPUI shelf pointer behavior

**Files:**
- Modify: `gpui-app/src/ui.rs`
- Modify: `gpui-app/src/main.rs`

**Interfaces:**
- Consumes existing `Shelf::select(index, direction, cx)` and explicit `Shelf::activate(window, cx)` paths.
- Produces `pointer_selection(current_index: usize, clicked_index: usize) -> Option<usize>`, card-click selection only, and a subtle GPUI hover treatment.

- [x] Add Rust unit tests proving `pointer_selection(2, 2) == None` and `pointer_selection(2, 5) == Some(5)`. Red run failed because the helper was missing.
- [x] Run `cargo test --manifest-path gpui-app/Cargo.toml pointer_selection -- --test-threads=1`; it failed as expected because the helper was missing.
- [x] Implement `pointer_selection` in `gpui-app/src/main.rs` and use it in the card handler so no pointer branch calls `activate`.
- [x] Preserve Add-card click-to-add behavior.
- [x] Add a restrained hover style to interactive game cards without replacing the selected border.
- [x] Run pointer selection tests (2/2), cursor tests (6/6), and GPUI suite (100 passed, 3 known temp-directory failures skipped, 5 ignored).

### Task 3: Review both editions

**Files:**
- Review: `src/App.tsx`, `src/App.css`, `gpui-app/src/ui.rs`
- Modify: `AGENTS.md`, `CHANGELOG.md`

- [x] Confirm mouse paths cannot call game activation, and keyboard/gamepad confirmation remains wired to activation.
- [x] Update the documented frontend behavior to state that card clicks select only; update the unreleased changelog.
- [x] Run `rustfmt --edition 2024 --check --config skip_children=true gpui-app/src/main.rs gpui-app/src/ui.rs`; passed.
- [x] Inspect `git diff`; only this feature's files are changed. GPUI tests filter the three known temp-directory failures.
