import { useEffect, useState } from "react";
import { Volume2, Gamepad2, Library, RefreshCw, Settings2 } from "lucide-react";
import { SETTINGS_TABS, type SettingsTab } from "./settingsNavigation";
import { BGM_TRACKS, type AudioPreferences } from "./audio";
import ControllerDiagram from "./ControllerDiagram";
import GitSyncSection from "./GitSyncSection";
import { translate, type TranslationKey } from "./i18n";
import { nextSizeCap, type SaveSyncSettings, type SaveSyncStatus } from "./saveSync";
import type { ControllerScheme, HomeButtonStatus, Language, ThemeName, UpdatePhase, UpdateStatus } from "./types";

type SettingsProps = {
  theme: ThemeName;
  language: Language;
  controllerScheme: ControllerScheme;
  hideCoverLabels: boolean;
  keepDisplayAwake: boolean;
  alwaysAnimate: boolean;
  padMouse: boolean;
  padMouseSupported: boolean;
  keepDisplayAwakeSupported: boolean;
  homeButton: HomeButtonStatus | null;
  onHomeTakeover: (enabled: boolean) => void;
  audioPreferences: AudioPreferences;
  row: number;
  tab: SettingsTab;
  onTab: (tab: SettingsTab) => void;
  sgdbConfigured: boolean;
  onTheme: (theme: ThemeName) => void;
  onLanguage: (language: Language) => void;
  onControllerScheme: (scheme: ControllerScheme) => void;
  onHideCoverLabels: (hide: boolean) => void;
  onKeepDisplayAwake: (keep: boolean) => void;
  onAlwaysAnimate: (alwaysAnimate: boolean) => void;
  onPadMouse: (enabled: boolean) => void;
  onBgmEnabled: (enabled: boolean) => void;
  onSfxEnabled: (enabled: boolean) => void;
  onToggleBgmTrack: (trackId: string) => void;
  onRow: (row: number) => void;
  onClose: () => void;
  onSaveKey: (key: string) => Promise<boolean>;
  onClearKey: () => Promise<boolean>;
  onScan: () => Promise<number>;
  onManageIgnored: () => void;
  saveSync: SaveSyncStatus | null;
  saveSyncBusy: boolean;
  onSaveSyncSettings: (patch: Partial<SaveSyncSettings>) => void;
  onSaveSyncPickFolder: () => void;
  onSaveSyncManifest: () => void;
  onSaveSyncEnableAll: () => void;
  update: UpdateStatus | null;
  updateConfirming: boolean;
  onUpdateAction: () => void;
  onUpdateCancel: () => void;
  onUpdateCheckOnLaunch: (enabled: boolean) => void;
  downloadsSupported: boolean;
  downloadsActive: number;
  onOpenDownloads: () => void;
};

const THEMES: { id: ThemeName; label: "night" | "physical" | "famicom"; detail: "nightDetail" | "physicalDetail" | "famicomDetail" }[] = [
  { id: "night", label: "night", detail: "nightDetail" },
  { id: "skeu", label: "physical", detail: "physicalDetail" },
  { id: "famicom", label: "famicom", detail: "famicomDetail" },
];

/** Status line for the Updates row. Failure and blocked states have their own keys. */
function updateMessage(
  phase: UpdatePhase,
  version: string,
  t: (key: TranslationKey, values?: Record<string, string | number>) => string,
): string {
  switch (phase.kind) {
    case "unsupported":
      return t(
        phase.reason === "debugBuild"
          ? "updateUnsupportedDebug"
          : phase.reason === "notConfigured"
            ? "updateUnsupportedNotConfigured"
            : "updateUnsupportedPackage",
      );
    case "idle":
      return t("updateIdle", { version });
    case "checking":
      return t("updateChecking");
    case "upToDate":
      return t("updateUpToDate", { version });
    case "available":
      return t("updateAvailable", { version: phase.version });
    case "downloading":
      return phase.percent === null
        ? t("updateDownloading")
        : t("updateDownloadingPercent", { percent: phase.percent });
    case "installing":
      return t("updateInstalling");
    case "failed":
      if (phase.reason === "check") return t("updateCheckFailed");
      if (phase.reason === "download") return t("updateDownloadFailed");
      if (phase.reason === "blocked") return t("updateBlockedByGame");
      return t("updateInstallFailed");
  }
}

