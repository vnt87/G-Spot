import type { AppMode, DiscoveryCheck } from "./types";

/// Wraps a carousel index by `delta` over `count` items. Empty shelves stay at 0.
export function wrapIndex(index: number, delta: number, count: number): number {
  if (count <= 0) return 0;
  return (((index + delta) % count) + count) % count;
}

/// Ctrl+Shift+D switches between Local and Discovery.
export function isModeShortcut(event: { key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }): boolean {
  return event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey && event.key.toLowerCase() === "d";
}

export function otherMode(mode: AppMode): AppMode {
  return mode === "local" ? "discovery" : "local";
}

/// What blocks a mode switch. Anything but the plain shelf blocks it.
export type ModeSwitchBlockers = {
  supported: boolean;
  screen: "shelf" | "settings" | "downloads";
  dialogOpen: boolean;
  reordering: boolean;
};

export function canSwitchMode(blockers: ModeSwitchBlockers): boolean {
  return blockers.supported && blockers.screen === "shelf" && !blockers.dialogOpen && !blockers.reordering;
}

/// Index of the next game that still needs a cover, nearest to the focus first.
export function nextCoverIndex(ids: readonly string[], focus: number, has: (id: string) => boolean): number | null {
  let best: number | null = null;
  let bestDistance = Infinity;
  for (let i = 0; i < ids.length; i += 1) {
    if (has(ids[i])) continue;
    const direct = Math.abs(i - focus);
    const distance = Math.min(direct, ids.length - direct);
    if (distance < bestDistance) {
      best = i;
      bestDistance = distance;
    }
  }
  return best;
}

/// Whether a checklist row meets the recommended figure (true when none is listed).
export function rowMeetsRecommended(check: DiscoveryCheck): boolean {
  return check.recommended === null || check.recommendedMet;
}

/// Keeps games with at least one of `selected` genres (case-insensitive).
/// An empty selection keeps everything.
export function filterByGenres<T extends { genres: readonly string[] }>(games: readonly T[], selected: readonly string[]): T[] {
  if (selected.length === 0) return [...games];
  const wanted = new Set(selected.map((genre) => genre.toLowerCase()));
  return games.filter((game) => game.genres.some((genre) => wanted.has(genre.toLowerCase())));
}

/// Adds `genre` to the selection, or removes it when already selected.
export function toggleGenre(selected: readonly string[], genre: string): string[] {
  return selected.includes(genre) ? selected.filter((item) => item !== genre) : [...selected, genre];
}

export type Rect = { left: number; top: number; width: number; height: number };
export type Direction = "left" | "right" | "up" | "down";

/// Which element to focus next when moving `direction` from `current`: the
/// nearest one that lies in that direction. Rows are compared by centre, so
/// wrapped chip rows and a full-width button below them all work. Returns
/// null when nothing lies that way.
export function nextByRect(rects: readonly Rect[], current: number, direction: Direction): number | null {
  const from = rects[current];
  if (!from) return null;
  const centre = (rect: Rect) => ({ x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 });
  const origin = centre(from);
  let best: number | null = null;
  let bestScore = Infinity;
  rects.forEach((rect, index) => {
    if (index === current) return;
    const point = centre(rect);
    const dx = point.x - origin.x;
    const dy = point.y - origin.y;
    const sameRow = Math.abs(dy) < Math.min(rect.height, from.height) / 2;
    const ahead =
      direction === "left" ? sameRow && dx < 0
      : direction === "right" ? sameRow && dx > 0
      : direction === "up" ? !sameRow && dy < 0
      : !sameRow && dy > 0;
    if (!ahead) return;
    // Prefer the closest row, then the closest column.
    const score = direction === "left" || direction === "right"
      ? Math.abs(dx)
      : Math.abs(dy) * 1000 + Math.abs(dx);
    if (score < bestScore) {
      best = index;
      bestScore = score;
    }
  });
  return best;
}

/// What the shelf shows: games with one of the chosen genres (any, when none are
/// chosen), and, when `controllerOnly`, only those the store lists with controller support.
export function filterDiscoveryGames<T extends { genres: readonly string[]; controller: boolean }>(
  games: readonly T[],
  selectedGenres: readonly string[],
  controllerOnly: boolean,
): T[] {
  const byGenre = filterByGenres(games, selectedGenres);
  return controllerOnly ? byGenre.filter((game) => game.controller) : byGenre;
}
