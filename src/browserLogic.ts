import { invoke } from "@tauri-apps/api/core";

/** One starting point: a drive, a mounted volume, or a known folder. */
export type Place = { name: string; path: string; kind: string };
export type BrowseEntry = { name: string; path: string; isDir: boolean };
export type Listing = {
  path: string;
  parent: string | null;
  entries: BrowseEntry[];
  truncated: boolean;
};

export type FileBrowserMode = "folder" | "file";

export type FileBrowserRequest = {
  mode: FileBrowserMode;
  title: string;
  /** File mode only: extensions to show (without dots). Empty shows every file. */
  extensions?: string[];
  /** The system dialog to fall back to, offered as a button in the browser. */
  native?: () => Promise<string | null>;
};

/** What the keyboard and the gamepad both turn into. */
export type FileBrowserInput =
  | "up"
  | "down"
  | "pageUp"
  | "pageDown"
  | "open"
  | "parent"
  | "choose"
  | "places"
  | "cancel"
  | "system";

export type BrowserView =
  | { kind: "places"; places: Place[] }
  | { kind: "folder"; listing: Listing };

export type BrowserRow = {
  key: string;
  label: string;
  kind: "place" | "up" | "dir" | "file";
  /** Where Enter goes. `null` on the up row means the places list. */
  path: string | null;
};

export type RowAction =
  | { type: "load"; path: string }
  | { type: "places" }
  | { type: "pick"; path: string };

const PAGE = 8;

export function buildRows(view: BrowserView, upLabel: string): BrowserRow[] {
  if (view.kind === "places") {
    return view.places.map((place) => ({
      key: `place:${place.path}`,
      label: place.name,
      kind: "place" as const,
      path: place.path,
    }));
  }
  return [
    { key: "up", label: upLabel, kind: "up" as const, path: view.listing.parent },
    ...view.listing.entries.map((entry) => ({
      key: `entry:${entry.path}`,
      label: entry.name,
      kind: entry.isDir ? ("dir" as const) : ("file" as const),
      path: entry.path,
    })),
  ];
}

/** Moves the highlight, stopping at the ends so a held direction doesn't loop. */
export function moveRow(index: number, delta: number, length: number): number {
  if (length <= 0) return 0;
  return Math.max(0, Math.min(length - 1, index + delta));
}

export function pageDelta(direction: -1 | 1): number {
  return direction * PAGE;
}

/** What opening a row does. Files can only be picked in file mode. */
export function actionForRow(row: BrowserRow | undefined, mode: FileBrowserMode): RowAction | null {
  if (!row) return null;
  if (row.kind === "up") return row.path ? { type: "load", path: row.path } : { type: "places" };
  if (row.kind === "place" || row.kind === "dir") return row.path ? { type: "load", path: row.path } : null;
  return mode === "file" && row.path ? { type: "pick", path: row.path } : null;
}

export function inputForKey(key: string): FileBrowserInput | null {
  switch (key) {
    case "ArrowUp":
      return "up";
    case "ArrowDown":
      return "down";
    case "PageUp":
      return "pageUp";
    case "PageDown":
      return "pageDown";
    case "Enter":
    case "ArrowRight":
      return "open";
    case "ArrowLeft":
    case "Backspace":
      return "parent";
    case " ":
      return "choose";
    case "p":
    case "P":
      return "places";
    case "Escape":
      return "cancel";
    default:
      return null;
  }
}

// ---- host registry: lets any call site ask for a path without prop plumbing ----

type Opener = (request: FileBrowserRequest) => Promise<string | null>;

let opener: Opener | null = null;
let openCount = 0;

export function registerFileBrowser(next: Opener | null): void {
  opener = next;
}

/** The browser reports itself so other dialogs can leave the keyboard alone. */
export function setFileBrowserOpen(open: boolean): void {
  openCount = Math.max(0, openCount + (open ? 1 : -1));
}

export function isFileBrowserOpen(): boolean {
  return openCount > 0;
}

/** Opens the in-app browser, or the system dialog where it isn't available. */
export async function browseForPath(request: FileBrowserRequest): Promise<string | null> {
  if (opener) return opener(request);
  return request.native ? request.native() : null;
}

// ---- backend ----

export async function browsePlaces(): Promise<Place[]> {
  return invoke<Place[]>("browse_places");
}

export async function browseDirectory(
  path: string,
  mode: FileBrowserMode,
  extensions: string[],
): Promise<Listing> {
  return invoke<Listing>("browse_directory", { path, files: mode === "file", extensions });
}

const LAST_DIR_KEY = "gspot.fileBrowser.lastDir.";

export function rememberDirectory(mode: FileBrowserMode, path: string): void {
  try {
    window.localStorage.setItem(LAST_DIR_KEY + mode, path);
  } catch {
    // Storage can be unavailable; the browser just starts at the places list.
  }
}

export function lastDirectory(mode: FileBrowserMode): string | null {
  try {
    return window.localStorage.getItem(LAST_DIR_KEY + mode);
  } catch {
    return null;
  }
}
