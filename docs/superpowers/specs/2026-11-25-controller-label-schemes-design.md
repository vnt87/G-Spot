# Controller Label Schemes

## Intent

Let couch users see button names and artwork that match their preferred controller, with PlayStation selected by default and classic colored PS1/PS2-style face-button symbols.

## Goals

- Persist a controller-label scheme: PlayStation (default), Xbox, or Nintendo.
- Update gamepad help hints and controller-related UI to use the selected scheme without changing standard gamepad button indices or control behavior.
- Show an accessible controller diagram in Settings with the selected scheme's face, shoulder, and trigger labels.
- Use original local vector artwork and CSS colors rather than depending on third-party or manufacturer image assets.
- Keep the setting keyboard/gamepad reachable and localize setting copy in English and Vietnamese.

## Non-goals

- Do not remap inputs or infer a controller brand from `Gamepad.id`.
- Do not alter keyboard hints or game-specific controls.
- Do not add external image or UI dependencies.

## Approaches

1. **Persisted scheme with generated vector diagram (selected):** Store the preference using the existing Rust state-file/Tauri settings pattern; centralize scheme labels and render an original SVG-style controller diagram. This gives consistent hints and avoids asset licensing and loading concerns.
2. **Text labels only:** Simpler, but does not meet the requested controller-diagram experience.
3. **External controller artwork:** Rejected because external assets add licensing, attribution, and packaging dependencies without improving the dynamic label mapping.

## Constraints and implementation calls

- Scheme mapping follows standard browser gamepad indices: face buttons remain positions 0–3; shoulder/trigger labels are presentation only.
- PlayStation face buttons use the classic colored symbols: Cross blue, Circle red, Square magenta, Triangle green. Xbox uses A/B/X/Y; Nintendo uses the requested Y/X/B/A layout. Shoulder and trigger labels are L1/R1 and L2/R2, LB/RB and LT/RT, or L/ZL and R/ZR, respectively.
- The preference defaults to PlayStation for old state files and browser preview, and persists with the rest of device state in the desktop app.
- The diagram is original vector artwork, locally bundled, and has accessible text describing the selected layout.
- Add the setting to the existing focus order and update the settings item count as needed.
