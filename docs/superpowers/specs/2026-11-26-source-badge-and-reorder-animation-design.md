# Source badge and reorder animation design

## Intent

Make the source mark legible beside the hero status and make rearrangement read as a clear lift/drop interaction.

## Goals

- Size the source mark to the status line's visual height and align it centrally, avoiding the superscript appearance.
- Align the full-size lifted card's top edge with the hero game title rather than using a viewport-independent negative offset.
- Keep the insertion-slot label unobstructed.
- Animate the card upward when rearrangement begins and downward when it is dropped or cancelled.
- Preserve keyboard/gamepad behavior, dimming, reduced-motion support, and persisted ordering.

## Approaches

- **Measure and animate (recommended):** measure the hero title relative to the shelf, position the full-size card at that top edge, and use explicit raising/held/dropping phases so the card remains mounted through the drop animation. Size the badge in `em` units against the status typography. This stays aligned across window sizes and title lengths.
- **Use larger fixed CSS offsets and transition the transform:** fewer state changes, but the card can miss the title or cover the insertion label when the layout changes; immediate unmount also prevents a real drop animation.

## Design

The source mark will use a height slightly larger than the status font size and remain vertically centered on the text row. The lifted card will be positioned using the measured hero heading and shelf rectangles, with its dimensions unchanged. Reorder state will distinguish raising, held, and dropping so both cancel and successful drop animate the lifted card back down before it is removed. Reduced-motion users receive a short, non-spatial fade/opacity transition.

No changes are intended to game ordering semantics, the shelf dimmer, source accessibility names, or storage.
