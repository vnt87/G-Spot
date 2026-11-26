# Source status row and rearrange focus design

## Intent

Tighten the selected-game hero layout and make rearrangement easier to follow visually.

## Goals

- Show the source logo inline on the same row and in the same color as “On this PC”.
- Keep the rearranged game card at its normal size and fully visible.
- Dim surrounding interface/background during rearrangement while leaving the cards and insertion marker bright.
- Preserve cover art, source labels for assistive technology, controls, and reduced-motion behavior.

## Approaches

- **Inline source status; full-size lifted card over a dimmed layer (chosen):** group status and icon in one inline row; allow vertical overflow for the lifted card; place a dim layer behind the shelf cards and above the rest of the interface. This matches both requests without shrinking or cropping the card.
- **Absolutely position status and icon separately; retain the scaled card:** can imitate the layout but remains fragile and keeps the reduced, clipped lifted card that the user disliked.

## Design

- Replace the standalone status paragraph and source-mark block with a single flex row. The icon inherits the status color, aligns vertically with the text, and remains accessibly named.
- Keep the lifted card at its natural card dimensions and place it slightly above the deck. The shelf clips horizontal overflow but allows vertical overflow so the lifted card cannot be cropped.
- During rearrangement, add a dim layer above the backdrop and non-card UI. Raise the shelf/cards and gap marker above that layer. Preserve the selected gap as the centered drop target.
- Do not modify cover artwork, ordering behavior, or persisted data.

## Left to the builder

- Choose an understated dim opacity and a small vertical lift that keep the full card visible at supported window sizes.
- Add regression checks for inline status markup and for the full-size, unclipped card/dimming layer rules.
