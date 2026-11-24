import { useState } from "react";
import type { ThemeName } from "./types";

type SettingsProps = {
  theme: ThemeName;
  row: number;
  sgdbConfigured: boolean;
  onTheme: (theme: ThemeName) => void;
  onRow: (row: number) => void;
  onClose: () => void;
  onSaveKey: (key: string) => Promise<boolean>;
  onClearKey: () => Promise<boolean>;
  onScan: () => Promise<number>;
};

export default function Settings({
  theme,
  row,
  sgdbConfigured,
  onTheme,
  onRow,
  onClose,
  onSaveKey,
  onClearKey,
  onScan,
}: SettingsProps) {
  const physical = theme === "skeu";
  const [keyDraft, setKeyDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);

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

  return (
    <div className="settings" role="dialog" aria-label="Settings">
      <p className="eyebrow">Device</p>
      <h1>Settings</h1>
      <div className={row === 0 ? "setting is-focused" : "setting"}>
        <div className="setting-copy">
          <h2>Appearance</h2>
          <p>
            {physical
              ? "Wood, metal, and a cartridge that lifts off the shelf."
              : "A dark shelf, meant to be read from the couch."}
          </p>
        </div>
        <div className="theme-switch" role="radiogroup" aria-label="Appearance">
          <button
            type="button"
            role="radio"
            aria-checked={!physical}
            className={physical ? "theme-option" : "theme-option is-on"}
            onClick={(event) => {
              event.stopPropagation();
              onRow(0);
              onTheme("night");
            }}
          >
            Night
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={physical}
            className={physical ? "theme-option is-on" : "theme-option"}
            onClick={(event) => {
              event.stopPropagation();
              onRow(0);
              onTheme("skeu");
            }}
          >
            Physical
          </button>
        </div>
      </div>

      <div className={row === 1 ? "setting is-focused" : "setting"}>
        <div className="setting-copy">
          <h2>SteamGridDB</h2>
          <p>
            {sgdbConfigured
              ? "Key saved on this PC. Cover art search is ready."
              : "Optional. Paste a personal API key to search for cover art."}
          </p>
        </div>
        <form
          className="key-form"
          onSubmit={(event) => {
            event.preventDefault();
            onRow(1);
            void save();
          }}
        >
          <label className="key-field">
            <span>API key</span>
            <input
              id="sgdb-key"
              type="password"
              value={keyDraft}
              placeholder={sgdbConfigured ? "Saved — paste a new key to replace" : "Paste your key"}
              autoComplete="off"
              spellCheck={false}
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
            <button type="submit" className="key-button" disabled={busy || !keyDraft.trim()}>
              {sgdbConfigured ? "Replace" : "Save"}
            </button>
            {sgdbConfigured && (
              <button
                type="button"
                className="key-button is-quiet"
                disabled={busy}
                onClick={(event) => {
                  event.stopPropagation();
                  onRow(1);
                  void clear();
                }}
              >
                Remove
              </button>
            )}
          </div>
        </form>
          <p className="key-help">
            Get a key at steamgriddb.com/profile/preferences (Steam login). Access is opt-in; SteamGridDB’s terms
            limit use to personal, non-commercial purposes.
          </p>
      </div>

      <div className={row === 2 ? "setting is-focused" : "setting"}>
        <div className="setting-copy">
          <h2>Installed launchers</h2>
          <p>Automatically checks Steam, Epic Games, and GOG when D-mote starts. Scan again for new installs.</p>
        </div>
        <button
          id="scan-launchers"
          type="button"
          className="key-button scan-button"
          disabled={scanning}
          onClick={(event) => {
            event.stopPropagation();
            onRow(2);
            setScanning(true);
            void onScan().finally(() => setScanning(false));
          }}
        >
          {scanning ? "Scanning…" : "Scan now"}
        </button>
      </div>

      <button
        type="button"
        className={row === 3 ? "setting-done is-focused" : "setting-done"}
        onClick={(event) => {
          event.stopPropagation();
          onClose();
        }}
      >
        Done
      </button>
    </div>
  );
}
