# Shelf card and heading overlap — design

## Intent

Stop the focused cover from being clipped when its upward movement reaches the heading area, while preserving the existing card-switch lift.

## Approaches

- **Allow vertical overflow (chosen):** keep the shelf clipped horizontally, but let focused cards paint upward beyond its top edge. Keep the hero copy painted above overlapping cards for readability. This preserves the current animation and allows the artwork to extend naturally into the heading space.
- **Soften the lift:** reduce the upward movement or scale until it stays inside the shelf. This avoids overlap but changes the transition the user wants to retain.

## Design

Change the normal shelf clipping from `overflow: hidden` to horizontal clipping with visible vertical overflow, matching the existing rearrangement shelf behavior. Ensure the heading remains visually above any card artwork that overlaps its area. Keep the card's own rounded overflow clipping, horizontal shelf crop, carousel movement, and reduced-motion behavior unchanged.

Add a regression test for the shelf overflow and heading/card stacking rules. Verify in the browser that the top of a focused cover is no longer cut off, horizontal off-screen cards remain cropped, and the heading remains legible.
