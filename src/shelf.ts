import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { accents, sampleGames } from "./sampleLibrary";
import { browseForPath } from "./browserLogic";
import { loadControllerSystemDetails, type NativeControllerDetails } from "./controllerDetails";
import type {
  ArtSearch,
  Game,
  GameDraft,
  ControllerScheme,
  HomeButtonStatus,
  Language,
  PlatformInfo,
  Shelf,
  ThemeName,
  UninstallOutcome,
  UninstallPlan,
  UpdateStatus,
} from "./types";

let previewGames: Game[] = sampleGames.map((game) => ({ ...game }));
let previewLastId: string | null = sampleGames[0]?.id ?? null;
let previewTheme: ThemeName = "night";
let previewHideCoverLabels = false;
let previewKeepDisplayAwake = false;
let previewAlwaysAnimate = false;
let previewPadMouse = false;
let previewControllerScheme: ControllerScheme = "playstation";
let previewLanguage: Language = "en";

function previewShelf(): Shelf {
  return {
    games: previewGames.map((game) => ({ ...game })),
    lastId: previewLastId,
    theme: previewTheme,
    hideCoverLabels: previewHideCoverLabels,
    keepDisplayAwake: previewKeepDisplayAwake,
    alwaysAnimate: previewAlwaysAnimate,
    padMouse: previewPadMouse,
    controllerScheme: previewControllerScheme,
    language: previewLanguage,
  };
}

export function asTheme(value: string | null | undefined): ThemeName {
  return value === "skeu" || value === "famicom" ? value : "night";
}

export function asLanguage(value: string | null | undefined): Language {
  return value === "vi" ? "vi" : "en";
}

export function asControllerScheme(value: string | null | undefined): ControllerScheme {
  return value === "xbox" || value === "nintendo" ? value : "playstation";
}

export function isDesktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function readControllerSystemDetails(): Promise<NativeControllerDetails[]> {
  return loadControllerSystemDetails(isDesktop(), () =>
    invoke<NativeControllerDetails[]>("controller_system_details"),
  );
}

export function titleFromPath(path: string): string {
  const base = path.split(/[/\\]/).pop() ?? "Game";
  const stem = base.replace(/\.(exe|lnk|app)$/i, "").replace(/[._]+/g, " ").trim();
  if (!stem) return "Game";
  return stem.replace(/\b[a-z]/g, (letter) => letter.toUpperCase());
}

export async function loadShelf(): Promise<Shelf> {
  if (!isDesktop()) {
    return previewShelf();
  }
  const shelf = await invoke<Shelf>("load_shelf");
  return {
    ...shelf,
    theme: asTheme(shelf.theme),
    controllerScheme: asControllerScheme(shelf.controllerScheme),
    language: asLanguage(shelf.language),
  };
}

export async function saveShelf(games: GameDraft[]): Promise<Shelf> {
  if (!isDesktop()) {
    const previous = new Map(previewGames.map((game) => [game.id, game]));
    previewGames = games.map((game) => ({
      ...game,
      source: previous.get(game.id)?.source ?? "custom",
      artworkPath: previous.get(game.id)?.artworkPath ?? null,
      artworkCredit: previous.get(game.id)?.artworkCredit ?? null,
      dlcCount: previous.get(game.id)?.dlcCount ?? 0,
      ready: game.exe.trim().length > 0,
    }));
    return {
      games: previewGames.map((game) => ({ ...game })),
      lastId: previewLastId,
      theme: previewTheme,
      hideCoverLabels: previewHideCoverLabels,
      keepDisplayAwake: previewKeepDisplayAwake,
      alwaysAnimate: previewAlwaysAnimate,
      padMouse: previewPadMouse,
      controllerScheme: previewControllerScheme,
      language: previewLanguage,
    };
  }
  const shelf = await invoke<Shelf>("save_shelf", { games });
  return {
    ...shelf,
    theme: asTheme(shelf.theme),
    controllerScheme: asControllerScheme(shelf.controllerScheme),
    language: asLanguage(shelf.language),
  };
}

export async function scanInstalledGames(): Promise<GameDraft[]> {
  if (!isDesktop()) return [];
  return invoke<GameDraft[]>("scan_installed_games");
}

export async function scanCustomGames(): Promise<GameDraft[]> {
  if (!isDesktop()) return [];
  return invoke<GameDraft[]>("scan_custom_games");
}

