# Controller details and battery status design

## Intent

Make the controller-details panel useful at a glance by showing the Windows-provided device name and battery level when the controller exposes them. Battery status is the priority; unavailable data must be reported honestly rather than shown as zero or guessed.

## Goals

- Keep the existing controller-details entry point and keyboard/gamepad behavior.
- Use Windows-native controller metadata for a richer name and battery report, while keeping the browser Gamepad API for live input and mapping.
- Redesign the panel using the selected Option 1 composition: device identity first, a prominent battery section, then compact connection and input details.
- Show an actual reported percentage as a segmented horizontal meter with the number aligned to the right. Use red for low (≤20%), yellow for medium (21–49%), and green for good (≥50%).
- Animate the meter when a value first appears or changes; respect reduced motion and avoid decorative looping.
- If Windows does not report battery data, show a clear unavailable state without a misleading empty/0% meter.
- Preserve English/Vietnamese localization, accessibility semantics, and the Night, Physical, and Famicom themes.

## Non-goals

- Replacing or changing controller button mapping and gamepad navigation.
- Adding vendor-specific HID protocol support or inventing battery readings.
- Extending controller discovery beyond Windows.

## Constraints

- G-Spot is a Windows-only Tauri app. Native enumeration belongs in Rust; the frontend should receive a small serialized details structure.
- Windows `RawGameController` can expose a hardware-provided display name, IDs, and a battery report, but support varies by controller/receiver. The actual 8BitDo receiver must be tested.
- Native metadata must not be attached to the wrong browser gamepad when multiple controllers are connected. If a reliable association is unavailable, retain the browser-reported name and show native details only when safely associated.
- Browser preview has no native device access and must retain its existing graceful fallback.

## Approaches considered

1. **Browser Gamepad API only** — simplest and already implemented, but provides the generic XInput name and no standard battery percentage. Not sufficient.
2. **XInput battery query** — straightforward for XInput slots, but battery levels are coarse categories rather than a dependable percentage, and slot association can be ambiguous. Not suitable for the requested meter.
3. **Windows Gaming Input / RawGameController (recommended)** — use the native display name and battery report where available; keep browser data for input behavior and fall back safely when the system has no report. This best matches the requested name and battery detail without vendor-specific protocols.

## Proposed visual and behavior

Use the revised Option 1 mockup in `design-mockups/controller-panel/selected-option-1.png` as the visual reference. On open, transition the meter to the current reported level; on subsequent updates, animate only the changed fill. Reduced-motion users get an immediate update. The example 78% value and device/network details in the mockup are illustrative, not detected readings.

## Verification

- `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml`.
- Manually verify the reported name and battery on Windows with the 8BitDo controller, including the no-battery-report state.
- Verify multiple connected controllers are not cross-associated, and test keyboard/gamepad focus, reduced motion, localization, and all three themes.
