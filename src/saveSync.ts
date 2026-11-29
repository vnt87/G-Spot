import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { browseForPath } from "./browserLogic";
import { isDesktop } from "./shelf";

export type SaveSyncGame = {
  id: string;
  eligible: boolean;
  enabled: boolean;
  key: string | null;
  suggestedKey: string;
  manualDir: string | null;
  matched: boolean;
  lastStatus: string | null;
  lastSyncedUtc: number | null;
};

export type SaveSyncStatus = {
  supported: boolean;
  enabled: boolean;
  folder: string | null;
  deviceName: string;
  sizeCapMb: number;
  manifestGames: number;
  manifestFetchedUtc: number | null;
  games: SaveSyncGame[];
};

export type SaveSyncSettings = {
  enabled: boolean;
  folder: string | null;
  deviceName: string;
  sizeCapMb: number;
};

export type LocalSummary = { size: number; files: number; newestUtc: number | null };
export type RemoteSummary = { deviceName: string; createdUtc: number; size: number; files: number };

export type SyncOutcome =
  | { kind: "upToDate" }
  | { kind: "pushed"; conflict: boolean }
  | { kind: "pulled"; conflict: boolean; backup: string | null }
  | { kind: "restored"; backup: string | null }
  | { kind: "needsChoice"; reason: "firstSync" | "conflict"; local: LocalSummary; remote: RemoteSummary }
  | { kind: "skipped"; reason: string }
  | { kind: "tooLarge"; size: number; cap: number }
  | { kind: "needsLocation" }
  | { kind: "unsupported" }
  | { kind: "unreachable"; message: string };

export type SaveSyncResult = { status: SaveSyncStatus; outcome: SyncOutcome };
export type RemoteGame = { key: string; snapshots: number; newestUtc: number; deviceName: string };
export type BackupInfo = { id: string; createdUtc: number; size: number };
export type SaveSyncEvent = { gameId: string; title: string; phase: "before" | "after" | "retry"; outcome: SyncOutcome };
export type SyncAction = "sync" | "push" | "pull";
export type SyncChoice = "keepLocal" | "useRemote";

/** Size limits the settings row cycles through, in megabytes. */
export const SIZE_CAPS_MB = [50, 100, 200, 500, 1000, 2048] as const;

export function nextSizeCap(current: number): number {
  const next = SIZE_CAPS_MB.find((cap) => cap > current);
  return next ?? SIZE_CAPS_MB[0];
}

export async function saveSyncStatus(): Promise<SaveSyncStatus | null> {
  if (!isDesktop()) return null;
  return invoke<SaveSyncStatus>("savesync_status");
}

export async function configureSaveSync(settings: SaveSyncSettings): Promise<SaveSyncStatus> {
  return invoke<SaveSyncStatus>("savesync_configure", { settings });
}

export async function refreshSaveSyncManifest(force: boolean): Promise<SaveSyncStatus> {
  return invoke<SaveSyncStatus>("savesync_refresh_manifest", { force });
}

export async function enableSaveSyncGame(request: {
  gameId: string;
  enabled: boolean;
  key?: string | null;
  manualDir?: string | null;
}): Promise<SaveSyncStatus> {
  return invoke<SaveSyncStatus>("savesync_enable_game", {
    request: { key: null, manualDir: null, ...request },
  });
}

export async function enableAllSaveSyncGames(): Promise<SaveSyncStatus> {
  return invoke<SaveSyncStatus>("savesync_enable_all");
}

export async function listRemoteSaveSyncGames(): Promise<RemoteGame[]> {
  return invoke<RemoteGame[]>("savesync_remote_games");
}

export async function runSaveSync(gameId: string, action: SyncAction): Promise<SaveSyncResult> {
  return invoke<SaveSyncResult>("savesync_run", { gameId, action });
}

export async function resolveSaveSync(gameId: string, choice: SyncChoice): Promise<SaveSyncResult> {
  return invoke<SaveSyncResult>("savesync_resolve", { gameId, choice });
}

export async function listSaveSyncBackups(gameId: string): Promise<BackupInfo[]> {
  return invoke<BackupInfo[]>("savesync_backups", { gameId });
}

export async function restoreSaveSyncBackup(gameId: string, backupId: string): Promise<SaveSyncResult> {
  return invoke<SaveSyncResult>("savesync_restore", { gameId, backupId });
}

export async function retryPendingSaveSync(): Promise<void> {
  if (!isDesktop()) return;
  await invoke("savesync_retry_pending");
}

/** Asks for a folder with the in-app browser (gamepad friendly), or the system dialog as a fallback. */
export async function pickSaveSyncFolder(title: string): Promise<string | null> {
  return browseForPath({
    mode: "folder",
    title,
    native: async () => {
      const selected = await open({ title, directory: true, multiple: false });
      return typeof selected === "string" ? selected : null;
    },
  });
}

export async function onSaveSyncResult(handler: (event: SaveSyncEvent) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  return listen<SaveSyncEvent>("save-sync-result", (event) => handler(event.payload));
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(bytes < 10 * 1024 * 1024 ? 1 : 0)} MB`;
}

export function formatTime(utcSeconds: number | null | undefined, language: string): string {
  if (!utcSeconds) return "—";
  return new Date(utcSeconds * 1000).toLocaleString(language === "vi" ? "vi-VN" : undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export type GitStatus = {
  available: boolean;
  isRepo: boolean;
  hasOrigin: boolean;
  branch: string | null;
  dirty: boolean;
  ahead: number;
  behind: number;
  rebasing: boolean;
  reason: string | null;
};
export type GitStep = { command: string; ok: boolean; output: string };
export type GitOutcome = { ok: boolean; summary: string; steps: GitStep[] };

export async function gitStatus(): Promise<GitStatus | null> {
  if (!isDesktop()) return null;
  return invoke<GitStatus>("savesync_git_status");
}

export async function gitPull(): Promise<GitOutcome> {
  return invoke<GitOutcome>("savesync_git_pull");
}

export async function gitPush(): Promise<GitOutcome> {
  return invoke<GitOutcome>("savesync_git_push");
}

export async function gitAbortRebase(): Promise<GitOutcome> {
  return invoke<GitOutcome>("savesync_git_abort_rebase");
}

/** Element each Save sync settings row focuses and activates. */
export const SAVE_SYNC_ROW_IDS: Record<number, string> = {
  13: "savesync-enabled",
  14: "savesync-folder",
  15: "savesync-device",
  16: "savesync-cap",
  17: "savesync-manifest",
  18: "savesync-enable-all",
  19: "savesync-git-pull",
};

/** Activates a Save sync settings row from the keyboard or a gamepad. */
export function activateSaveSyncRow(row: number): boolean {
  const id = SAVE_SYNC_ROW_IDS[row];
  if (!id) return false;
  const active = document.activeElement;
  if (row === 19 && active instanceof HTMLButtonElement && active.classList.contains("git-action")) {
    active.click();
    return true;
  }
  const element = document.getElementById(id);
  if (!element) return true;
  if (element instanceof HTMLInputElement) element.focus();
  else element.click();
  return true;
}
