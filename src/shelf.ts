import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { accents, sampleGames } from "./sampleLibrary";
import type { Game, GameDraft, Shelf } from "./types";

let previewGames: Game[] = sampleGames.map((game) => ({ ...game }));
let previewLastId: string | null = sampleGames[0]?.id ?? null;

export function isDesktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function titleFromPath(path: string): string {
  const base = path.split(/[/\\]/).pop() ?? "Game";
  const stem = base.replace(/\.(exe|lnk)$/i, "").replace(/[._]+/g, " ").trim();
  if (!stem) return "Game";
  return stem.replace(/\b[a-z]/g, (letter) => letter.toUpperCase());
}

export async function loadShelf(): Promise<Shelf> {
  if (!isDesktop()) {
    return { games: previewGames.map((game) => ({ ...game })), lastId: previewLastId };
  }
  return invoke<Shelf>("load_shelf");
}

export async function saveShelf(games: GameDraft[]): Promise<Shelf> {
  if (!isDesktop()) {
    previewGames = games.map((game) => ({
      ...game,
      ready: game.exe.trim().length > 0,
    }));
    return { games: previewGames.map((game) => ({ ...game })), lastId: previewLastId };
  }
  return invoke<Shelf>("save_shelf", { games });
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

export async function pickProgram(): Promise<string | null> {
  const selected = await open({
    title: "Link a program",
    multiple: false,
    filters: [{ name: "Programs", extensions: ["exe", "lnk"] }],
  });
  return typeof selected === "string" ? selected : null;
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