export type IgnoredProgram = { id: string; title: string; exe: string };

export async function ignoreCustomGames(games: GameDraft[]): Promise<void> {
  if (!isDesktop() || games.length === 0) return;
  const programs: IgnoredProgram[] = games.map(({ id, title, exe }) => ({ id, title, exe }));
  await invoke("ignore_custom_games", { programs });
}

export async function listIgnoredPrograms(): Promise<IgnoredProgram[]> {
  if (!isDesktop()) return [];
  return invoke<IgnoredProgram[]>("list_ignored_programs");
}

export async function restoreIgnoredProgram(id: string): Promise<IgnoredProgram[]> {
  if (!isDesktop()) return [];
  return invoke<IgnoredProgram[]>("restore_ignored_program", { id });
}

export async function saveTheme(theme: ThemeName): Promise<void> {
  if (!isDesktop()) {
    previewTheme = theme;
    return;
  }
  await invoke("set_theme", { theme });
}

export async function saveHideCoverLabels(hide: boolean): Promise<void> {
  if (!isDesktop()) {
    previewHideCoverLabels = hide;
    return;
  }
  await invoke("set_hide_cover_labels", { hide });
}

export async function savePadMouse(enabled: boolean): Promise<void> {
  if (!isDesktop()) {
    previewPadMouse = enabled;
    return;
  }
  await invoke("set_pad_mouse", { enabled });
}

export async function saveKeepDisplayAwake(keep: boolean): Promise<void> {
  if (!isDesktop()) {
    previewKeepDisplayAwake = keep;
    return;
  }
  await invoke("set_keep_display_awake", { keep });
}

const noHomeButton: HomeButtonStatus = {
  available: false,
  takeover: false,
  gameBarOwns: false,
  steamRunning: false,
};

export async function getHomeButtonStatus(): Promise<HomeButtonStatus> {
  if (!isDesktop()) return noHomeButton;
  return invoke<HomeButtonStatus>("home_button_status");
}

export async function setHomeTakeover(enabled: boolean): Promise<HomeButtonStatus> {
  return invoke<HomeButtonStatus>("set_home_takeover", { enabled });
}

/// Hides the window to the notification area. The window comes back from the
/// tray icon, its menu, or the controller Home button.
export async function minimizeToTray(): Promise<void> {
  await invoke("minimize_to_tray");
}

/// In-app updates. Only called from the desktop app; the Settings row is hidden in preview.
export async function getUpdateStatus(): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_status");
}

export async function checkForUpdates(): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_check");
}

/// Starts the download and install in the background. Errors are `update:*` codes.
export async function startUpdateInstall(): Promise<void> {
  await invoke("update_install");
}

export async function cancelUpdateDownload(): Promise<void> {
  await invoke("update_cancel");
}

export async function saveUpdateCheckOnLaunch(enabled: boolean): Promise<void> {
  await invoke("set_update_check_on_launch", { enabled });
}

export async function onUpdateState(handler: (status: UpdateStatus) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  return listen<UpdateStatus>("update://state", (event) => handler(event.payload));
}

export async function saveAlwaysAnimate(alwaysAnimate: boolean): Promise<void> {
  if (!isDesktop()) {
    previewAlwaysAnimate = alwaysAnimate;
    return;
  }
  await invoke("set_always_animate", { alwaysAnimate });
}

export async function saveControllerScheme(scheme: ControllerScheme): Promise<void> {
  if (!isDesktop()) {
    previewControllerScheme = scheme;
    return;
  }
  await invoke("set_controller_scheme", { scheme });
}

export async function saveLanguage(language: Language): Promise<void> {
  if (!isDesktop()) {
    previewLanguage = language;
    return;
  }
  await invoke("set_language", { language });
}

export async function rememberGame(id: string): Promise<void> {
  if (!isDesktop()) {
    previewLastId = id;
    return;
  }
  await invoke("remember_game", { id });
}

export async function launchGame(id: string): Promise<void> {
  await invoke("launch_game", { id });
}

export async function onGameLaunched(handler: (event: { tracked: boolean }) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const unlisten = await listen<{ tracked: boolean }>("game-launched", (event) => handler(event.payload));
  return unlisten;
}

export async function onGameExited(handler: () => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const unlisten = await listen("game-exited", () => handler());
  return unlisten;
}

