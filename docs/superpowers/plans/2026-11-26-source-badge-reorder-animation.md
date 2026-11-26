# Source Badge and Reorder Animation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the hero source mark as tall as its status line and align the full-size rearrangement card with the game title, with smooth lift and drop motion.

**Architecture:** Size and center the badge using status-relative `em` values. Measure the hero heading relative to the shelf to set the lifted card's top. Track raising, held, and dropping phases so drop/cancel animations finish before clearing reorder state.

**Tech Stack:** Existing React/TypeScript, CSS, and Node `node:test`; no dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-source-badge-and-reorder-animation-design.md`

## Global Constraints

- Keep the lifted game full-size and keep the insertion-slot label readable.
- Preserve keyboard/gamepad behavior, shelf dimming, reduced-motion support, and order persistence.
- Do not change source accessibility labels or reorder semantics.

## Review Focus

- Long/two-line hero titles and window resizes → measure title-to-shelf position and recalculate on resize.
- Cancel, unchanged drop, and successful drop → all complete the downward animation and release reorder mode.
- Reduced-motion users → use brief non-spatial opacity transitions.
- Badge contrast and baseline → regression test its `em` sizing/alignment rule against `.status`.

---

### Task 1: Scale the badge and animate title-aligned rearrangement

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/App.css`
- Test: `tests/sourceBadgeLayout.test.ts`
- Test: `tests/rearrangeIntegration.test.ts`

**Interfaces:**
- Consumes existing `.hero h1`, `.shelf`, `reorderState`, and `setReorder`.
- Adds a `ReorderPhase` state with `"raising" | "held" | "dropping"` phases.
- Uses the existing shelf layout effect to set the lifted card's measured `top`.

- [x] **Step 1: Add failing regression tests**

Assert the source mark is sized relative to the status line. Assert the lifted card is aligned using measured heading/shelf geometry, includes raise/drop phases, and is not cleared before its drop animation ends. Update the old fixed `top: -32px` assertion.

- [x] **Step 2: Verify RED**

Run: `npm run test:shortcuts; npm run test:reorder`
Expected: the new sizing, measured alignment, and phase assertions fail against the fixed offset and immediate removal.

- [x] **Step 3: Implement badge sizing and measured card placement**

Set the badge and status to matching `clamp(18px, 1.35vw, 24px)` type, with a 1.25 line-height/mark height, and move the top spacing from the status paragraph to its row. Measure the title and shelf rectangles in the existing layout effect and assign the resulting title-relative top to `.card.reorder-lifted`.

- [x] **Step 4: Implement raising and dropping phases**

Start in `raising`, transition to `held` after the raise animation, and set `dropping` for cancel, unchanged drop, successful drop, and failed save. Clear reorder state only when the lifted card's drop animation ends. Use reduced-motion opacity-only keyframes.

- [x] **Step 5: Verify GREEN and build**

Run: `npm run test:shortcuts; npm run test:reorder; node --test --experimental-strip-types tests/*; npm run build`.
Expected: all tests and strict TypeScript/Vite build pass. Browser-check the drop label, title alignment, and raise/drop motion.

Result: all 32 Node tests and `npm run build` passed. Browser preview at 1082×764 measured the badge/status center offset at 0 px, and lifted-card/title top offset at 0 px; the Drop label remained visible. Escape triggered the drop phase and removed the overlay after its animation. No browser console errors.

- [x] **Step 6: Deploy and publish**

Confirmed G-Spot was closed, built the release executable with `npm run tauri -- build --no-bundle`, and deployed it to `%LOCALAPPDATA%\G-Spot\g-spot.exe`.
SHA-256: `E3529BA0C0492487CFB950938048CB58A3CDF632FAE293DCF4E57D6D9580A2B2`.
