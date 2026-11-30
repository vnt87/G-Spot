/** What last drove the UI by hands: a controller or the keyboard. */
export type HandsOffSource = "pad" | "keys";

/** How far a stick must move from centre before moving it counts as pad input. */
const PAD_AXIS_THRESHOLD = 0.5;

/** True when a connected pad has a pressed button or a moved stick. */
export function padInputActive(pads: readonly (Gamepad | null)[]): boolean {
  return pads.some((pad) => {
    if (!pad?.connected) return false;
    return (
      pad.buttons.some((button) => button.pressed) ||
      pad.axes.some((axis) => Math.abs(axis) >= PAD_AXIS_THRESHOLD)
    );
  });
}

/** Hides the pointer, remembering whether a pad or the keyboard asked for it. */
export function markHandsOff(source: HandsOffSource): void {
  const root = document.documentElement;
  if (root.dataset.input !== source) root.dataset.input = source;
}

/** Shows the pointer again for pointer input. */
export function clearHandsOff(): void {
  const root = document.documentElement;
  if (root.dataset.input) delete root.dataset.input;
}
