# Inline source mark design

## Intent

Place the selected game's launcher mark beside its “On this PC” status without adding a separate line that disrupts the hero layout.

## Goals

- Render the status and source mark together on one baseline.
- Match the mark's color to the status text and size it as a compact inline symbol.
- Keep the accessible source name and decorative image treatment.
- Do not place marks over cover art or alter other hero details.

## Approaches

- **Inline status row (chosen):** wrap the status and mark in one inline-flex row; the mark inherits status color and aligns to its center. This directly matches the requested placement and removes the extra row.
- **Keep separate elements and position with CSS:** visually aligns two separate blocks, but is more fragile and retains unnecessary layout spacing.

## Design

Replace the separate status paragraph and logo span with a status row. The text remains “On this PC” (or the existing localized status); the existing source icon follows it at roughly the text's cap height and inherits the status color. Keep the source's accessible label on the wrapper and the image decorative. Preserve the current spacing for DLC count and artwork credit below.

## Left to the builder

- Choose the exact icon scale and small gap to align with the existing large hero typography.
- Add a layout regression test ensuring the status and source mark share one row and no separate mark row remains.
