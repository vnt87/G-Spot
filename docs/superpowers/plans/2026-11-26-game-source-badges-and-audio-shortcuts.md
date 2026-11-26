# Game Source Badges and Quick BGM Mute Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show brand-correct source icons on game cards and provide fast keyboard/controller BGM mute toggles.

**Architecture:** Derive a non-persisted source enum in Rust from the existing stable game ID prefixes and return it in `GameView`; React renders a bundled SVG mark for each source. The existing audio preference state remains the source of truth; keyboard M and a one-second LB hold toggle only `bgmEnabled`.

**Tech Stack:** Tauri 2 / Rust 2024, React 19 + TypeScript ~6, Vite 8, CSS, built-in Rust tests; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-game-source-badges-and-audio-shortcuts-design.md`

## Global Constraints

- Do not add source metadata to persisted game records or migrate the library format.
- Show Steam, Epic Games, GOG, and Custom using brand-correct logos; do not use text as the visual mark.
- Keep source names available to assistive technology; source marks belong in hero details and never over cover art.
- Toggle the existing persisted BGM preference from keyboard or controller without changing SFX.
- Ignore keyboard shortcut handling while the user is typing in an editable field.
- Do not add dependencies or a second gamepad polling loop.
- Preserve existing navigation, uninstall mapping, accessibility roles, themes, and reduced-motion behavior.

## Review Focus

- Existing IDs with `steam-`, `epic-`, `gog-` prefixes and all other IDs → correct derived source and Custom fallback, covered by Task 1 Rust unit tests.
- Existing v1/v2 libraries and saves → no schema change, covered by full Rust tests and manual shelf load/save.
- Selected hero details and game cards → logo appears after the status line and never overlays cover art, covered by Task 1 layout test and manual UI check.
- LB held continuously, released early, disconnected, or hidden mid-hold → at most one toggle per intentional hold and no delayed toggle after cancellation, covered by Task 2 manual gamepad checks.
- M pressed while focused in a text input → does not toggle; ordinary shelf and Settings keypresses do, covered by Task 2 manual keyboard checks.

---

### Task 1: Source identity and hero source marks

**Files:**
- Modify: `src-tauri/src/lib.rs` (`GameView`, `view_for`, and tests)
- Modify: `src/types.ts`
- Modify: `src/sampleLibrary.ts`
- Modify: `src/shelf.ts`
- Modify: `src/App.tsx` (hero detail row)
- Modify: `src/App.css` (source mark appearance in all themes)
- Create: `src/assets/source-icons/steam.jpg` (official Valve logo including ®)
- Create: `src/assets/source-icons/epic-games.svg`
- Create: `src/assets/source-icons/gog.svg`
- Create: `src/assets/source-icons/executable.svg`
- Create: `docs/superpowers/source-icon-attribution.md`
- Test: `tests/sourceBadgeLayout.test.ts`

**Interfaces:**
- Produces Rust `GameSource` serialized as `"steam" | "epic" | "gog" | "custom"` and a `source` field on `GameView`.
- Produces frontend `GameSource` with the same values and `Game.source`.
- `GameDraft` omits the derived `source`; the field is computed on shelf reads and preview writes.

- [ ] **Step 1: Add failing Rust source classification tests**

Add tests proving `game_source` maps IDs beginning `steam-`, `epic-`, and `gog-` to their respective sources, and maps an ordinary custom ID (including one with an `.exe` path) to `custom`.

- [ ] **Step 2: Run the focused tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml game_source`
Expected: FAIL because the classification helper is not implemented.

- [ ] **Step 3: Add derived source to the shelf view**

Implement `GameSource` and `game_source(game: &Game) -> GameSource` in `src-tauri/src/lib.rs`; add `source` to `GameView` and set it in `view_for`. Keep `Game` serialization/storage unchanged. Add the matching `GameSource`/`Game` types in `src/types.ts`; exclude `source` from `GameDraft`. Give preview games `custom` source and preserve/recompute that derived value in `src/shelf.ts`.

