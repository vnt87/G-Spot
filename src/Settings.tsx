import { useEffect, useState } from "react";
import type { ThemeName } from "./types";

type SettingsProps = {
  theme: ThemeName;
  hideCoverLabels: boolean;
  row: number;
  sgdbConfigured: boolean;
  onTheme: (theme: ThemeName) => void;
  onHideCoverLabels: (hide: boolean) => void;
  onRow: (row: number) => void;
  onClose: () => void;
  onSaveKey: (key: string) => Promise<boolean>;
  onClearKey: () => Promise<boolean>;
  onScan: () => Promise<number>;
};

const THEMES: { id: ThemeName; label: string; detail: string }[] = [
  { id: "night", label: "Night", detail: "Dark and easy on the eyes" },
  { id: "skeu", label: "Physical", detail: "Wood, metal, and CRT" },
  { id: "famicom", label: "Famicom", detail: "Warm plastic and red controls" },
];

const THEME_DESCRIPTIONS: Record<ThemeName, string> = {
  night: "A dark shelf, designed for relaxed viewing from the couch.",
  skeu: "A tactile wood-and-metal console with a glowing CRT display.",
  famicom: "Warm molded plastic, red controls, and cartridge-era details.",
};

export default function Settings({
  theme,
  hideCoverLabels,
  row,
  sgdbConfigured,
  onTheme,
  onHideCoverLabels,
  onRow,
  onClose,
  onSaveKey,
  onClearKey,
  onScan,
}: SettingsProps) {
  const [keyDraft, setKeyDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [scanMessage, setScanMessage] = useState("");

  useEffect(() => {
    document.getElementById(`theme-${theme}`)?.focus({ preventScroll: true });
  }, []);

  const save = async () => {
    if (busy || !keyDraft.trim()) return;
    setBusy(true);
    try {
      if (await onSaveKey(keyDraft)) setKeyDraft("");
    } finally {
      setBusy(false);
    }
  };

  const clear = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await onClearKey();
      setKeyDraft("");
    } finally {
      setBusy(false);
    }
  };

  const scan = async () => {
    if (scanning) return;
    setScanning(true);
    setScanMessage("");
    try {
      const added = await onScan();
      setScanMessage(
        added > 0
          ? `Scan complete. Added ${added} game${added === 1 ? "" : "s"}.`
          : added === 0
            ? "Scan complete. No new games found."
            : "Scan finished. See the notification for details.",
      );
    } finally {
      setScanning(false);
    }
  };

  return (
    <section
      id="settings-panel"
      className="settings"
      aria-labelledby="settings-title"
      aria-describedby="settings-intro"
    >
      <header className="settings-head">
        <div>
          <p className="eyebrow">Device</p>
          <h1 id="settings-title">Settings</h1>
          <p id="settings-intro" className="settings-intro">
            Personalize your shelf and manage installed games.
          </p>
        </div>
        <span className="settings-count" aria-label="Four settings">
          04
        </span>
      </header>

      <div className="settings-list">
        <section
          className={row === 0 ? "setting is-focused" : "setting"}
          aria-labelledby="appearance-title"
          aria-describedby="appearance-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              01
            </span>
            <div>
              <h2 id="appearance-title">Appearance</h2>
              <p id="appearance-description">{THEME_DESCRIPTIONS[theme]}</p>
            </div>
          </div>
          <div
            className="theme-switch"
            role="radiogroup"
            aria-labelledby="appearance-title"
            aria-describedby="appearance-description"
          >
            {THEMES.map((option) => (
              <button
                id={`theme-${option.id}`}
                key={option.id}
                type="button"
                role="radio"
                aria-checked={theme === option.id}
                tabIndex={theme === option.id ? 0 : -1}
                className={theme === option.id ? "theme-option is-on" : "theme-option"}
                onFocus={() => onRow(0)}
                onClick={(event) => {
                  event.stopPropagation();
                  onRow(0);
                  onTheme(option.id);
                }}
              >
                <span className={`theme-swatch theme-swatch-${option.id}`} aria-hidden="true" />
                <span className="theme-option-copy">
                  <span className="theme-option-title">{option.label}</span>
                  <span className="theme-option-detail">{option.detail}</span>
                </span>
                <span className="theme-check" aria-hidden="true">
                  {theme === option.id ? "Selected" : ""}
                </span>
              </button>
            ))}
          </div>
        </section>

        <section
          className={row === 1 ? "setting setting-key is-focused" : "setting setting-key"}
          aria-labelledby="steamgriddb-title"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              02
            </span>
            <div>
              <h2 id="steamgriddb-title">SteamGridDB</h2>
              <p>
                {sgdbConfigured
                  ? "Your key is saved on this device. Cover search is ready."
                  : "Optional: add your personal API key to search for game cover art."}
              </p>
            </div>
          </div>
          <div className="setting-content">
            <form
              className="key-form"
              aria-label="SteamGridDB API key"
              onSubmit={(event) => {
                event.preventDefault();
                onRow(1);
                void save();
              }}
            >
              <label className="key-field">
                <span>SteamGridDB API key</span>
                <input
                  id="sgdb-key"
                  type="password"
                  value={keyDraft}
                  placeholder={sgdbConfigured ? "Paste a new key to replace the saved key" : "Paste your key"}
                  autoComplete="off"
                  spellCheck={false}
                  aria-describedby="sgdb-help"
                  onChange={(event) => setKeyDraft(event.target.value)}
                  onFocus={() => onRow(1)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      void save();
                    }
                  }}
                />
              </label>
              <div className="key-actions">
                <button
                  type="submit"
                  className="key-button"
                  disabled={busy || !keyDraft.trim()}
                  onFocus={() => onRow(1)}
                >
                  {busy ? "Saving…" : sgdbConfigured ? "Replace key" : "Save key"}
                </button>
                {sgdbConfigured && (
                  <button
                    type="button"
                    className="key-button is-quiet"
                    disabled={busy}
                    onFocus={() => onRow(1)}
                    onClick={(event) => {
                      event.stopPropagation();
                      onRow(1);
                      void clear();
                    }}
                  >
                    Remove key
                  </button>
                )}
              </div>
            </form>
            <p id="sgdb-help" className="key-help">
              Stored locally and never returned to the interface. Get a key at steamgriddb.com/profile/preferences;
              access is opt-in and for personal, non-commercial use.
            </p>
          </div>
        </section>

        <section
          className={row === 2 ? "setting setting-labels is-focused" : "setting setting-labels"}
          aria-labelledby="cover-labels-title"
          aria-describedby="cover-labels-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              03
            </span>
            <div>
              <h2 id="cover-labels-title">Cover labels</h2>
              <p id="cover-labels-description">
                Hide game names and developers on cards that have cover art.
              </p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="hide-cover-labels"
              type="button"
              className={hideCoverLabels ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={hideCoverLabels}
              aria-labelledby="cover-labels-title"
              aria-describedby="cover-labels-description"
              onFocus={() => onRow(2)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(2);
                onHideCoverLabels(!hideCoverLabels);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{hideCoverLabels ? "Labels hidden" : "Labels visible"}</span>
            </button>
          </div>
        </section>

        <section
          className={row === 3 ? "setting setting-scan is-focused" : "setting setting-scan"}
          aria-labelledby="launchers-title"
          aria-describedby="launchers-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              04
            </span>
            <div>
              <h2 id="launchers-title">Installed launchers</h2>
              <p id="launchers-description">
                Check Steam, Epic Games, and GOG for newly installed titles.
              </p>
            </div>
          </div>
          <div className="setting-content scan-content">
            <button
              id="scan-launchers"
              type="button"
              className="key-button scan-button"
              disabled={scanning}
              aria-busy={scanning}
              aria-describedby="launchers-description scan-status"
              onFocus={() => onRow(3)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(3);
                void scan();
              }}
            >
              {scanning ? "Scanning…" : "Scan now"}
            </button>
            <p id="scan-status" className="scan-status" role="status" aria-live="polite">
              {scanning ? "Scanning installed launchers…" : scanMessage}
            </p>
          </div>
        </section>
      </div>

      <footer className="settings-footer">
        <p>Changes are saved on this device.</p>
        <button
          id="settings-done"
          type="button"
          className={row === 4 ? "setting-done is-focused" : "setting-done"}
          onFocus={() => onRow(4)}
          onClick={(event) => {
            event.stopPropagation();
            onClose();
          }}
        >
          Done
        </button>
      </footer>
    </section>
  );
}
