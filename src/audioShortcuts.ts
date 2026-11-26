export type LongPressState = {
  startedAt: number;
  activated: boolean;
};

export type GamepadHoldInput = {
  index: number;
  leftBumper: boolean;
};

export function shouldToggleBgm(event: {
  key: string;
  repeat: boolean;
  target: { tagName?: string; isContentEditable?: boolean } | null;
}): boolean {
  if (event.key.toLowerCase() !== "m" || event.repeat) return false;
  if (event.target?.isContentEditable) return false;
  const tagName = event.target?.tagName?.toUpperCase();
  return tagName !== "INPUT" && tagName !== "TEXTAREA" && tagName !== "SELECT";
}

export function updateLongPress(
  state: LongPressState | null,
  pressed: boolean,
  now: number,
  duration = 1000,
): { state: LongPressState | null; activate: boolean } {
  if (!pressed) return { state: null, activate: false };

  const current = state ?? { startedAt: now, activated: false };
  if (!current.activated && now - current.startedAt >= duration) {
    return { state: { ...current, activated: true }, activate: true };
  }
  return { state: current, activate: false };
}

export function updateGamepadHolds(
  holds: Map<number, LongPressState>,
  gamepads: readonly GamepadHoldInput[],
  now: number,
  duration = 1000,
): boolean {
  const connected = new Set<number>();
  let activated = false;

  for (const gamepad of gamepads) {
    connected.add(gamepad.index);
    const update = updateLongPress(holds.get(gamepad.index) ?? null, gamepad.leftBumper, now, duration);
    if (update.state) holds.set(gamepad.index, update.state);
    else holds.delete(gamepad.index);
    activated ||= update.activate;
  }

  for (const index of holds.keys()) {
    if (!connected.has(index)) holds.delete(index);
  }

  return activated;
}

export function resetGamepadHolds(holds: Map<number, LongPressState>): void {
  holds.clear();
}
