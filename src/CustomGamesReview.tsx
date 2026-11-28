import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { GameDraft, Language } from "./types";
import { translate, type TranslationKey } from "./i18n";
import { gamepadButtonLabel } from "./controllerLabels";
import type { ControllerScheme } from "./types";

type CustomGamesReviewProps = {
  candidates: GameDraft[];
  language: Language;
  controllerConnected: boolean;
  controllerScheme: ControllerScheme;
  onConfirm: (games: GameDraft[]) => Promise<boolean>;
  onIgnore: (games: GameDraft[]) => Promise<boolean>;
  onDismiss: () => void;
};

export default function CustomGamesReview({
  candidates,
  language,
  controllerConnected,
  controllerScheme,
  onConfirm,
  onIgnore,
  onDismiss,
}: CustomGamesReviewProps) {
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [busy, setBusy] = useState(false);
  const dialogRef = useRef<HTMLElement>(null);
  const t = (key: TranslationKey, values?: Record<string, string | number>) =>
    translate(language, key, values);
  const allSelected = selected.size === candidates.length;

  useEffect(() => {
    dialogRef.current?.querySelector<HTMLInputElement>("input")?.focus();
  }, []);

  const moveFocus = (direction: -1 | 1) => {
    const controls = Array.from(
      dialogRef.current?.querySelectorAll<HTMLElement>(
        "button:not(:disabled), input:not(:disabled)",
      ) ?? [],
    );
    const current = controls.indexOf(document.activeElement as HTMLElement);
    controls[(current + direction + controls.length) % controls.length]?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Backspace") {
      event.preventDefault();
      onDismiss();
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      event.preventDefault();
      moveFocus(-1);
    } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      event.preventDefault();
      moveFocus(1);
    } else if (event.key === "Tab") {
      event.preventDefault();
      moveFocus(event.shiftKey ? -1 : 1);
    }
  };

  const toggle = (id: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const confirm = async () => {
    if (busy || selected.size === 0) return;
    setBusy(true);
    try {
      if (await onConfirm(candidates.filter((game) => selected.has(game.id)))) onDismiss();
    } finally {
      setBusy(false);
    }
  };

  const ignore = async () => {
    if (busy || selected.size === 0) return;
    setBusy(true);
    try {
      if (await onIgnore(candidates.filter((game) => selected.has(game.id)))) {
        setSelected(new Set());
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="art-picker exit-overlay">
      <section
        ref={dialogRef}
        className="exit-panel custom-games-panel"
        role="dialog"
        aria-modal="true"
        aria-labelledby="custom-games-title"
        aria-describedby="custom-games-description"
        onKeyDown={handleKeyDown}
      >
        <p className="eyebrow">{t("customGamesEyebrow")}</p>
        <h2 id="custom-games-title">{t("customGamesTitle")}</h2>
        <p id="custom-games-description">{t("customGamesDescription", { count: candidates.length })}</p>
        <div className="custom-games-list" role="group" aria-label={t("customGamesCandidates")}>
          <label className="custom-game-choice custom-game-select-all">
            <input
              type="checkbox"
              checked={allSelected}
              disabled={busy}
              onChange={() =>
                setSelected(allSelected ? new Set() : new Set(candidates.map((game) => game.id)))
              }
            />
            <span><strong>{t("selectAllGames")}</strong></span>
          </label>
          {candidates.map((game) => (
            <label className="custom-game-choice" key={game.id}>
              <input
                type="checkbox"
                checked={selected.has(game.id)}
                disabled={busy}
                onChange={() => toggle(game.id)}
              />
              <span>
                <strong>{game.title}</strong>
                <small>{game.exe}</small>
              </span>
            </label>
          ))}
        </div>
        <div className="exit-actions">
          <button type="button" className="art-button" disabled={busy} onClick={onDismiss}>
            {t("notNow")}
          </button>
          <button
            type="button"
            className="art-button is-focused"
            disabled={busy || selected.size === 0}
            onClick={() => void confirm()}
          >
            {busy ? t("addingGames") : t("addSelectedGames", { count: selected.size })}
          </button>
          <button
            type="button"
            className="art-button is-danger"
            disabled={busy || selected.size === 0}
            onClick={() => void ignore()}
          >
            {t("ignoreSelectedGames", { count: selected.size })}
          </button>
        </div>
        <p className="exit-hint">
          {controllerConnected
            ? t("customGamesGamepadHint", {
                confirm: gamepadButtonLabel(0, controllerScheme),
                cancel: gamepadButtonLabel(1, controllerScheme),
              })
            : t("customGamesKeyboardHint")}
        </p>
      </section>
    </div>
  );
}
