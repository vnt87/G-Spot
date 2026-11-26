# Game source badges and quick BGM mute

## Intent

Make each game's launcher source recognizable while browsing, and let players mute/unmute launcher background music quickly, especially with a controller.

## Goals

- Show a small source mark in the selected game's hero details for Steam, Epic Games, GOG, and custom executables.
- Use recognizable, brand-correct logos for Steam, Epic Games, and GOG; do not use text as the visual badge.
- Keep source names available to assistive technology.
- Toggle the existing persisted BGM preference from keyboard or controller without changing SFX.

## Non-goals

- Adding new source metadata to persisted game records or migrating the library format.
- Making controller shortcuts configurable.
- Changing the existing Settings audio controls or audio tracks.

## Approaches considered

- **Card badge vs. hero-only source:** a mark over each game card or in the selected game's hero details. The user clarified they expect it under the game heading/status, not over cover art; use the hero details.
- **Controller shortcut:** long-press the currently unused LB, or use a button chord. Chords risk conflicting with existing mappings such as RB for uninstall; use a one-second LB hold. Add `M` as the keyboard shortcut.
- **Logo assets:** use vendor-sourced SVG brand marks or use word labels/handmade approximations. Use sourced SVG logos; a generic executable symbol represents Custom because it has no launcher brand.

## Design

- Infer Steam/Epic/GOG from the existing stable game ID prefixes (`steam-`, `epic-`, `gog-`); other linked local executable paths are Custom. No persisted schema change.
- Show the corresponding source logo in a compact row immediately after the hero status (such as “On this PC”). Do not overlay logos on cover art or cards. Give the mark an accessible source name.
- Bundle all assets locally. Use official Valve Steam artwork with its required ® mark and legal attribution; use sourced Simple Icons SVGs for Epic Games and GOG after verifying their terms. Use a generic executable glyph for Custom.
- On the shelf, `M` toggles `audioPreferences.bgmEnabled`; holding standard gamepad LB for one second does the same. Keep BGM preference persistence and existing synchronization behavior; do not mute SFX.
- Show localized feedback for the toggle and update the visible mute state/accessible label. Ignore keyboard shortcut handling while the user is typing in an editable field.
- Preserve existing keyboard/gamepad navigation, uninstall mapping, accessibility roles, reduced-motion behavior, and theme styling.

## Left to the builder

- Select the exact sourced SVG variants and size/placement after checking the current card layouts and all three themes.
- Ensure the long-press is edge-triggered once per hold, resets on release/disconnect, and does not repeat while held.
- Verify shortcut feedback and accessibility in English and Vietnamese.
