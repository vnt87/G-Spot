# Controller manual illustration implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the Settings diagram read like a figure in a printed console manual.

**Architecture:** Redraw the local SVG in `src/ControllerDiagram.tsx`. Keep the existing scheme mapping and translated accessible name; use `src/App.css` for line weights, surface tones and sizing.

**Tech Stack:** React, TypeScript, SVG, CSS.

**Spec:** `docs/superpowers/specs/2026-11-25-controller-manual-art.md`

## Global constraints

Local original artwork; existing face colors, physical actions and localized description. Hatching only on grip undersides.

## Review focus

- Silhouette recognizable with labels hidden.
- Stick positions match each scheme.
- Shoulder leaders end at distinct controls.
- Long center labels fit at the smallest supported window.
- Line weights remain distinct in Night, Physical and Famicom.

---

### Task 1: Redraw and inspect the plate

**Files:** `src/ControllerDiagram.tsx`, `src/App.css`. Preserve the `ControllerDiagram({ scheme, language })` interface.

- [ ] Capture the current diagram at Settings size as the visual baseline.
- [ ] Draw a front elevation with tapered grips, recessed bridge, individual shoulder caps and trigger lips. Give the silhouette the strongest stroke; use lighter strokes for seams and stick rims.
- [ ] Place paired low sticks for PlayStation; swap the D-pad and left stick positions for Xbox and Nintendo. Keep face symbols on their caps and route short shoulder leaders outside the shell.
- [ ] Inspect Settings in browser preview in all three schemes and themes, including at 960×540. Check the five review conditions above and the diagram’s accessible name in English and Vietnamese.
- [ ] Run `npm run build` and `node --experimental-strip-types --test tests/controller-labels.test.mjs tests/controller-diagram-copy.test.mjs`. Both must pass.
