import { useEffect, useRef } from "react";
import type { DownloadJob, ExeChoice, Language } from "./types";
import { translate, type TranslationKey } from "./i18n";

/// The inline re-pick state for one installed job. `choices` is null while
/// the install folder is still being scanned.
export type DownloadsRepick = {
  gameId: string;
  current: string | null;
  choices: ExeChoice[] | null;
};

type DownloadsScreenProps = {
  jobs: DownloadJob[];
  language: Language;
  focusIndex: number;
  repick: DownloadsRepick | null;
  onFocus: (index: number) => void;
  onCancel: (jobId: string) => void;
  onRetry: (jobId: string) => void;
  onPause: (jobId: string) => void;
  onResume: (jobId: string) => void;
  onSearch: (jobId: string) => void;
  onOpenFolder: (jobId: string) => void;
  onRemoveFiles: (jobId: string) => void;
  onRepick: (job: DownloadJob) => void;
  onRepickSelect: (jobId: string, exe: string) => void;
  onClose: () => void;
};

function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** index;
  return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

const STATE_LABEL: Record<DownloadJob["state"], TranslationKey> = {
  queued: "downloadStateQueued",
  fetchingMetadata: "downloadStateFetchingMetadata",
  downloading: "downloadStateDownloading",
  paused: "downloadStatePaused",
  stalled: "downloadStateStalled",
  installing: "downloadStateInstalling",
  installed: "downloadStateInstalled",
  error: "downloadStateError",
};

