# Shelf Card Heading Overlap Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prevent the active cover from being clipped when its upward transition overlaps the heading area.

**Architecture:** Make the shelf clip horizontally but allow vertical overflow, then layer the hero copy above the shelf so overlapping artwork remains behind readable text. Preserve the card's own rounded overflow clip and all existing transition/reduced-motion rules.

**Tech Stack:** Existing CSS and Node `node:test`; no dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-shelf-card-heading-overlap-design.md`

## Global Constraints

- Keep horizontal shelf cropping.
- Allow focused card artwork to extend vertically beyond the shelf.
- Keep hero copy visible above overlapping card artwork.
- Do not change card dimensions, focus lift, or reduced-motion behavior.

## Review Focus

- Active card moving above shelf top → artwork remains visible; `tests/shelfArtworkOverlap.test.mjs`.
- Neighbor cards past the viewport edge → horizontal overflow remains clipped; same test and browser check.
- Card's rounded image corners → card retains its own `overflow: hidden`; same test.
- Heading/card overlap → hero is stacked above the shelf; same test and browser check.

---

### Task 1: Allow visible vertical shelf overflow

**Files:**
- Modify: `src/App.css`
- Test: `tests/shelfArtworkOverlap.test.mjs`

**Interfaces:** CSS-only; no component or IPC contract changes.

- [x] **Step 1: Write the failing regression test**

Add a test asserting `.shelf` uses `overflow-x: clip` and `overflow-y: visible`, `.hero` stacks above the shelf, and `.card` retains `overflow: hidden`.

- [x] **Step 2: Verify RED**

Run: `node --test --experimental-strip-types tests/shelfArtworkOverlap.test.mjs`
Expected: FAIL because the normal shelf currently clips both axes and hero/shelf share the same stacking level.

- [x] **Step 3: Implement the CSS layout**

Set the normal `.shelf` overflow axes to `clip` horizontally and `visible` vertically. Raise `.hero` above the shelf in stacking order so its copy paints over cards that extend upward. Leave card-level overflow clipping and the rearrangement overrides intact.

- [x] **Step 4: Verify GREEN and visual behavior**

Run: `node --test --experimental-strip-types tests/shelfArtworkOverlap.test.mjs tests/rearrangeIntegration.test.ts`; `npm run build`.
Expected: tests and build pass. In browser preview, confirm the focused card is not cut at the shelf top, cards remain cropped horizontally, and heading text remains above overlapping art.