- [ ] **Step 4: Run focused source tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml game_source`
Expected: PASS for all four categories.

- [ ] **Step 5: Add sourced logo assets and attribution**

Bundle the official Valve Steam logo artwork with its included ®, plus current Simple Icons SVG marks for Epic Games and GOG. Record exact source URLs, Valve's required legal attribution, Simple Icons terms, and trademark disclaimer in `docs/superpowers/source-icon-attribution.md`. Use a generic executable SVG for Custom. Do not substitute text labels or create approximate brand marks.

- [ ] **Step 6: Render accessible hero source marks**

Render each selected game's logo directly after its hero status line (for example, after “On this PC”). Do not render source marks on cards or over cover art. Provide the source name to assistive technology; mark the decorative image itself as hidden from the accessibility tree. Style consistently across Night, Physical, and Famicom.

- [ ] **Step 7: Verify source badges**

Run: `npm run build`
Expected: strict TypeScript check and Vite build pass.

Manual check: inspect provider and custom games under all three themes; ensure the logo appears below the hero status, correctly identifies the source, is accessible, and never overlays cover art. Load and save an existing library and confirm the data format is unchanged.

---

### Task 2: Keyboard and controller BGM quick toggle

**Files:**
- Modify: `src/App.tsx` (keyboard and existing gamepad loop)
- Modify: `src/i18n.ts` (English/Vietnamese toggle feedback)
- Create: `src/audioShortcuts.ts`
- Test: `tests/audioShortcuts.test.ts`
- Modify: `package.json` (built-in Node test command)

**Interfaces:**
- Consumes existing `applyAudioPreferences(update)`, `audioPreferencesRef`, `showToast`, and existing gamepad polling loop.
- Keyboard shortcut: `M` toggles `bgmEnabled`.
- Controller shortcut: standard gamepad LB (button index 4) held for 1000 ms toggles `bgmEnabled` once.
- Neither shortcut changes `sfxEnabled`.

- [ ] **Step 1: Add localized feedback strings**

Add English and Vietnamese strings for BGM muted, BGM enabled, mute, and unmute. The shelf footer hint shows `M` or `Hold LB 1s` and labels the action based on the current `bgmEnabled` state, making the shortcut and current state visible/accessibly named.

- [ ] **Step 2: Implement keyboard toggle**

In the existing `keydown` handler, handle M before screen-specific navigation. Ignore it when the event target is an input, textarea, select, or content-editable element. Toggle only `bgmEnabled` through `applyAudioPreferences` and show the matching localized message.

- [ ] **Step 3: Implement an edge-triggered LB long-press in the existing gamepad loop**

Read standard button index 4. Start a one-second timer on the transition to pressed; when it elapses, toggle `bgmEnabled` once. Reset the timer and pressed state on release, controller disconnect, document hidden, or component cleanup. Do not repeat while held and do not change the existing RB uninstall behavior.

- [ ] **Step 4: Verify keyboard and controller behavior**

Run: `npm run test:shortcuts`
Expected: all shortcut state-machine tests pass.

Run: `npm run build`
Expected: strict TypeScript check and Vite build pass.

Manual checks:
- Press M on the shelf and Settings: BGM toggles and the localized confirmation matches the new state.
- Press M while focused in a text input: no toggle.
- Verify SFX remains unchanged, and the preference persists after restarting.
- Hold LB for less than one second: no toggle. Hold for at least one second: exactly one toggle. Keep holding: no repeat. Release and hold again: one more toggle.
- Disconnect or hide the controller during a hold: no late toggle.
- Confirm RB still opens uninstall as before.

---

### Final verification

- [ ] `npm run build` passes.
- [ ] `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` passes.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` passes.
- [ ] Complete the manual badge, keyboard, and gamepad checks above.
