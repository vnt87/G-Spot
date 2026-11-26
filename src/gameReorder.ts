export type ReorderState = {
  gameId: string;
  originalIndex: number;
  dropSlot: number;
};

export type ReorderPreviewItem<T> = { kind: "game"; game: T } | { kind: "gap" };

export function beginReorder<T extends { id: string }>(
  games: readonly T[],
  selectedIndex: number,
): ReorderState | null {
  if (games.length < 2 || selectedIndex < 0 || selectedIndex >= games.length) return null;
  return {
    gameId: games[selectedIndex].id,
    originalIndex: selectedIndex,
    dropSlot: selectedIndex,
  };
}

export function moveDropSlot(
  state: ReorderState,
  delta: -1 | 1,
  slotCount: number,
): ReorderState {
  if (slotCount <= 0) return state;
  return {
    ...state,
    dropSlot: (state.dropSlot + delta + slotCount) % slotCount,
  };
}

export function buildReorderItems<T extends { id: string }>(
  games: readonly T[],
  state: ReorderState,
): ReorderPreviewItem<T>[] {
  const remaining = games.filter((game) => game.id !== state.gameId);
  const dropSlot = Math.max(0, Math.min(state.dropSlot, remaining.length));
  const items: ReorderPreviewItem<T>[] = [];
  for (let position = 0; position <= remaining.length; position += 1) {
    if (position === dropSlot) items.push({ kind: "gap" });
    if (position < remaining.length) items.push({ kind: "game", game: remaining[position] });
  }
  return items;
}

export function insertGameAt<T>(
  games: readonly T[],
  fromIndex: number,
  dropSlot: number,
): T[] {
  if (
    fromIndex < 0 ||
    fromIndex >= games.length ||
    !Number.isInteger(fromIndex) ||
    !Number.isInteger(dropSlot)
  ) {
    return [...games];
  }
  const result = [...games];
  const [game] = result.splice(fromIndex, 1);
  result.splice(Math.max(0, Math.min(dropSlot, result.length)), 0, game);
  return result;
}
