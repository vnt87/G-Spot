# Always animate override — design

## Intent

Let people see G-Spot's carousel and rearrangement motion even when the operating system requests reduced motion, without overriding that preference by default.

## Goals

- Add an accessible, keyboard/gamepad-operable **Always animate** switch in Settings.
- When on, force the carousel card transitions and rearrangement lift/drop animations despite `prefers-reduced-motion: reduce`.
- When off, preserve the current system-preference behavior.
- Persist the preference across launches and localize its label/description in English and Vietnamese.

## Approaches

- **Focused card-motion override (chosen):** a persisted boolean switch applies only to carousel card transitions and rearrangement motion. Off (default) follows the OS; on overrides it for those specific interactions. This directly addresses the invisible transitions while retaining reduced motion for unrelated UI.
- **Global motion override:** force every G-Spot animation when enabled. This is broader than requested and would override the OS preference for unrelated effects.

## Design

Add `alwaysAnimate: boolean` to the existing shelf/state preference flow. Rust defaults it to `false`, reads and writes it with the other local settings, and exposes a Tauri setter. Browser preview keeps the same setting in memory. The UI updates a `data-motion="always"` attribute on the document root immediately; CSS uses it only inside the reduced-motion media query to restore the regular card transitions, shuffle animations, and reorder lift/drop motion. Turning the switch off removes the attribute and returns to system behavior.

Add the switch as a Settings row before **Keep display awake**, shift that row and **Done** down one position, and update counts, directional focus/activation, accessible descriptions, and both translations. Do not alter motion elsewhere or change the operating system's setting.
