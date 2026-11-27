# Custom Games Scan With Review

## Intent

Find custom games in each drive's root-level `Games` folder and let the user
review candidates before any are added to the shelf. This extends the existing
startup scan for Steam, Epic, and GOG without silently importing custom games.

## Approaches

- **Settings-only scan:** predictable and avoids scanning at startup, but does
  not match the requested startup review.
- **Startup scan with review (recommended):** scan at startup and present
  candidates for approval before saving them. This uses the existing scan
  lifecycle while keeping the user in control.

## Design

- At startup, scan root-level `Games` directories on available drives. Search
  within those folders for `.exe` and `.lnk` candidates; do not crawl the rest
  of each drive.
- Present new candidates in a review screen/dialog. Users can select which
  candidates to add, confirm, or dismiss. Dismissing candidates does not add
  them to the shelf.
- Filter out known games/links and apply the existing safe executable/shortcut
  validation. Only confirmed candidates are persisted.
- Keep existing Steam, Epic, and GOG discovery and import behavior unchanged.
- Only custom-game candidates require confirmation before being added.
- Preserve keyboard/gamepad access and English/Vietnamese localization.

## Non-goals

- Searching arbitrary folders or crawling entire drives.
- Launching candidates or modifying/removing files on disk.
- Adding candidates before explicit user confirmation.