export async function uninstallPlan(id: string): Promise<UninstallPlan> {
  if (!isDesktop()) {
    throw new Error("Uninstalling games runs in the desktop app.");
  }
  return invoke<UninstallPlan>("uninstall_plan", { gameId: id });
}

export async function uninstallGame(id: string): Promise<UninstallOutcome> {
  if (!isDesktop()) {
    throw new Error("Uninstalling games runs in the desktop app.");
  }
  const outcome = await invoke<UninstallOutcome>("uninstall_game", { gameId: id });
  return {
    ...outcome,
    shelf: { ...outcome.shelf, theme: asTheme(outcome.shelf.theme) },
  };
}

export async function removeGame(id: string): Promise<Shelf> {
  if (!isDesktop()) {
    const exists = previewGames.some((game) => game.id === id);
    if (!exists) throw new Error("That game is not on the shelf.");
    previewGames = previewGames.filter((game) => game.id !== id);
    if (previewLastId === id) previewLastId = previewGames[0]?.id ?? null;
    return previewShelf();
  }
  const shelf = await invoke<Shelf>("remove_game", { gameId: id });
  return {
    ...shelf,
    theme: asTheme(shelf.theme),
    controllerScheme: asControllerScheme(shelf.controllerScheme),
    language: asLanguage(shelf.language),
  };
}

export async function pickProgram(): Promise<string | null> {
  const platform = await getPlatformInfo();
  const filters =
    platform.os === "windows"
      ? [{ name: "Programs", extensions: ["exe", "lnk"] }]
      : platform.os === "macos"
        ? [{ name: "Applications", extensions: ["app"] }]
        : undefined;
  const title = "Pick an app or program";
  return browseForPath({
    mode: "file",
    title,
    extensions: filters?.[0].extensions ?? [],
    native: async () => {
      const selected = await open({
        title,
        multiple: false,
        ...(filters ? { filters } : {}),
      });
      return typeof selected === "string" ? selected : null;
    },
  });
}

export async function getPlatformInfo(): Promise<PlatformInfo> {
  if (!isDesktop()) {
    return { os: "windows", targetTypes: ["exe", "lnk"], keepDisplayAwake: false, padMouse: false };
  }
  return invoke<PlatformInfo>("platform_info");
}

export async function artworkImage(id: string): Promise<string | null> {
  if (!isDesktop()) return null;
  return invoke<string | null>("artwork_image", { id });
}

export async function searchArtwork(id: string): Promise<ArtSearch> {
  if (!isDesktop()) {
    return {
      candidates: [],
      steamAppId: null,
      keyConfigured: false,
      note: "Cover art search runs in the desktop app.",
    };
  }
  return invoke<ArtSearch>("search_artwork", { gameId: id });
}

export async function applyArtwork(id: string, url: string, credit: string | null): Promise<Shelf> {
  const shelf = await invoke<Shelf>("apply_artwork", { gameId: id, url, credit });
  return { ...shelf, theme: asTheme(shelf.theme) };
}

export async function autoArtwork(id: string): Promise<Shelf | null> {
  if (!isDesktop()) return null;
  const shelf = await invoke<Shelf | null>("auto_artwork", { gameId: id });
  return shelf ? { ...shelf, theme: asTheme(shelf.theme) } : null;
}

export async function clearArtwork(id: string): Promise<Shelf> {
  const shelf = await invoke<Shelf>("clear_artwork", { gameId: id });
  return { ...shelf, theme: asTheme(shelf.theme) };
}

export async function steamGridDbStatus(): Promise<boolean> {
  if (!isDesktop()) return false;
  return invoke<boolean>("steamgriddb_status");
}

export async function saveSteamGridDbKey(key: string | null): Promise<boolean> {
  if (!isDesktop()) return false;
  return invoke<boolean>("set_steamgriddb_key", { key });
}

export function draftFromPath(path: string, count: number): GameDraft {
  return {
    id: crypto.randomUUID(),
    title: titleFromPath(path),
    developer: "",
    blurb: "",
    exe: path,
    accent: accents[count % accents.length] ?? "#E25B45",
  };
}

export function toDraft(game: Game): GameDraft {
  return {
    id: game.id,
    title: game.title,
    developer: game.developer,
    blurb: game.blurb,
    exe: game.exe,
    accent: game.accent,
  };
}