/// The Downloads screen: one card per job with its state, progress, and the
/// actions that job allows. App owns all key and gamepad handling (like
/// Settings); the component only keeps DOM focus on the focused card and
/// reports focus changes back.
export default function DownloadsScreen(props: DownloadsScreenProps) {
  const {
    jobs,
    language,
    focusIndex,
    repick,
    onFocus,
    onCancel,
    onRetry,
    onSearch,
    onPause,
    onResume,
    onOpenFolder,
    onRemoveFiles,
    onRepick,
    onRepickSelect,
    onClose,
  } = props;
  const cardRefs = useRef<(HTMLDivElement | null)[]>([]);

  const t = (key: TranslationKey, values?: Record<string, string | number>) =>
    translate(language, key, values);

  // Keep DOM focus on the focused card when the index changes from outside,
  // clamping when the queue shrank under it.
  useEffect(() => {
    const clamped = Math.min(focusIndex, Math.max(0, cardRefs.current.length - 1));
    const el = cardRefs.current[clamped];
    if (el && document.activeElement !== el) el.focus({ preventScroll: true });
  }, [focusIndex, jobs.length]);

  return (
    <section className="downloads-screen" role="region" aria-label={t("downloads")}>
      <header className="downloads-header">
        <div>
          <h1>{t("downloads")}</h1>
          <p className="downloads-intro">{t("downloadsIntro")}</p>
        </div>
        <button type="button" className="downloads-close key-button" onClick={onClose} aria-label={t("downloadsClose")}>
          {t("back")}
        </button>
      </header>

      {jobs.length === 0 ? (
        <p className="downloads-empty">{t("downloadsEmpty")}</p>
      ) : (
        <ul className="downloads-list" role="list">
          {jobs.map((job, index) => {
            const isFocused = index === focusIndex;
            const jobRepick = repick !== null && repick.gameId === job.gameId ? repick : null;
            const canPause = job.state === "downloading" || job.state === "fetchingMetadata";
            const canResume = job.state === "paused" || job.state === "stalled" || job.state === "queued";
            const canCancel = job.state !== "installed";
            const canRemove =
              job.state === "installed" || job.state === "error" || job.state === "paused" || job.state === "stalled";
            const canRepick = job.state === "installed";
            const pct = Math.round(job.progress * 100);
            return (
              <li key={job.gameId}>
                <div
                  ref={(element) => {
                    cardRefs.current[index] = element;
                  }}
                  className={isFocused ? "download-card is-focused" : "download-card"}
                  tabIndex={isFocused ? 0 : -1}
                  role="group"
                  aria-label={job.title}
                  onFocus={() => onFocus(index)}
                >
                  <div className="download-card-header">
                    <span className="download-card-title">{job.title}</span>
                    <span className={`download-state is-${job.state}`}>{t(STATE_LABEL[job.state])}</span>
                  </div>

                  {(job.state === "downloading" ||
                    job.state === "fetchingMetadata" ||
                    job.state === "stalled" ||
                    job.state === "installing") && (
                    <div
                      className="download-progress"
                      role="progressbar"
                      aria-valuenow={pct}
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-label={t("downloadProgress")}
                    >
                      <div className="download-progress-bar" style={{ width: `${pct}%` }} />
                      <span className="download-progress-label">
                        {job.totalBytes > 0
                          ? t("downloadBytesOf", {
                              done: formatBytes(job.downloadedBytes),
                              total: formatBytes(job.totalBytes),
                            })
                          : t("downloadUnknownSize")}
                        {job.speedBytes > 0 && <> · {t("downloadSpeed", { speed: formatBytes(job.speedBytes) })}</>}
                      </span>
                    </div>
                  )}

                  {job.error !== null && (
                    <p className="download-error" role="alert">
                      {job.error}
                    </p>
                  )}

                  <div className="download-card-actions">
                    {canPause && (
                      <button type="button" className="key-button" onClick={() => onPause(job.gameId)}>
                        {t("downloadPause")}
                      </button>
                    )}
                    {canResume && (
                      <button type="button" className="key-button" onClick={() => onResume(job.gameId)}>
                        {t("downloadResume")}
                      </button>
                    )}
                    {canCancel && (
                      <button type="button" className="key-button" onClick={() => onCancel(job.gameId)}>
                        {t("downloadCancel")}
                      </button>
                    )}
                    {job.state === "error" && (
                      <button type="button" className="key-button" onClick={() => onRetry(job.gameId)}>
                        {t("downloadRetry")}
                      </button>
                    )}
                    {(job.state === "stalled" || job.state === "error") && (
                      <button type="button" className="key-button" onClick={() => onSearch(job.gameId)}>
                        {t("downloadSearchFitgirl")}
                      </button>
                    )}
                    {canRemove && (
                      <button type="button" className="key-button" onClick={() => onRemoveFiles(job.gameId)}>
                        {t("downloadRemoveFiles")}
                      </button>
                    )}
                    <button type="button" className="key-button" onClick={() => onOpenFolder(job.gameId)}>
                      {t("downloadOpenFolder")}
                    </button>
                    {canRepick && (
                      <button
                        type="button"
                        className={jobRepick !== null ? "key-button is-open" : "key-button"}
                        aria-expanded={jobRepick !== null}
                        onClick={() => onRepick(job)}
                      >
                        {t("downloadRepick")}
                      </button>
                    )}
                  </div>

                  {jobRepick !== null && (
                    <div className="download-repick" role="group" aria-label={t("downloadRepickLabel")}>
                      {jobRepick.choices === null ? (
                        <p>{t("downloadRepickLoading")}</p>
                      ) : jobRepick.choices.length === 0 ? (
                        <p>{t("downloadRepickNone")}</p>
                      ) : (
                        <ul role="list">
                          {jobRepick.choices.map((choice) => (
                            <li key={choice.path}>
                              <button
                                type="button"
                                className={
                                  choice.path === jobRepick.current ? "key-button is-on" : "key-button"
                                }
                                aria-pressed={choice.path === jobRepick.current}
                                onClick={() => onRepickSelect(job.gameId, choice.path)}
                              >
                                {choice.name}
                                {choice.path === jobRepick.current && (
                                  <span className="download-current-tag"> ({t("downloadCurrentFile")})</span>
                                )}
                              </button>
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
