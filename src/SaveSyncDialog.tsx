import { useCallback, useEffect, useRef, useState, type MutableRefObject } from "react";
import { translate, localizedError } from "./i18n";
import { isFileBrowserOpen } from "./browserLogic";
import {
  enableSaveSyncGame,
  formatBytes,
  formatTime,
  listRemoteSaveSyncGames,
  listSaveSyncBackups,
  pickSaveSyncFolder,
  resolveSaveSync,
  restoreSaveSyncBackup,
  runSaveSync,
  type BackupInfo,
  type RemoteGame,
  type SaveSyncResult,
  type SaveSyncStatus,
  type SyncAction,
  type SyncOutcome,
} from "./saveSync";
import type { Game, Language } from "./types";

export type SaveSyncInput = "prev" | "next" | "confirm" | "back";

type ChoiceOutcome = Extract<SyncOutcome, { kind: "needsChoice" }>;
type View = "menu" | "choice" | "backups" | "link";

type SaveSyncDialogProps = {
  language: Language;
  game: Game;
  status: SaveSyncStatus | null;
  initialOutcome: SyncOutcome | null;
  /** The shelf's gamepad loop forwards controller input here. */
  inputRef: MutableRefObject<((input: SaveSyncInput) => void) | null>;
  onClose: () => void;
  onStatus: (status: SaveSyncStatus) => void;
};

export function describeOutcome(
  language: Language,
  outcome: SyncOutcome,
  capMb?: number,
): string {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate(language, key, values);
  switch (outcome.kind) {
    case "upToDate":
      return t("saveSyncUpToDate");
    case "pushed":
      return t(outcome.conflict ? "saveSyncPushedConflict" : "saveSyncPushed");
    case "pulled":
      return t(outcome.conflict ? "saveSyncPulledConflict" : "saveSyncPulled");
    case "restored":
      return t("saveSyncRestored");
    case "needsChoice":
      return t(outcome.reason === "conflict" ? "saveSyncChoiceConflictTitle" : "saveSyncChoiceFirstTitle");
    case "skipped":
      return outcome.reason === "manual-only"
        ? t("saveSyncManualOnly")
        : t("saveSyncSkipped", { reason: localizedError(language, outcome.reason) });
    case "tooLarge":
      return t("saveSyncTooLarge", {
        size: formatBytes(outcome.size),
        cap: formatBytes(outcome.cap || (capMb ?? 0) * 1024 * 1024),
      });
    case "needsLocation":
      return t("saveSyncNeedsLocation");
    case "unsupported":
      return t("saveSyncUnsupported");
    case "unreachable":
      return t("saveSyncUnreachable", { message: localizedError(language, outcome.message) });
  }
}

