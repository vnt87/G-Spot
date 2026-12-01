# Mouse Card Selection Design

**Status:** Approved

## Intent
Make the game shelf practical to browse with a mouse, like Steam Big Picture, without making accidental game launches possible.

## Goals
- Clicking any game card selects it in both the Tauri and GPUI editions.
- Clicking an already-selected game card is a no-op; it never launches.
- Game launching remains available only through the existing explicit keyboard Enter or gamepad confirm action.
- Remove other mouse paths that invoke game activation, including clicking the hero area.
- Add a restrained hover treatment to cards that does not replace the selected/focus treatment.
- Keep the Add card's existing click-to-add behavior and leave the footer key/action hints instructional.

## Non-goals
- Making footer hints clickable.
- Adding pointer-only launch controls or changing keyboard/gamepad navigation.
- Changing card selection semantics for non-pointer input.

## Approaches
- **Reuse the existing card targets (recommended and approved):** retain current card hit areas and selection logic, change focused-card pointer clicks to no-ops, remove hero click-to-activate, and add hover styles in each edition. This keeps the current layout and makes mouse launch impossible.
- **Add separate mouse controls:** introduces extra affordances and hit targets without improving the existing card-selection flow, so it is not chosen.

## Implementation notes
- Tauri: keep card click selection in `src/App.tsx`, remove activation of a focused game and the hero click handler, add a subtle hover style for non-touch pointer devices in `src/App.css`.
- GPUI: keep card hit targets in `gpui-app/src/ui.rs`, make a card click select only (including no-op when already selected), add the hover style using GPUI's existing style APIs.
- Verify the focused game cannot launch through mouse clicks while the existing keyboard/gamepad confirm path still launches it. Verify both editions and the Add-card behavior.