export default function Settings({
  theme,
  language,
  controllerScheme,
  hideCoverLabels,
  keepDisplayAwake,
  alwaysAnimate,
  padMouse,
  padMouseSupported,
  keepDisplayAwakeSupported,
  homeButton,
  onHomeTakeover,
  audioPreferences,
  row,
  tab,
  onTab,
  sgdbConfigured,
  onTheme,
  onLanguage,
  onControllerScheme,
  onHideCoverLabels,
  onKeepDisplayAwake,
  onAlwaysAnimate,
  onPadMouse,
  onBgmEnabled,
  onSfxEnabled,
  onToggleBgmTrack,
  onRow,
  onClose,
  onSaveKey,
  onClearKey,
  onScan,
  onManageIgnored,
  saveSync,
  saveSyncBusy,
  onSaveSyncSettings,
  onSaveSyncPickFolder,
  onSaveSyncManifest,
  onSaveSyncEnableAll,
  update,
  updateConfirming,
  onUpdateAction,
  onUpdateCancel,
  onUpdateCheckOnLaunch,
  downloadsSupported,
  downloadsActive,
  onOpenDownloads,
}: SettingsProps) {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate(language, key, values);
  const icons = [Settings2, Volume2, Gamepad2, Library, RefreshCw];
  const tabLabels = ["settingsGeneral", "settingsAudio", "settingsControlsTab", "settingsLibrary", "settingsSaveSync"] as const;
  const [keyDraft, setKeyDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [scanMessage, setScanMessage] = useState("");
  const [deviceDraft, setDeviceDraft] = useState(saveSync?.deviceName ?? "");
  const updatePhase = update?.phase;
  const updateUnsupported = updatePhase?.kind === "unsupported";
  const updateBusy =
    updatePhase?.kind === "checking" || updatePhase?.kind === "downloading" || updatePhase?.kind === "installing";
  const updateActionDisabled = !update || updateUnsupported || updateBusy;
  const updateCancelVisible = updateConfirming || updatePhase?.kind === "downloading";
  const updateActionLabel =
    updatePhase?.kind === "available"
      ? updateConfirming
        ? t("updateConfirmInstall", { version: updatePhase.version })
        : t("updateInstallVersion", { version: updatePhase.version })
      : updatePhase?.kind === "checking"
        ? t("updateChecking")
        : updatePhase?.kind === "downloading"
          ? t("updateDownloading")
          : updatePhase?.kind === "installing"
            ? t("updateInstalling")
            : t("updateCheck");

  useEffect(() => {
    if (saveSync) setDeviceDraft(saveSync.deviceName);
  }, [saveSync?.deviceName]);

  const syncOn = Boolean(saveSync?.enabled);
  // Options that only matter while Save sync is on are dimmed and skipped by the arrows.
  const syncRowClass = (target: number, dependent: boolean) =>
    [
      "setting",
      "savesync-section",
      row === target ? "is-focused" : "",
      dependent && !syncOn ? "is-dimmed" : "",
    ]
      .filter(Boolean)
      .join(" ");

  const commitDeviceName = () => {
    const name = deviceDraft.trim();
    if (saveSync && name && name !== saveSync.deviceName) onSaveSyncSettings({ deviceName: name });
    else if (saveSync) setDeviceDraft(saveSync.deviceName);
  };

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
          ? added === 1
            ? t("scanCompleteAddedOne")
            : t("scanCompleteAddedMany", { count: added })
          : added === 0
            ? t("scanCompleteNone")
            : t("scanFinishedNotification"),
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
          <p className="eyebrow">{t("settingsEyebrow")}</p>
          <h1 id="settings-title">{t("settingsTitle")}</h1>
          <p id="settings-intro" className="settings-intro">
            {t("settingsIntro")}
          </p>
        </div>
      </header>

      <nav className="settings-tabs" role="tablist" aria-label={t("settings")}>
        <span className="settings-bumper" aria-hidden="true">LB</span>
        {SETTINGS_TABS.map((item, index) => {
          const Icon = icons[index];
          return (
            <button key={item.id} id={`settings-tab-${item.id}`} type="button" role="tab"
              aria-selected={tab === item.id} aria-controls="settings-tab-panel"
              tabIndex={tab === item.id ? 0 : -1}
              className={tab === item.id ? "settings-tab is-active" : "settings-tab"}
              onClick={() => onTab(item.id)}>
              <Icon size={22} aria-hidden="true" /> <span>{t(tabLabels[index])}</span>
            </button>
          );
        })}
        <span className="settings-bumper" aria-hidden="true">RB</span>
      </nav>
      <div id="settings-tab-panel" role="tabpanel" aria-labelledby={`settings-tab-${tab}`} className="settings-list" data-tab={tab}>
        <section
          className={row === 0 ? "setting is-focused" : "setting"}
          data-row="0"
          aria-labelledby="appearance-title"
          aria-describedby="appearance-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              01
            </span>
            <div>
              <h2 id="appearance-title">{t("appearance")}</h2>
              <p id="appearance-description">
                {t(theme === "night" ? "themeNightDescription" : theme === "skeu" ? "themePhysicalDescription" : "themeFamicomDescription")}
              </p>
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
                  <span className="theme-option-title">{t(option.label)}</span>
                  <span className="theme-option-detail">{t(option.detail)}</span>
                </span>
                <span className="theme-check" aria-hidden="true">
                  {theme === option.id ? t("selected") : ""}
                </span>
              </button>
            ))}
          </div>
        </section>

        <section
          className={row === 1 ? "setting setting-language is-focused" : "setting setting-language"}
          data-row="1"
          aria-labelledby="language-title"
          aria-describedby="language-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">02</span>
            <div>
              <h2 id="language-title">{t("language")}</h2>
              <p id="language-description">{t("languageDescription")}</p>
            </div>
          </div>
          <div className="language-switch" role="radiogroup" aria-labelledby="language-title">
            {(["en", "vi"] as const).map((option) => (
              <button
                id={`language-${option}`}
                key={option}
                type="button"
                role="radio"
                aria-checked={language === option}
                tabIndex={language === option ? 0 : -1}
                className={language === option ? "key-button language-option is-on" : "key-button language-option"}
                onFocus={() => onRow(1)}
                onClick={(event) => {
                  event.stopPropagation();
                  onRow(1);
                  onLanguage(option);
                }}
              >
                {option === "en" ? t("english") : t("vietnamese")}
              </button>
            ))}
          </div>
        </section>

        <section
          className={row === 2 ? "setting setting-controller-scheme is-focused" : "setting setting-controller-scheme"}
          data-row="2"
          aria-labelledby="controller-scheme-title"
          aria-describedby="controller-scheme-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">03</span>
            <div>
              <h2 id="controller-scheme-title">{t("controllerLabelScheme")}</h2>
              <p id="controller-scheme-description">{t("controllerLabelSchemeDescription")}</p>
            </div>
          </div>
          <div className="setting-content controller-scheme-content">
            <div className="controller-scheme-switch" role="radiogroup" aria-labelledby="controller-scheme-title">
              {(["playstation", "xbox", "nintendo"] as const).map((option) => (
                <button
                  id={`controller-scheme-${option}`}
                  key={option}
                  type="button"
                  role="radio"
                  aria-checked={controllerScheme === option}
                  tabIndex={controllerScheme === option ? 0 : -1}
                  className={controllerScheme === option ? "key-button controller-scheme-option is-on" : "key-button controller-scheme-option"}
                  onFocus={() => onRow(2)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(2);
                    onControllerScheme(option);
                  }}
                >
                  {t(option === "playstation" ? "controllerPlayStation" : option === "xbox" ? "controllerXbox" : "controllerNintendo")}
                </button>
              ))}
            </div>
            <ControllerDiagram scheme={controllerScheme} language={language} />
          </div>
        </section>

        <section
          className={row === 3 ? "setting setting-key is-focused" : "setting setting-key"}
          data-row="3"
          aria-labelledby="steamgriddb-title"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              04
            </span>
            <div>
              <h2 id="steamgriddb-title">SteamGridDB</h2>
              <p>
                {sgdbConfigured
                  ? t("keySavedReady")
                  : t("keyOptional")}
              </p>
            </div>
          </div>
          <div className="setting-content">
            <form
              className="key-form"
              aria-label={t("apiKey")}
              onSubmit={(event) => {
                event.preventDefault();
                onRow(3);
                void save();
              }}
            >
              <label className="key-field">
                <span>{t("apiKey")}</span>
                <input
                  id="sgdb-key"
                  type="password"
                  value={keyDraft}
                  placeholder={sgdbConfigured ? t("replaceSavedKey") : t("pasteKey")}
                  autoComplete="off"
                  spellCheck={false}
                  aria-describedby="sgdb-help"
                  onChange={(event) => setKeyDraft(event.target.value)}
                  onFocus={() => onRow(3)}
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
                  onFocus={() => onRow(3)}
                >
                  {busy ? t("saving") : sgdbConfigured ? t("replaceKey") : t("saveKey")}
                </button>
                {sgdbConfigured && (
                  <button
                    type="button"
                    className="key-button is-quiet"
                    disabled={busy}
                    onFocus={() => onRow(3)}
                    onClick={(event) => {
                      event.stopPropagation();
                      onRow(3);
                      void clear();
                    }}
                  >
                    {t("removeKey")}
                  </button>
                )}
              </div>
            </form>
            <p id="sgdb-help" className="key-help">
              {t("storedLocallyKeyHelp")}
            </p>
          </div>
        </section>

        <section
          className={row === 4 ? "setting setting-labels is-focused" : "setting setting-labels"}
          data-row="4"
          aria-labelledby="cover-labels-title"
          aria-describedby="cover-labels-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              05
            </span>
            <div>
              <h2 id="cover-labels-title">{t("coverLabels")}</h2>
              <p id="cover-labels-description">
                {t("coverLabelsDescription")}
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
              onFocus={() => onRow(4)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(4);
                onHideCoverLabels(!hideCoverLabels);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{hideCoverLabels ? t("labelsHidden") : t("labelsVisible")}</span>
            </button>
          </div>
        </section>

        <section
          className={row === 5 ? "setting is-focused" : "setting"}
          data-row="5"
          aria-labelledby="bgm-title"
          aria-describedby="bgm-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">06</span>
            <div>
              <h2 id="bgm-title">{t("backgroundMusic")}</h2>
              <p id="bgm-description">{t("backgroundMusicDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="audio-bgm-toggle"
              type="button"
              className={audioPreferences.bgmEnabled ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={audioPreferences.bgmEnabled}
              aria-labelledby="bgm-title"
              aria-describedby="bgm-description"
              onFocus={() => onRow(5)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(5);
                onBgmEnabled(!audioPreferences.bgmEnabled);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{audioPreferences.bgmEnabled ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>

        <section
          className={row === 6 ? "setting is-focused" : "setting"}
          data-row="6"
          aria-labelledby="sfx-title"
          aria-describedby="sfx-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">07</span>
            <div>
              <h2 id="sfx-title">{t("navigationSound")}</h2>
              <p id="sfx-description">{t("navigationSoundDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="audio-sfx-toggle"
              type="button"
              className={audioPreferences.sfxEnabled ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={audioPreferences.sfxEnabled}
              aria-labelledby="sfx-title"
              aria-describedby="sfx-description"
              onFocus={() => onRow(6)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(6);
                onSfxEnabled(!audioPreferences.sfxEnabled);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{audioPreferences.sfxEnabled ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>

        <section
          className={row === 7 ? "setting is-focused" : "setting"}
          data-row="7"
          aria-labelledby="bgm-tracks-title"
          aria-describedby="bgm-tracks-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">08</span>
            <div>
              <h2 id="bgm-tracks-title">{t("musicTracks")}</h2>
              <p id="bgm-tracks-description">{t("musicTracksDescription")}</p>
            </div>
          </div>
          <div className="setting-content audio-track-list" role="group" aria-labelledby="bgm-tracks-title">
            {BGM_TRACKS[theme].map((track) => {
              const checked = audioPreferences.selectedBgmTracks[theme]?.includes(track.id) ?? false;
              return (
                <button
                  id={`bgm-track-${track.id}`}
                  key={track.id}
                  type="button"
                  className={checked ? "key-button audio-track is-on" : "key-button audio-track"}
                  role="checkbox"
                  aria-checked={checked}
                  onFocus={() => onRow(7)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(7);
                    onToggleBgmTrack(track.id);
                  }}
                >
                  <span className="preference-toggle-indicator" aria-hidden="true" />
                  <span>{track.label}</span>
                </button>
              );
            })}
          </div>
        </section>

        <section
          className={row === 8 ? "setting setting-scan is-focused" : "setting setting-scan"}
          data-row="8"
          aria-labelledby="launchers-title"
          aria-describedby="launchers-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              09
            </span>
            <div>
              <h2 id="launchers-title">{t("installedLaunchers")}</h2>
              <p id="launchers-description">
                {t("launchersDescription")}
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
              onFocus={() => onRow(8)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(8);
                void scan();
              }}
            >
              {scanning ? t("scanning") : t("scanNow")}
            </button>
            <p id="scan-status" className="scan-status" role="status" aria-live="polite">
              {scanning ? t("scanningLaunchers") : scanMessage}
            </p>
          </div>
        </section>

        <section
          className={row === 9 ? "setting is-focused" : "setting"}
          data-row="9"
          aria-labelledby="always-animate-title"
          aria-describedby="always-animate-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">10</span>
            <div>
              <h2 id="always-animate-title">{t("alwaysAnimate")}</h2>
              <p id="always-animate-description">{t("alwaysAnimateDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="always-animate"
              type="button"
              className={alwaysAnimate ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={alwaysAnimate}
              aria-labelledby="always-animate-title"
              aria-describedby="always-animate-description"
              onFocus={() => onRow(9)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(9);
                onAlwaysAnimate(!alwaysAnimate);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{alwaysAnimate ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>

        {keepDisplayAwakeSupported && <section
          className={row === 10 ? "setting is-focused" : "setting"}
          data-row="10"
          aria-labelledby="display-awake-title"
          aria-describedby="display-awake-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              11
            </span>
            <div>
              <h2 id="display-awake-title">{t("displayAwake")}</h2>
              <p id="display-awake-description">{t("displayAwakeDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="keep-display-awake"
              type="button"
              className={keepDisplayAwake ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={keepDisplayAwake}
              aria-labelledby="display-awake-title"
              aria-describedby="display-awake-description"
              onFocus={() => onRow(10)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(10);
                onKeepDisplayAwake(!keepDisplayAwake);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{keepDisplayAwake ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>}

        {homeButton?.available && <section
          className={row === 20 ? "setting is-focused" : "setting"}
          data-row="20"
          aria-labelledby="home-button-title"
          aria-describedby="home-button-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">12</span>
            <div>
              <h2 id="home-button-title">{t("homeButtonTakeover")}</h2>
              <p id="home-button-description">{t("homeButtonTakeoverDescription")}</p>
              <p className="setting-status">
                {homeButton.takeover
                  ? t("homeButtonTookOver")
                  : homeButton.gameBarOwns
                    ? t("homeButtonGameBarOwns")
                    : null}
                {homeButton.steamRunning && (
                  <>
                    {" "}
                    {t("homeButtonSteamRunning")}
                  </>
                )}
              </p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="home-button-takeover"
              type="button"
              className={homeButton.takeover ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={homeButton.takeover}
              aria-labelledby="home-button-title"
              aria-describedby="home-button-description"
              onFocus={() => onRow(20)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(20);
                onHomeTakeover(!homeButton.takeover);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{homeButton.takeover ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>}

        {padMouseSupported && <section
          className={row === 22 ? "setting is-focused" : "setting"}
          data-row="22"
          aria-labelledby="pad-mouse-title"
          aria-describedby="pad-mouse-description"
        >
          <div className="setting-copy">
            <div>
              <h2 id="pad-mouse-title">{t("padMouse")}</h2>
              <p id="pad-mouse-description">{t("padMouseDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="pad-mouse"
              type="button"
              className={padMouse ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={padMouse}
              aria-labelledby="pad-mouse-title"
              aria-describedby="pad-mouse-description"
              onFocus={() => onRow(22)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(22);
                onPadMouse(!padMouse);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span>{padMouse ? t("audioOn") : t("audioOff")}</span>
            </button>
          </div>
        </section>}

        {update && <section
          className={row === 21 ? "setting setting-update is-focused" : "setting setting-update"}
          data-row="21"
          aria-labelledby="update-title"
          aria-describedby="update-description"
        >
          <div className="setting-copy">
            <div>
              <h2 id="update-title">{t("updatesTitle")}</h2>
              <p id="update-description">{t("updatesDescription")}</p>
              <p className="setting-status" role="status" aria-live="polite">
                {updateMessage(update.phase, update.currentVersion, t)}
              </p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="update-action"
              type="button"
              className="key-button"
              disabled={updateActionDisabled}
              aria-describedby="update-description"
              onFocus={() => onRow(21)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(21);
                onUpdateAction();
              }}
            >
              {updateActionLabel}
            </button>
            {updateCancelVisible && (
              <button
                id="update-cancel"
                type="button"
                className="key-button"
                onFocus={() => onRow(21)}
                onClick={(event) => {
                  event.stopPropagation();
                  onRow(21);
                  onUpdateCancel();
                }}
              >
                {t("cancel")}
              </button>
            )}
            <button
              id="update-launch-toggle"
              type="button"
              className={update.checkOnLaunch ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
              role="switch"
              aria-checked={update.checkOnLaunch}
              aria-labelledby="update-launch-label"
              disabled={updateUnsupported}
              onFocus={() => onRow(21)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(21);
                onUpdateCheckOnLaunch(!update.checkOnLaunch);
              }}
            >
              <span className="preference-toggle-indicator" aria-hidden="true" />
              <span id="update-launch-label">
                {t("updateCheckOnLaunch")}: {update.checkOnLaunch ? t("audioOn") : t("audioOff")}
              </span>
            </button>
          </div>
        </section>}

        {downloadsSupported && <section
          className={row === 23 ? "setting is-focused" : "setting"}
          data-row="23"
          aria-labelledby="downloads-title"
          aria-describedby="downloads-description"
        >
          <div className="setting-copy">
            <div>
              <h2 id="downloads-title">{t("downloads")}</h2>
              <p id="downloads-description">{t("downloadsDescription")}</p>
              {downloadsActive > 0 && (
                <p className="setting-status" role="status" aria-live="polite">
                  {t("downloadsActiveCount", { count: downloadsActive })}
                </p>
              )}
            </div>
          </div>
          <div className="setting-content">
            <button
              id="open-downloads"
              type="button"
              className="key-button"
              aria-describedby="downloads-description"
              onFocus={() => onRow(23)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(23);
                onOpenDownloads();
              }}
            >
              {t("downloadsOpen")}
            </button>
          </div>
        </section>}

        <section
          className={row === 12 ? "setting is-focused" : "setting"}
          data-row="12"
          aria-labelledby="ignored-programs-title"
          aria-describedby="ignored-programs-description"
        >
          <div className="setting-copy">
            <span className="setting-index" aria-hidden="true">
              13
            </span>
            <div>
              <h2 id="ignored-programs-title">{t("ignoredPrograms")}</h2>
              <p id="ignored-programs-description">{t("ignoredProgramsDescription")}</p>
            </div>
          </div>
          <div className="setting-content">
            <button
              id="manage-ignored"
              type="button"
              className="key-button"
              aria-describedby="ignored-programs-description"
              onFocus={() => onRow(12)}
              onClick={(event) => {
                event.stopPropagation();
                onRow(12);
                onManageIgnored();
              }}
            >
              {t("manageIgnored")}
            </button>
          </div>
        </section>

        {tab === "savesync" && (
          <>
            {(!saveSync || !saveSync.supported) && (
              <p className="savesync-note savesync-section" role="status">
                {t(saveSync ? "saveSyncWindowsOnly" : "saveSyncOnlyDesktop")}
              </p>
            )}
            {saveSync?.supported && !syncOn && (
              <p className="savesync-note savesync-section" role="status">
                {t("saveSyncTurnOnFirst")}
              </p>
            )}
            <section
              className={row === 13 ? "setting savesync-section is-focused" : "setting savesync-section"}
              aria-labelledby="savesync-enabled-title"
              aria-describedby="savesync-enabled-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">14</span>
                <div>
                  <h2 id="savesync-enabled-title">{t("saveSyncSettingsTitle")}</h2>
                  <p id="savesync-enabled-description">{t("saveSyncDescription")}</p>
                </div>
              </div>
              <div className="setting-content">
                <button
                  id="savesync-enabled"
                  type="button"
                  className={saveSync?.enabled ? "key-button preference-toggle is-on" : "key-button preference-toggle"}
                  role="switch"
                  aria-checked={Boolean(saveSync?.enabled)}
                  aria-labelledby="savesync-enabled-title"
                  aria-describedby="savesync-enabled-description"
                  disabled={!saveSync?.supported || saveSyncBusy}
                  onFocus={() => onRow(13)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(13);
                    if (saveSync) onSaveSyncSettings({ enabled: !saveSync.enabled });
                  }}
                >
                  <span className="preference-toggle-indicator" aria-hidden="true" />
                  <span>{saveSync?.enabled ? t("saveSyncOn") : t("saveSyncOff")}</span>
                </button>
              </div>
            </section>

            <section
              className={row === 14 ? "setting savesync-section is-focused" : "setting savesync-section"}
              aria-labelledby="savesync-folder-title"
              aria-describedby="savesync-folder-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">15</span>
                <div>
                  <h2 id="savesync-folder-title">{t("saveSyncFolderTitle")}</h2>
                  <p id="savesync-folder-description">{t("saveSyncFolderDescription")}</p>
                </div>
              </div>
              <div className="setting-content savesync-content">
                <button
                  id="savesync-folder"
                  type="button"
                  className="key-button"
                  disabled={!saveSync?.supported || saveSyncBusy}
                  aria-describedby="savesync-folder-description savesync-folder-value"
                  onFocus={() => onRow(14)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(14);
                    onSaveSyncPickFolder();
                  }}
                >
                  {t("saveSyncChooseFolder")}
                </button>
                <p id="savesync-folder-value" className="savesync-value">
                  {saveSync?.folder ?? t("saveSyncFolderNone")}
                </p>
              </div>
            </section>

            <section
              className={row === 15 ? "setting savesync-section is-focused" : "setting savesync-section"}
              aria-labelledby="savesync-device-title"
              aria-describedby="savesync-device-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">16</span>
                <div>
                  <h2 id="savesync-device-title">{t("saveSyncDeviceTitle")}</h2>
                  <p id="savesync-device-description">{t("saveSyncDeviceDescription")}</p>
                </div>
              </div>
              <div className="setting-content">
                <label className="key-field">
                <input
                  id="savesync-device"
                  type="text"
                  maxLength={40}
                  value={deviceDraft}
                  disabled={!saveSync?.supported || saveSyncBusy}
                  aria-label={t("saveSyncDeviceLabel")}
                  onFocus={() => onRow(15)}
                  onChange={(event) => setDeviceDraft(event.target.value)}
                  onBlur={commitDeviceName}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      event.stopPropagation();
                      commitDeviceName();
                      event.currentTarget.blur();
                    }
                  }}
                />
                </label>
              </div>
            </section>

            <section
              className={syncRowClass(16, true)}
              aria-disabled={!syncOn}
              aria-labelledby="savesync-cap-title"
              aria-describedby="savesync-cap-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">17</span>
                <div>
                  <h2 id="savesync-cap-title">{t("saveSyncCapTitle")}</h2>
                  <p id="savesync-cap-description">{t("saveSyncCapDescription")}</p>
                </div>
              </div>
              <div className="setting-content">
                <button
                  id="savesync-cap"
                  type="button"
                  className="key-button"
                  disabled={!saveSync?.supported || !syncOn || saveSyncBusy}
                  aria-describedby="savesync-cap-description"
                  onFocus={() => onRow(16)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(16);
                    if (saveSync) onSaveSyncSettings({ sizeCapMb: nextSizeCap(saveSync.sizeCapMb) });
                  }}
                >
                  {t("saveSyncCapValue", { count: saveSync?.sizeCapMb ?? 200 })}
                </button>
              </div>
            </section>

            <section
              className={syncRowClass(17, true)}
              aria-disabled={!syncOn}
              aria-labelledby="savesync-manifest-title"
              aria-describedby="savesync-manifest-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">18</span>
                <div>
                  <h2 id="savesync-manifest-title">{t("saveSyncManifestTitle")}</h2>
                  <p id="savesync-manifest-description">{t("saveSyncManifestDescription")}</p>
                </div>
              </div>
              <div className="setting-content savesync-content">
                <button
                  id="savesync-manifest"
                  type="button"
                  className="key-button"
                  disabled={!saveSync?.enabled || saveSyncBusy}
                  aria-describedby="savesync-manifest-description savesync-manifest-status"
                  onFocus={() => onRow(17)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(17);
                    onSaveSyncManifest();
                  }}
                >
                  {saveSyncBusy ? t("saveSyncManifestUpdating") : t("saveSyncManifestUpdate")}
                </button>
                <p id="savesync-manifest-status" className="savesync-value" role="status" aria-live="polite">
                  {saveSync && saveSync.manifestGames > 0
                    ? t("saveSyncManifestStatus", { count: saveSync.manifestGames })
                    : t("saveSyncManifestNever")}
                </p>
              </div>
            </section>

            <section
              className={syncRowClass(18, true)}
              aria-disabled={!syncOn}
              aria-labelledby="savesync-enable-all-title"
              aria-describedby="savesync-enable-all-description"
            >
              <div className="setting-copy">
                <span className="setting-index" aria-hidden="true">19</span>
                <div>
                  <h2 id="savesync-enable-all-title">{t("saveSyncEnableAllTitle")}</h2>
                  <p id="savesync-enable-all-description">{t("saveSyncEnableAllDescription")}</p>
                </div>
              </div>
              <div className="setting-content">
                <button
                  id="savesync-enable-all"
                  type="button"
                  className="key-button"
                  disabled={!saveSync?.enabled || saveSyncBusy}
                  aria-describedby="savesync-enable-all-description"
                  onFocus={() => onRow(18)}
                  onClick={(event) => {
                    event.stopPropagation();
                    onRow(18);
                    onSaveSyncEnableAll();
                  }}
                >
                  {t("saveSyncEnableAll")}
                </button>
              </div>
            </section>

            <GitSyncSection
              language={language}
              row={row}
              supported={Boolean(saveSync?.supported)}
              syncEnabled={syncOn}
              folder={saveSync?.folder ?? null}
              onRow={onRow}
            />
          </>
        )}
      </div>

      <footer className="settings-footer">
        <p>{t("changesSaved")}</p>
        <button
          id="settings-done"
          type="button"
          className={row === 11 ? "setting-done is-focused" : "setting-done"}
          onFocus={() => onRow(11)}
          onClick={(event) => {
            event.stopPropagation();
            onClose();
          }}
        >
          {t("done")}
        </button>
      </footer>
    </section>
  );
}
