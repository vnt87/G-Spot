import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { ControllerScheme, Language } from "./types";
import { translate, type TranslationKey } from "./i18n";
import { gamepadButtonLabel } from "./controllerLabels";
import { listIgnoredPrograms, restoreIgnoredProgram, type IgnoredProgram } from "./shelf";

type IgnoredProgramsDialogProps = {
  language: Language;
  controllerConnected: boolean;
  controllerScheme: ControllerScheme;
  onRestored: (title: string) => void;
  onError: (error: unknown) => void;
  onClose: () => void;
};

/** Settings > Library > Ignored programs: restore programs hidden from the custom scan. */
export default function IgnoredProgramsDialog({
  language,
  controllerConnected,
  controllerScheme,
  onRestored,
  onError,
  onClose,
}: IgnoredProgramsDialogProps) {
  const [items, setItems] = useState<IgnoredProgram[] | null>(null);
  const [busy, setBusy] = useState(false);
  const dialogRef = useRef<HTMLElement>(null);
  const t = (key: TranslationKey, values?: Record<string, string | number>) =>
    translate(language, key, values);

  useEffect(() => {
    let cancelled = false;
    listIgnoredPrograms()
      .then((list) => {
        if (!cancelled) setItems(list);
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setItems([]);
          onError(error);
        }
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (items === null) return;
    const controls = dialogRef.current?.querySelectorAll<HTMLElement>("button:not(:disabled)");
    controls?.[0]?.focus();
    // Only when the list first loads.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items === null]);

  const moveFocus = (direction: -1 | 1) => {
    const controls = Array.from(
      dialogRef.current?.querySelectorAll<HTMLElement>("button:not(:disabled)") ?? [],
    );
    const current = controls.indexOf(document.activeElement as HTMLElement);
    controls[(current + direction + controls.length) % controls.length]?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Backspace") {
      event.preventDefault();
      onClose();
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

  const restore = async (program: IgnoredProgram, index: number) => {
    if (busy) return;
    setBusy(true);
    try {
      setItems(await restoreIgnoredProgram(program.id));
      onRestored(program.title);
      requestAnimationFrame(() => {
        const rows = dialogRef.current?.querySelectorAll<HTMLElement>(".ignored-row:not(:disabled)");
        const next = rows?.[Math.min(index, (rows?.length ?? 1) - 1)];
        (next ?? dialogRef.current?.querySelector<HTMLElement>(".art-button"))?.focus();
      });
    } catch (error: unknown) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };

  const list = items ?? [];

  return (
    <div className="art-picker exit-overlay">
      <section
        ref={dialogRef}
        className="exit-panel custom-games-panel ignored-panel"
        role="dialog"
        aria-modal="true"
        aria-labelledby="ignored-title"
        aria-describedby="ignored-description"
        onKeyDown={handleKeyDown}
      >
        <p className="eyebrow">{t("settingsLibrary")}</p>
        <h2 id="ignored-title">{t("ignoredPrograms")}</h2>
        <p id="ignored-description">
          {items !== null && list.length === 0 ? t("ignoredEmpty") : t("ignoredProgramsDescription")}
        </p>
        <div className="custom-games-list" role="group" aria-label={t("ignoredPrograms")}>
          {list.map((program, index) => (
            <button
              type="button"
              key={program.id}
              className="custom-game-choice ignored-row"
              disabled={busy}
              onClick={() => void restore(program, index)}
            >
              <span>
                <strong>{program.title}</strong>
                <small>{program.exe}</small>
              </span>
              <em>{t("restore")}</em>
            </button>
          ))}
        </div>
        <div className="exit-actions">
          <button type="button" className="art-button is-focused" onClick={onClose}>
            {t("done")}
          </button>
        </div>
        <p className="exit-hint">
          {controllerConnected
            ? t("ignoredGamepadHint", {
                confirm: gamepadButtonLabel(0, controllerScheme),
                cancel: gamepadButtonLabel(1, controllerScheme),
              })
            : t("ignoredKeyboardHint")}
        </p>
      </section>
    </div>
  );
}
