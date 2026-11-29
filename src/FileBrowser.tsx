import { useCallback, useEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import { CornerLeftUp, File, Folder, HardDrive } from "lucide-react";
import { gamepadButtonLabel } from "./controllerLabels";
import {
  actionForRow,
  browseDirectory,
  browsePlaces,
  buildRows,
  inputForKey,
  lastDirectory,
  moveRow,
  pageDelta,
  rememberDirectory,
  setFileBrowserOpen,
  type BrowserView,
  type FileBrowserInput,
  type FileBrowserRequest,
} from "./browserLogic";
import { translate, type TranslationKey } from "./i18n";
import type { ControllerScheme, Language } from "./types";

type FileBrowserProps = {
  language: Language;
  controllerConnected: boolean;
  controllerScheme: ControllerScheme;
  request: FileBrowserRequest;
  /** The shelf's gamepad loop forwards controller input here. */
  inputRef: MutableRefObject<((input: FileBrowserInput) => void) | null>;
  onDone: (path: string | null) => void;
};

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * An in-app file and folder browser. The system dialog can't be driven with a
 * gamepad, so this one is a plain list: up/down to move, open to go in, back
 * to go out, and one button to choose the folder you are standing in.
 */
export default function FileBrowser({
  language,
  controllerConnected,
  controllerScheme,
  request,
  inputRef,
  onDone,
}: FileBrowserProps) {
  const t = useCallback(
    (key: TranslationKey, values?: Record<string, string | number>) => translate(language, key, values),
    [language],
  );
  const [view, setView] = useState<BrowserView | null>(null);
  const [index, setIndex] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const previousFocus = useRef<HTMLElement | null>(null);
  const loadToken = useRef(0);
  const extensions = useMemo(() => request.extensions ?? [], [request.extensions]);
  const rows = useMemo(() => (view ? buildRows(view, t("fbUp")) : []), [view, t]);
  const inFolder = view?.kind === "folder";

  const showPlaces = useCallback(async () => {
    const token = ++loadToken.current;
    setLoading(true);
    setError(null);
    try {
      const places = await browsePlaces();
      if (token !== loadToken.current) return;
      setView({ kind: "places", places });
      setIndex(0);
    } catch (failure: unknown) {
      if (token === loadToken.current) setError(messageOf(failure));
    } finally {
      if (token === loadToken.current) setLoading(false);
    }
  }, []);

  /** Loads a folder. `from` is the folder being left, so going up keeps it highlighted. */
  const load = useCallback(
    async (path: string, from?: string): Promise<boolean> => {
      const token = ++loadToken.current;
      setLoading(true);
      setError(null);
      try {
        const listing = await browseDirectory(path, request.mode, extensions);
        if (token !== loadToken.current) return false;
        setView({ kind: "folder", listing });
        const at = from ? listing.entries.findIndex((entry) => entry.path === from) : -1;
        setIndex(at >= 0 ? at + 1 : 0);
        rememberDirectory(request.mode, listing.path);
        return true;
      } catch (failure: unknown) {
        if (token === loadToken.current) setError(messageOf(failure));
        return false;
      } finally {
        if (token === loadToken.current) setLoading(false);
      }
    },
    [extensions, request.mode],
  );

  // Start where the last pick happened, else at the drives and places list.
  useEffect(() => {
    setFileBrowserOpen(true);
    const last = lastDirectory(request.mode);
    void (async () => {
      if (last && (await load(last))) return;
      await showPlaces();
    })();
    return () => setFileBrowserOpen(false);
    // Once, when the browser opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    previousFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => previousFocus.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    document.getElementById(`fb-row-${index}`)?.scrollIntoView({ block: "nearest" });
  }, [index, view]);

  const openRow = useCallback(
    (at: number) => {
      const row = rows[at];
      const action = actionForRow(row, request.mode);
      if (!action) return;
      if (action.type === "pick") onDone(action.path);
      else if (action.type === "places") void showPlaces();
      else void load(action.path, row?.kind === "up" && view?.kind === "folder" ? view.listing.path : undefined);
    },
    [load, onDone, request.mode, rows, showPlaces, view],
  );

  const goParent = useCallback(() => {
    if (!view) return;
    if (view.kind === "places") {
      onDone(null);
      return;
    }
    if (view.listing.parent) void load(view.listing.parent, view.listing.path);
    else void showPlaces();
  }, [load, onDone, showPlaces, view]);

  const chooseHere = useCallback(() => {
    if (request.mode === "folder" && view?.kind === "folder") onDone(view.listing.path);
  }, [onDone, request.mode, view]);

  const useSystemDialog = useCallback(async () => {
    if (!request.native) return;
    try {
      onDone(await request.native());
    } catch {
      onDone(null);
    }
  }, [onDone, request]);

  const handleInput = useCallback(
    (input: FileBrowserInput) => {
      switch (input) {
        case "up":
          setIndex((current) => moveRow(current, -1, rows.length));
          break;
        case "down":
          setIndex((current) => moveRow(current, 1, rows.length));
          break;
        case "pageUp":
          setIndex((current) => moveRow(current, pageDelta(-1), rows.length));
          break;
        case "pageDown":
          setIndex((current) => moveRow(current, pageDelta(1), rows.length));
          break;
        case "open":
          openRow(index);
          break;
        case "parent":
          goParent();
          break;
        case "choose":
          chooseHere();
          break;
        case "places":
          void showPlaces();
          break;
        case "system":
          void useSystemDialog();
          break;
        case "cancel":
          onDone(null);
          break;
      }
    },
    [chooseHere, goParent, index, onDone, openRow, rows.length, showPlaces, useSystemDialog],
  );

  useEffect(() => {
    inputRef.current = handleInput;
    return () => {
      inputRef.current = null;
    };
  }, [handleInput, inputRef]);

  useEffect(() => {
    // Own the keyboard while the browser is open so nothing behind it moves.
    const onKey = (event: KeyboardEvent) => {
      event.stopPropagation();
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const input = inputForKey(event.key);
      if (input === null) return;
      event.preventDefault();
      handleInput(input);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [handleInput]);

  const label = (button: number) => gamepadButtonLabel(button, controllerScheme);
  const fileMode = request.mode === "file";
  const hint = controllerConnected
    ? t(fileMode ? "fbHintPadFile" : "fbHintPad", {
        open: label(0),
        back: label(1),
        choose: label(3),
        places: label(2),
        cancel: label(9),
      })
    : t(fileMode ? "fbHintKeysFile" : "fbHintKeys");
  const location =
    view?.kind === "folder" ? t("fbCurrent", { path: view.listing.path }) : t("fbPlacesHint");
  const note = error
    ? error
    : loading
      ? t("fbLoading")
      : view?.kind === "folder" && view.listing.truncated
        ? t("fbTruncated", { count: view.listing.entries.length })
        : view && rows.length === (view.kind === "folder" ? 1 : 0)
          ? t("fbEmpty")
          : "";

  const icon = (kind: string, placeKind?: string) => {
    if (kind === "up") return <CornerLeftUp aria-hidden="true" />;
    if (kind === "file") return <File aria-hidden="true" />;
    if (kind === "place" && (placeKind === "drive" || placeKind === "root" || placeKind === "volume"))
      return <HardDrive aria-hidden="true" />;
    return <Folder aria-hidden="true" />;
  };

  return (
    <div className="art-picker exit-overlay" role="presentation">
      <div
        className="exit-panel filebrowser"
        role="dialog"
        aria-modal="true"
        aria-labelledby="filebrowser-title"
        aria-describedby="filebrowser-location"
      >
        <p className="eyebrow">{t(fileMode ? "fbEyebrowFile" : "fbEyebrowFolder")}</p>
        <h2 id="filebrowser-title">{request.title}</h2>
        <p id="filebrowser-location" className="filebrowser-location">
          {location}
        </p>
        <div
          className="filebrowser-list"
          role="listbox"
          aria-labelledby="filebrowser-title"
          aria-activedescendant={rows.length > 0 ? `fb-row-${index}` : undefined}
        >
          {rows.map((row, at) => {
            const place = view?.kind === "places" ? view.places[at] : undefined;
            return (
              <div
                key={row.key}
                id={`fb-row-${at}`}
                role="option"
                aria-selected={at === index}
                className={at === index ? `filebrowser-row is-${row.kind} is-active` : `filebrowser-row is-${row.kind}`}
                onClick={() => {
                  setIndex(at);
                  openRow(at);
                }}
              >
                {icon(row.kind, place?.kind)}
                <span>{row.label}</span>
              </div>
            );
          })}
        </div>
        <p className="filebrowser-note" role="status" aria-live="polite">
          {note}
        </p>
        <div className="exit-actions filebrowser-actions">
          {!fileMode && (
            <button type="button" className="art-button" disabled={!inFolder} onClick={chooseHere}>
              {t("fbChooseHere")}
            </button>
          )}
          <button type="button" className="art-button is-quiet" onClick={() => void showPlaces()}>
            {t("fbPlaces")}
          </button>
          {request.native && (
            <button type="button" className="art-button is-quiet" onClick={() => void useSystemDialog()}>
              {t("fbSystemDialog")}
            </button>
          )}
          <button type="button" className="art-button is-quiet" onClick={() => onDone(null)}>
            {t("fbCancel")}
          </button>
        </div>
        <p className="filebrowser-hint">{hint}</p>
      </div>
    </div>
  );
}
