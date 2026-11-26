# Rearrange games on the shelf

## Intent

Let players change game order from the couch without using pointer drag-and-drop, and reserve keyboard ↑ for rearranging rather than Settings.

## Goals

- Open Settings with keyboard comma; controller Start remains its Settings control.
- Enter rearrangement with keyboard ↑ or controller D-pad ↑.
- Lift the selected game visually out of the deck and let left/right choose an insertion gap.
- Confirm with keyboard ↓/Enter or controller D-pad ↓/A; cancel with Esc/Backspace or controller B.
- Persist the new order using existing shelf storage; keep Add at the end and outside the reorder targets.
- Include the pending source-logo correction in the same deployed build: show the logo in selected-game hero details after the status, not over cover art.

## Non-goals

- Changing the library schema, game IDs, artwork, or game metadata.
- Drag-and-drop or pointer-only reordering.
- Reordering the Add card.
- Changing controller Start as the Settings shortcut or the existing Settings navigation.

## Approaches considered

- **Insertion gaps (chosen):** lift one game out of the array visually, navigate the open gaps among the remaining games, and insert on confirmation. This matches “drop to another location” and supports moving to the beginning/end.
- **Swap with another game:** select a neighbor and swap on confirmation. Simpler, but is not a drop location and makes moving several places less clear.

## Design

- Shelf mode: keyboard comma opens Settings; keyboard ↑ enters rearrangement. Controller Start opens Settings; controller D-pad ↑ enters rearrangement.
- Rearrangement mode has one selected game temporarily lifted from the deck. Its original order remains unchanged until confirmation. The remaining games show a clear insertion marker at one of the `games.length` valid gaps; left/right moves the marker with wraparound. The Add card remains last and is not a gap target.
- Keyboard ↓ or Enter and controller D-pad ↓ or A confirm. Keyboard Esc/Backspace and controller B cancel. Cancel discards the pending move. On confirm, insert the game at the chosen gap, save via the existing whole-shelf `save_shelf` flow, and keep that game selected. On save failure, restore/retain the original order and show the existing localized error toast.
- While rearranging, ignore ordinary shelf actions such as launch, uninstall, cover selection, and Settings so they cannot accidentally activate the lifted game.
- Announce rearrangement mode, selected game, candidate position, and completion/cancel through accessible status text; keep every operation available by keyboard and standard gamepad.
- Source logos appear only in the hero details directly after the status line (e.g. “On this PC”), never on cover art.

## Left to the builder

- Animate the selected card lifting with existing motion conventions and honor `prefers-reduced-motion`.
- Keep the carousel's listbox/option semantics valid during the transient reorder state and return focus/selection to the moved game after commit or cancel.
- Verify moving first↔last, dropping at the original position, cancel, save failure, and Add-card boundary behavior.
