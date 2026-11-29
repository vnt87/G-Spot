import { useCallback, useEffect, useState } from "react";
import { translate } from "./i18n";
import { gitAbortRebase, gitPull, gitPush, gitStatus, type GitOutcome, type GitStatus } from "./saveSync";
import type { Language } from "./types";

export const GIT_ROW = 19;

type GitSyncSectionProps = {
  language: Language;
  row: number;
  supported: boolean;
  /** Save sync itself is on; Git sync is dimmed and inert until then. */
  syncEnabled: boolean;
  folder: string | null;
  onRow: (row: number) => void;
};

type GitResult = { ok: boolean; summary: string; output: string };

function describeError(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

/** Pull, Push and Abort rebase for a sync folder that is a git clone (ADR 0002). */
export default function GitSyncSection({ language, row, supported, syncEnabled, folder, onRow }: GitSyncSectionProps) {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate(language, key, values);
  const [status, setStatus] = useState<GitStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<GitResult | null>(null);

  const refresh = useCallback(async () => {
    try {
      setStatus(await gitStatus());
    } catch {
      setStatus(null);
    }
  }, []);

  useEffect(() => {
    if (!supported || !folder) {
      setStatus(null);
      return;
    }
    void refresh();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [supported, folder, refresh]);

  const run = async (action: () => Promise<GitOutcome>) => {
    if (busy) return;
    setBusy(true);
    setResult(null);
    try {
      const outcome = await action();
      setResult({
        ok: outcome.ok,
        summary: outcome.summary,
        output: outcome.steps
          .map((step) => `$ ${step.command}\n${step.output}`.trim())
          .join("\n\n"),
      });
    } catch (error: unknown) {
      setResult({ ok: false, summary: describeError(error), output: "" });
    } finally {
      setBusy(false);
      await refresh();
    }
  };

  const usable = supported && syncEnabled && Boolean(folder) && status !== null && status.reason === null;
  const canAbort = supported && syncEnabled && Boolean(folder) && status?.rebasing === true;

  let line: string;
  if (!supported || !folder) line = t("gitStatusNoFolder");
  else if (!syncEnabled) line = t("gitStatusSyncOff");
  else if (!status) line = t("gitStatusChecking");
  else if (status.reason) line = t("gitStatusUnavailable", { reason: status.reason });
  else if (status.ahead > 0 || status.behind > 0)
    line = t("gitStatusCounts", { branch: status.branch ?? "", ahead: status.ahead, behind: status.behind });
  else line = t("gitStatusReady", { branch: status.branch ?? "" });

  const guard = (enabled: boolean, action: () => Promise<GitOutcome>) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    onRow(GIT_ROW);
    if (enabled && !busy) void run(action);
  };

  return (
    <section
      className={["setting", "savesync-section", row === GIT_ROW ? "is-focused" : "", syncEnabled ? "" : "is-dimmed"]
        .filter(Boolean)
        .join(" ")}
      aria-disabled={!syncEnabled}
      aria-labelledby="savesync-git-title"
      aria-describedby="savesync-git-description"
    >
      <div className="setting-copy">
        <span className="setting-index" aria-hidden="true">20</span>
        <div>
          <h2 id="savesync-git-title">{t("gitSyncTitle")}</h2>
          <p id="savesync-git-description">{t("gitSyncDescription")}</p>
        </div>
      </div>
      <div className="setting-content savesync-content">
        <div className="git-actions">
          <button
            id="savesync-git-pull"
            type="button"
            className="key-button git-action"
            aria-disabled={!usable || busy}
            aria-describedby="savesync-git-description savesync-git-status"
            onFocus={() => onRow(GIT_ROW)}
            onClick={guard(usable, gitPull)}
          >
            {t("gitPull")}
          </button>
          <button
            id="savesync-git-push"
            type="button"
            className="key-button git-action"
            aria-disabled={!usable || busy}
            aria-describedby="savesync-git-description savesync-git-status"
            onFocus={() => onRow(GIT_ROW)}
            onClick={guard(usable, gitPush)}
          >
            {t("gitPush")}
          </button>
          {canAbort && (
            <button
              id="savesync-git-abort"
              type="button"
              className="key-button git-action"
              aria-disabled={busy}
              aria-describedby="savesync-git-status"
              onFocus={() => onRow(GIT_ROW)}
              onClick={guard(true, gitAbortRebase)}
            >
              {t("gitAbort")}
            </button>
          )}
        </div>
        <p id="savesync-git-status" className="savesync-value" role="status" aria-live="polite">
          {busy ? t("gitRunning") : line}
        </p>
        {result && (
          <div className="git-result" role="status" aria-live="polite" data-ok={result.ok}>
            <p className="git-summary">{result.summary}</p>
            {result.output && (
              <pre className="git-output" aria-label={t("gitOutputLabel")}>{result.output}</pre>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
