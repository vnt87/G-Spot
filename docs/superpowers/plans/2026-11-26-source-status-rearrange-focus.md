# Source Status and Rearrange Focus Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Put source logos on the “On this PC” row and keep the rearranged game card full-size and visible against a dimmed interface.

**Architecture:** Restructure the hero status and source mark into one inline row. During rearrangement, show the lifted game at its regular card dimensions, allow vertical overflow from the shelf, and layer a dimmer between non-card UI and the cards.

**Tech Stack:** Existing React/TypeScript, CSS, and Node `node:test`; no dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-source-status-and-rearrange-focus-design.md`

## Global Constraints

- “Show the source logo inline on the same row and in the same color as ‘On this PC’.”
- “Keep the rearranged game card at its normal size and fully visible.”
- “Dim surrounding interface/background during rearrangement while leaving the cards and insertion marker bright.”
- “Do not modify cover artwork, ordering behavior, or persisted data.”
- Preserve accessible source naming and reduced-motion support.

## Review Focus

- Source mark disappears or returns to its own line for games with extra DLC/art-credit details → keep the status row structurally independent, covered by Task 1 layout test.
- Card still clips vertically or dims with the background at the smallest supported window → assert overflow and layer rules; manually inspect browser preview.
- New dim layer blocks the insertion target or prevents operation feedback → keep shelf/cards above it and verify active gap in preview.

---

### Task 1: Inline source status and full-size rearrange focus

**Files:**
- Modify: `src/App.tsx` (status row, rearrange dimmer, shelf class)
- Modify: `src/App.css` (inline mark, overflow, lifted card, dimmer stacking)
- Test: `tests/sourceBadgeLayout.test.ts`
- Test: `tests/rearrangeIntegration.test.ts`

**Interfaces:**
- Consumes existing `selected.source`, `reorderState`, `.shelf`, `.track`, and `.reorder-lifted`.
- Produces `.hero-status-row` for the localized status and accessible source icon.
- Produces `.shelf.is-rearranging` and `.reorder-dim` to express stacking and clipping behavior.

- [x] **Step 1: Write failing layout regression tests**

Update the source layout test to assert the status and source-mark wrapper are in the same row and no separate standalone logo element remains.

Add integration assertions that:
- Rearrangement renders a dim layer and marks the shelf as rearranging.
- The lifted card does not use a reduced scale.
- The rearranging shelf clips horizontal overflow but leaves vertical overflow visible.
- The shelf is layered above the dimmer.

- [x] **Step 2: Verify RED**

Run: `npm run test:shortcuts; npm run test:reorder`
Expected: the new layout assertions fail against the current separate source row and scaled/clipped card.

- [x] **Step 3: Implement the inline source status row**

Replace the standalone status paragraph and logo span in `src/App.tsx` with `.hero-status-row`; preserve the wrapper’s accessible source label and decorative `<img>`. In `src/App.css`, align items on one baseline, inherit the status text color, and size the icon to the status text.

- [x] **Step 4: Keep the lifted card full-size and dim the rest**

Add `.is-rearranging` to the shelf during reorder and render an aria-hidden `.reorder-dim` layer. Use horizontal clipping with vertical overflow visible; place the lifted card at `top: -32px` with no scale transform. Layer the dimmer above the background/non-card UI and the shelf above the dimmer. Keep reduced-motion rules intact.

- [x] **Step 5: Verify GREEN**

Run: `npm run test:shortcuts; npm run test:reorder`
Expected: all source-layout and rearrange integration tests pass.

Run: `npm run build`
Expected: strict TypeScript check and Vite build pass.

Browser preview (1082×764): the status row and mark share a baseline; the lifted card measured 194×290 px (same as the other cards), with all bounds visible. The rest of the interface dimmed while the shelf and drop gap stayed bright. Browser console had no errors after reload.

- [x] **Step 6: Build and deploy**

Confirmed G-Spot was closed and ran `npm run desktop:build`.
Result: release build succeeded and deployed to `%LOCALAPPDATA%\G-Spot\g-spot.exe`. SHA-256: `DD283BED08424EC5E4D661F457C67B799C1790463C08273B42310D7CF1262A91`.

### Final verification

- [x] `npm run test:shortcuts` passes.
- [x] `npm run test:reorder` passes.
- [x] `npm run build` passes.
- [x] `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` passes.
- [x] `cargo test --manifest-path src-tauri/Cargo.toml` passes.
- [x] `npm run desktop:build` deploys the verified executable.