export default function SaveSyncDialog({
  language,
  game,
  status,
  initialOutcome,
  inputRef,
  onClose,
  onStatus,
}: SaveSyncDialogProps) {
  const t = useCallback(
    (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
      translate(language, key, values),
    [language],
  );
  const panelRef = useRef<HTMLDivElement>(null);
  const previousFocus = useRef<HTMLElement | null>(null);
  const [view, setView] = useState<View>(initialOutcome?.kind === "needsChoice" ? "choice" : "menu");
  const [choice, setChoice] = useState<ChoiceOutcome | null>(
    initialOutcome?.kind === "needsChoice" ? initialOutcome : null,
  );
  const [message, setMessage] = useState<string | null>(
    initialOutcome && initialOutcome.kind !== "needsChoice"
      ? describeOutcome(language, initialOutcome, status?.sizeCapMb)
      : null,
  );
  const [busy, setBusy] = useState(false);
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [remote, setRemote] = useState<RemoteGame[]>([]);

  const entry = status?.games.find((candidate) => candidate.id === game.id) ?? null;
  const ready = Boolean(status?.enabled && status.folder);

  const fail = useCallback(
    (error: unknown) => {
      const text = error instanceof Error ? error.message : String(error);
      setMessage(localizedError(language, text));
    },
    [language],
  );

  const apply = useCallback(
    (result: SaveSyncResult) => {
      onStatus(result.status);
      if (result.outcome.kind === "needsChoice") {
        setChoice(result.outcome);
        setView("choice");
        setMessage(null);
      } else {
        setChoice(null);
        setView("menu");
        setMessage(describeOutcome(language, result.outcome, result.status.sizeCapMb));
      }
    },
    [language, onStatus],
  );

  const work = useCallback(
    async (job: () => Promise<void>) => {
      if (busy) return;
      setBusy(true);
      try {
        await job();
      } catch (error: unknown) {
        fail(error);
      } finally {
        setBusy(false);
      }
    },
    [busy, fail],
  );

  const run = (action: SyncAction) => void work(async () => apply(await runSaveSync(game.id, action)));

  const turnOn = () =>
    void work(async () => {
      let manualDir: string | null = null;
      if (!entry?.matched && !entry?.manualDir) {
        manualDir = await pickSaveSyncFolder(t("saveSyncPickSaveFolder", { title: game.title }));
        if (!manualDir) return;
      }
      onStatus(await enableSaveSyncGame({ gameId: game.id, enabled: true, key: entry?.suggestedKey, manualDir }));
      setMessage(null);
    });

  const turnOff = () =>
    void work(async () => {
      onStatus(await enableSaveSyncGame({ gameId: game.id, enabled: false }));
      setMessage(null);
    });

  const locate = () =>
    void work(async () => {
      const dir = await pickSaveSyncFolder(t("saveSyncPickSaveFolder", { title: game.title }));
      if (!dir) return;
      onStatus(await enableSaveSyncGame({ gameId: game.id, enabled: true, manualDir: dir }));
      setMessage(null);
    });

  const openBackups = () =>
    void work(async () => {
      setBackups(await listSaveSyncBackups(game.id));
      setView("backups");
    });

  const openLink = () =>
    void work(async () => {
      setRemote(await listRemoteSaveSyncGames());
      setView("link");
    });

  const restore = (id: string) =>
    void work(async () => apply(await restoreSaveSyncBackup(game.id, id)));

  const link = (key: string) =>
    void work(async () => {
      onStatus(await enableSaveSyncGame({ gameId: game.id, enabled: true, key }));
      setView("menu");
      setMessage(null);
    });

  const answer = (answerKind: "keepLocal" | "useRemote") =>
    void work(async () => apply(await resolveSaveSync(game.id, answerKind)));

  const goBack = useCallback(() => {
    if (busy) return;
    if (view !== "menu") {
      setView("menu");
      setChoice(null);
    } else {
      onClose();
    }
  }, [busy, onClose, view]);

  const focusables = () =>
    Array.from(panelRef.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? []);

  const step = useCallback((direction: -1 | 1) => {
    const buttons = focusables();
    if (buttons.length === 0) return;
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    buttons[(at + direction + buttons.length) % buttons.length]?.focus();
  }, []);

  const handleInput = useCallback(
    (input: SaveSyncInput) => {
      if (input === "back") goBack();
      else if (input === "prev") step(-1);
      else if (input === "next") step(1);
      else {
        const active = document.activeElement;
        if (active instanceof HTMLButtonElement && panelRef.current?.contains(active)) active.click();
      }
    },
    [goBack, step],
  );

  useEffect(() => {
    inputRef.current = handleInput;
    return () => {
      inputRef.current = null;
    };
  }, [handleInput, inputRef]);

  useEffect(() => {
    // Own the keyboard while the dialog is open so the shelf stays still.
    const onKey = (event: KeyboardEvent) => {
      // The in-app file browser opens over this dialog and owns the keys while it is up.
      if (isFileBrowserOpen()) return;
      const input: SaveSyncInput | null =
        event.key === "Escape" || event.key === "Backspace"
          ? "back"
          : event.key === "ArrowUp" || event.key === "ArrowLeft"
            ? "prev"
            : event.key === "ArrowDown" || event.key === "ArrowRight" || event.key === "Tab"
              ? event.shiftKey && event.key === "Tab"
                ? "prev"
                : "next"
              : event.key === "Enter" || event.key === " "
                ? "confirm"
                : null;
      event.stopPropagation();
      if (input === null) return;
      event.preventDefault();
      handleInput(input);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [handleInput]);

  useEffect(() => {
    previousFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => previousFocus.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => focusables()[0]?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [view, entry?.enabled, ready, busy === false]);

  const title =
    view === "choice" && choice
      ? t(choice.reason === "conflict" ? "saveSyncChoiceConflictTitle" : "saveSyncChoiceFirstTitle")
      : view === "backups"
        ? t("saveSyncBackupHeading")
        : view === "link"
          ? t("saveSyncLinkHeading")
          : game.title;

  const intro = (() => {
    if (view === "choice" && choice) {
      return t("saveSyncChoiceBody", {
        localFiles: choice.local.files,
        localSize: formatBytes(choice.local.size),
        localTime: formatTime(choice.local.newestUtc, language),
        device: choice.remote.deviceName,
        remoteFiles: choice.remote.files,
        remoteSize: formatBytes(choice.remote.size),
        remoteTime: formatTime(choice.remote.createdUtc, language),
      });
    }
    if (view === "backups") return backups.length === 0 ? t("saveSyncNoBackups") : "";
    if (view === "link") return remote.length === 0 ? t("saveSyncLinkNone") : "";
    if (entry && !entry.eligible) return t("saveSyncNotEligible", { title: game.title });
    if (!ready) return t("saveSyncNeedsSetup");
    if (!entry?.enabled) return t("saveSyncGameOff");
    return t("saveSyncKeyLabel", { key: entry.key ?? entry.suggestedKey });
  })();

  const button = (label: string, onClick: () => void, key?: string) => (
    <button key={key ?? label} type="button" className="art-button" disabled={busy} onClick={onClick}>
      {label}
    </button>
  );

  return (
    <div className="art-picker exit-overlay">
      <div
        ref={panelRef}
        className="exit-panel savesync-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="savesync-dialog-title"
        aria-describedby="savesync-dialog-description"
        aria-busy={busy}
      >
        <p className="eyebrow">{t("saveSyncDialogTitle")}</p>
        <h2 id="savesync-dialog-title">{title}</h2>
        <p id="savesync-dialog-description">{busy ? t("saveSyncBusy") : intro}</p>
        {message && view === "menu" && (
          <p className="savesync-message" role="status" aria-live="polite">
            {message}
          </p>
        )}
        <div className="exit-actions savesync-actions">
          {view === "choice" && choice && (
            <>
              {button(t("saveSyncCancel"), goBack)}
              {button(t("saveSyncKeepLocal"), () => answer("keepLocal"))}
              {button(t("saveSyncUseRemote", { device: choice.remote.deviceName }), () => answer("useRemote"))}
            </>
          )}
          {view === "backups" && (
            <>
              {backups.map((backup) =>
                button(
                  `${formatTime(backup.createdUtc, language)} · ${formatBytes(backup.size)}`,
                  () => restore(backup.id),
                  backup.id,
                ),
              )}
              {button(t("saveSyncBack"), goBack)}
            </>
          )}
          {view === "link" && (
            <>
              {remote.map((item) =>
                button(`${item.key} · ${item.deviceName}`, () => link(item.key), item.key),
              )}
              {button(t("saveSyncBack"), goBack)}
            </>
          )}
          {view === "menu" && (
            <>
              {entry?.eligible && ready && !entry.enabled && (
                <>
                  {button(t("saveSyncTurnOn"), turnOn)}
                  {button(t("saveSyncLinkExisting"), openLink)}
                </>
              )}
              {entry?.eligible && ready && entry.enabled && (
                <>
                  {button(t("saveSyncSyncNow"), () => run("sync"))}
                  {button(t("saveSyncPush"), () => run("push"))}
                  {button(t("saveSyncPull"), () => run("pull"))}
                  {button(t("saveSyncRestoreBackup"), openBackups)}
                  {button(t("saveSyncLocate"), locate)}
                  {button(t("saveSyncLinkExisting"), openLink)}
                  {button(t("saveSyncTurnOff"), turnOff)}
                </>
              )}
              {button(t("saveSyncClose"), onClose)}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
