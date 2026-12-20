import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { Gamepad2 } from "lucide-react";
import Settings from "./Settings";
import CustomGamesReview from "./CustomGamesReview";
import IgnoredProgramsDialog from "./IgnoredProgramsDialog";
import SaveSyncDialog, { describeOutcome, type SaveSyncInput } from "./SaveSyncDialog";
import FileBrowser from "./FileBrowser";
import { registerFileBrowser, type FileBrowserInput, type FileBrowserRequest } from "./browserLogic";
import {
  activateSaveSyncRow,
  SAVE_SYNC_ROW_IDS,
  configureSaveSync,
  enableAllSaveSyncGames,
  onSaveSyncResult,
  pickSaveSyncFolder,
  refreshSaveSyncManifest,
  retryPendingSaveSync,
  saveSyncStatus as loadSaveSyncStatus,
  type SaveSyncSettings,
  type SaveSyncStatus,
  type SyncOutcome,
} from "./saveSync";
import { DEPENDENT_SAVE_SYNC_ROWS, SETTINGS_TABS, moveSettingsRow, moveSettingsTab, type SettingsTab } from "./settingsNavigation";
import {
  playSwitchSfx,
  readAudioPreferences,
  resumeThemeAudio,
  saveAudioPreferences,
  syncBgm,
  pauseThemeAudio,
  type AudioPreferences,
} from "./audio";
import { localizedError, translate, type TranslationKey } from "./i18n";
import { faceButtonColor, gamepadButtonLabel, gamepadButtonName } from "./controllerLabels";
import {
  associateNativeController,
  batteryStatusForLevel,
  nativeTelemetryIsTrustworthyFor,
  type NativeControllerDetails,
} from "./controllerDetails";
import { shouldToggleBgm } from "./audioShortcuts";
import {
  beginReorder,
  buildReorderItems,
  insertGameAt,
  moveDropSlot,
  type ReorderState,
} from "./gameReorder";
import {
  stepGameManagementChoice,
  type GameManagementChoice,
} from "./gameManagement";
import { clearHandsOff, markHandsOff, padInputActive } from "./pointerMode";
import { pointerSelection } from "./cardPointer";
import executableSourceIcon from "./assets/source-icons/executable.svg";
import epicGamesSourceIcon from "./assets/source-icons/epic-games.svg";
import gogSourceIcon from "./assets/source-icons/gog.svg";
import steamSourceIcon from "./assets/source-icons/steam.svg";
import {
  applyArtwork,
  autoArtwork,
  artworkImage,
  clearArtwork,
  draftFromPath,
  getHomeButtonStatus,
  getPlatformInfo,
  isDesktop,
  launchGame,
  minimizeToTray,
  loadShelf,
  onGameExited,
  onGameLaunched,
  pickProgram,
  rememberGame,
  removeGame,
  saveShelf,
  saveHideCoverLabels,
  ignoreCustomGames,
  saveKeepDisplayAwake,
  savePadMouse,
  setHomeTakeover,
  saveAlwaysAnimate,
  saveControllerScheme,
  saveLanguage,
  saveSteamGridDbKey,
  saveTheme,
  readControllerSystemDetails,
  scanCustomGames,
  scanInstalledGames,
  searchArtwork,
  steamGridDbStatus,
  toDraft,
  uninstallGame,
  uninstallPlan as getUninstallPlan,
  cancelUpdateDownload,
  checkForUpdates,
  getUpdateStatus,
  onUpdateState,
  saveUpdateCheckOnLaunch,
  startUpdateInstall,
  openDiscoveryLink,
  cancelDownload,
  getDownloadExeChoices,
  getDownloadsStatus,
  onDownloadsState,
  openDownloadFolder,
  pauseDownload,
  removeDownloadFiles,
  repickDownloadExe,
  resumeDownload,
  retryDownload,
  startDownload,
} from "./shelf";
import DiscoveryShelf from "./DiscoveryShelf";
import DiscoverySetup from "./DiscoverySetup";
import DownloadsScreen, { type DownloadsRepick } from "./DownloadsScreen";
import { useDiscovery } from "./useDiscovery";
import { canSwitchMode, isModeShortcut, nextByRect, otherMode, type Direction } from "./discoveryLogic";
import { inkFor, markFor } from "./cardStyle";
import type { AppMode, ArtCandidate, ControllerScheme, DiscoveryLink, DownloadJob, DownloadsStatus, Game, GameDraft, GameSource, HomeButtonStatus, Language, ThemeName, UninstallPlan, UpdateStatus } from "./types";
import "./App.css";

// The three choices on the exit dialog, in left-to-right order.
type ExitChoice = "cancel" | "tray" | "exit";
const EXIT_CHOICES: readonly ExitChoice[] = ["cancel", "tray", "exit"];

type ShelfMenuEntry = "play" | "move" | "remove" | "uninstall";

const SHELF_MENU_LABELS: Record<ShelfMenuEntry, TranslationKey> = {
  play: "menuPlay",
  move: "menuMove",
  remove: "menuRemove",
  uninstall: "menuUninstall",
};

/// Labels and accessible names for the Discovery open-menu options.
const OPEN_MENU_LABELS: Record<DiscoveryLink, TranslationKey> = {
  store: "discoveryOpenStore",
  appnetica: "discoverySearchAppnetica",
  fitgirl: "discoverySearchFitgirl",
  download: "discoveryDownload",
};
const OPEN_MENU_ARIA: Record<DiscoveryLink, TranslationKey> = {
  store: "discoveryOpenStoreLabel",
  appnetica: "discoverySearchAppneticaLabel",
  fitgirl: "discoverySearchFitgirlLabel",
  download: "discoveryDownloadLabel",
};

/// The targets the Discovery open menu offers for a game: its store page when
/// it has one, then the searches, and the FitGirl repack download instead of
/// the FitGirl search when the catalog carries a magnet for it.
function openMenuTargets(game: { hasStorePage: boolean; hasMagnet?: boolean } | undefined): DiscoveryLink[] {
  if (!game) return [];
  const browser: DiscoveryLink[] = game.hasStorePage ? ["store", "appnetica"] : ["appnetica"];
  return [...browser, game.hasMagnet ? "download" : "fitgirl"];
}

const ADD_ACCENT = "#F0B429";
const SOURCE_ICONS: Record<GameSource, string> = {
  steam: steamSourceIcon,
  epic: epicGamesSourceIcon,
  gog: gogSourceIcon,
  custom: executableSourceIcon,
};

const SOURCE_LABELS: Record<GameSource, TranslationKey> = {
  steam: "sourceSteam",
  epic: "sourceEpicGames",
  gog: "sourceGog",
  custom: "sourceCustom",
};

type Picker = {
  gameId: string;
  loading: boolean;
  candidates: ArtCandidate[];
  index: number;
  note: string | null;
  keyConfigured: boolean;
  error: string | null;
};

type ControllerInfo = {
  index: number;
  id: string;
  name: string;
  mapping: string;
};

type ReorderPhase = "raising" | "held" | "dropping";

function controllerInfo(pad: Gamepad, language: Language): ControllerInfo {
  return {
    index: pad.index,
    id: pad.id,
    name: pad.id.trim() || translate(language, "unknownController"),
    mapping: pad.mapping === "standard" ? translate(language, "standard") : pad.mapping || translate(language, "unspecified"),
  };
}

function GamepadButtonHint({ index, scheme }: { index: number; scheme: ControllerScheme }) {
  const color = faceButtonColor(index, scheme);
  return (
    <kbd
      role="img"
      className={color ? "gamepad-button-hint has-color" : "gamepad-button-hint"}
      aria-label={gamepadButtonName(index, scheme)}
      style={color ? { "--button-color": color } as CSSProperties : undefined}
    >
      {gamepadButtonLabel(index, scheme)}
    </kbd>
  );
}

function messageFor(error: unknown, preferredLanguage?: Language): string {
  const message = error instanceof Error ? error.message : String(error);
  const language =
    preferredLanguage ??
    (typeof document !== "undefined" && document.documentElement.lang === "vi" ? "vi" : "en");
  return localizedError(language, message);
}

function localizedCredit(credit: string, language: Language): string {
  const author = /^Art by (.+) · SteamGridDB$/.exec(credit)?.[1];
  return author ? translate(language, "artBy", { author }) : credit;
}

function Clock({ language }: { language: Language }) {
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 15000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <time dateTime={now.toISOString()} className="clock">
      {now.toLocaleTimeString(language === "vi" ? "vi-VN" : "en-US", { hour: "numeric", minute: "2-digit" })}
    </time>
  );
}

function ArtworkBackdrop({ src }: { src: string | null }) {
  return (
    <div className="artwork-backdrop" aria-hidden="true">
      {src && <img className="backdrop-image" src={src} alt="" />}
      {src && <div className="backdrop-scrim" />}
    </div>
  );
}

export default function App() {
  const desktop = isDesktop();
  const [games, setGames] = useState<Game[]>([]);
  const [index, setIndex] = useState(0);
  const [reorderState, setReorderState] = useState<ReorderState | null>(null);
  const [reorderPhase, setReorderPhase] = useState<ReorderPhase | null>(null);
  const [reorderTop, setReorderTop] = useState(0);
  const [reorderLiftDistance, setReorderLiftDistance] = useState(0);
  const [reorderAnnouncement, setReorderAnnouncement] = useState("");
  const [cardTransition, setCardTransition] = useState<{
    from: number;
    to: number;
    direction: "next" | "previous";
  } | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [screen, setScreen] = useState<"shelf" | "settings" | "downloads">("shelf");
  const [downloads, setDownloads] = useState<DownloadJob[]>([]);
  const [downloadsFocus, setDownloadsFocus] = useState(0);
  const downloadsFocusRef = useRef(0);
  const downloadsJobsRef = useRef<DownloadJob[]>([]);
  const downloadsPreviousFocusRef = useRef<HTMLElement | null>(null);
  const downloadsButtonRef = useRef<HTMLButtonElement>(null);
  /// openLink (declared earlier) reaches openDownloads through this ref.
  const openDownloadsRef = useRef<() => void>(() => {});
  /// Settings remembers whether it was opened over the Downloads screen, so
  /// closing it returns there instead of the shelf.
  const settingsReturnRef = useRef<"shelf" | "downloads">("shelf");
  const [downloadsSupported, setDownloadsSupported] = useState(false);
  const downloadsSupportedRef = useRef(false);
  const [theme, setTheme] = useState<ThemeName>("night");
  const [language, setLanguage] = useState<Language>("en");
  const [controllerScheme, setControllerScheme] = useState<ControllerScheme>("playstation");
  const [audioPreferences, setAudioPreferences] = useState<AudioPreferences>(readAudioPreferences);
  const [hideCoverLabels, setHideCoverLabels] = useState(false);
  const [keepDisplayAwake, setKeepDisplayAwake] = useState(false);
  const [alwaysAnimate, setAlwaysAnimate] = useState(false);
  const [padMouse, setPadMouse] = useState(false);
  const [padMouseSupported, setPadMouseSupported] = useState(false);
  const [discoverySupported, setDiscoverySupported] = useState(false);
  const [mode, setMode] = useState<AppMode>("local");
  const modeRef = useRef<AppMode>("local");
  const [keepDisplayAwakeSupported, setKeepDisplayAwakeSupported] = useState(false);
  const [homeButton, setHomeButton] = useState<HomeButtonStatus | null>(null);
  const [settingsRow, setSettingsRow] = useState(0);
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [updateConfirming, setUpdateConfirming] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const settingsTabRef = useRef<SettingsTab>("general");
  const [sgdbConfigured, setSgdbConfigured] = useState(false);
  const [saveSync, setSaveSync] = useState<SaveSyncStatus | null>(null);
  const [saveSyncBusy, setSaveSyncBusy] = useState(false);
  const [saveSyncDialog, setSaveSyncDialog] = useState<{ gameId: string; outcome: SyncOutcome | null } | null>(null);
  const saveSyncOpenRef = useRef(false);
  const saveSyncInputRef = useRef<((input: SaveSyncInput) => void) | null>(null);
  const saveSyncRef = useRef<SaveSyncStatus | null>(null);
  saveSyncRef.current = saveSync;
  const [fileBrowser, setFileBrowser] = useState<{
    request: FileBrowserRequest;
    resolve: (path: string | null) => void;
  } | null>(null);
  const fileBrowserRef = useRef(fileBrowser);
  fileBrowserRef.current = fileBrowser;
  const fileBrowserOpenRef = useRef(false);
  const fileBrowserInputRef = useRef<((input: FileBrowserInput) => void) | null>(null);
  fileBrowserOpenRef.current = fileBrowser !== null;

  useEffect(() => {
    // Every path request in the app goes through the in-app browser, which a gamepad can drive.
    if (!isDesktop()) return;
    registerFileBrowser(
      (request) =>
        new Promise<string | null>((resolve) => {
          if (fileBrowserOpenRef.current) {
            resolve(null);
            return;
          }
          fileBrowserOpenRef.current = true;
          setFileBrowser({ request, resolve });
        }),
    );
    return () => registerFileBrowser(null);
  }, []);

  const finishFileBrowser = useCallback((path: string | null) => {
    const current = fileBrowserRef.current;
    fileBrowserOpenRef.current = false;
    setFileBrowser(null);
    current?.resolve(path);
  }, []);
  saveSyncOpenRef.current = saveSyncDialog !== null;
  const [art, setArt] = useState<Record<string, string>>({});
  const [picker, setPicker] = useState<Picker | null>(null);
  const [customGameCandidates, setCustomGameCandidates] = useState<GameDraft[] | null>(null);
  const [controllerConnected, setControllerConnected] = useState(false);
  const [controllers, setControllers] = useState<ControllerInfo[]>([]);
  const [nativeControllers, setNativeControllers] = useState<NativeControllerDetails[]>([]);
  const [controllerDetailsOpen, setControllerDetailsOpen] = useState(false);
  const controllerDetailsRef = useRef(false);
  const controllerButtonRef = useRef<HTMLButtonElement>(null);
  const controllerCloseRef = useRef<HTMLButtonElement>(null);
  const [exitOpen, setExitOpen] = useState(false);
  const [exitChoice, setExitChoice] = useState<ExitChoice>("cancel");
  const exitOpenRef = useRef(false);
  const exitChoiceRef = useRef<ExitChoice>("cancel");
  const cancelExitRef = useRef<HTMLButtonElement>(null);
  const trayExitRef = useRef<HTMLButtonElement>(null);
  const confirmExitRef = useRef<HTMLButtonElement>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  /// The Discovery open menu: the chosen option's index, or null when closed.
  const [openMenu, setOpenMenu] = useState<number | null>(null);
  const openMenuRef = useRef<number | null>(null);
  openMenuRef.current = openMenu;
  const openMenuButtonsRef = useRef<(HTMLButtonElement | null)[]>([]);
  const openMenuPreviousFocusRef = useRef<HTMLElement | null>(null);
  /// The shelf game menu: the chosen entry's index, or null when closed.
  const [shelfMenu, setShelfMenu] = useState<number | null>(null);
  const shelfMenuRef = useRef<number | null>(null);
  shelfMenuRef.current = shelfMenu;
  const shelfMenuEntriesRef = useRef<ShelfMenuEntry[]>([]);
  const shelfMenuButtonsRef = useRef<(HTMLButtonElement | null)[]>([]);
  const shelfMenuPreviousFocusRef = useRef<HTMLElement | null>(null);
  const [platformOs, setPlatformOs] = useState<string | null>(null);
  const [uninstallOpen, setUninstallOpen] = useState(false);
  const [uninstallPlan, setUninstallPlan] = useState<UninstallPlan | null>(null);
  const [uninstallError, setUninstallError] = useState<string | null>(null);
  const [uninstallBusy, setUninstallBusy] = useState(false);
  const [removeBusy, setRemoveBusy] = useState(false);
  const [removeConfirmOpen, setRemoveConfirmOpen] = useState(false);
  const [uninstallChoice, setUninstallChoice] = useState<GameManagementChoice>("cancel");
  const uninstallOpenRef = useRef(false);
  const removeConfirmOpenRef = useRef(false);
  const uninstallPlanRef = useRef<UninstallPlan | null>(null);
  const uninstallErrorRef = useRef<string | null>(null);
  const uninstallBusyRef = useRef(false);
  const uninstallChoiceRef = useRef<GameManagementChoice>("cancel");
  const uninstallGameIdRef = useRef<string | null>(null);
  const cancelUninstallRef = useRef<HTMLButtonElement>(null);
  const removeFromShelfRef = useRef<HTMLButtonElement>(null);
  const confirmUninstallRef = useRef<HTMLButtonElement>(null);
  const uninstallPreviousFocusRef = useRef<HTMLElement | null>(null);
  const shelfRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const heroTitleRef = useRef<HTMLHeadingElement>(null);
  const artChoiceRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const gamesRef = useRef(games);
  const indexRef = useRef(index);
  const reorderRef = useRef(reorderState);
  const reorderPhaseRef = useRef<ReorderPhase | null>(reorderPhase);
  const reorderDropCompleteRef = useRef<(() => void) | null>(null);
  const reorderSavingRef = useRef(false);
  const previousCardIndex = useRef(index);
  const cardTransitionTimer = useRef<number | null>(null);
  const toastTimer = useRef(0);
  const activateRef = useRef<() => void>(() => {});
  const screenRef = useRef(screen);
  const themeRef = useRef(theme);
  const languageRef = useRef(language);
  const controllerSchemeRef = useRef(controllerScheme);
  const audioPreferencesRef = useRef(audioPreferences);
  const gameTrackedRef = useRef<boolean | null>(null);
  const settingsButtonRef = useRef<HTMLButtonElement>(null);
  const settingsWasOpen = useRef(false);
  const rowRef = useRef(settingsRow);
  const keepDisplayAwakeSupportedRef = useRef(keepDisplayAwakeSupported);
  const homeButtonAvailableRef = useRef(false);
  const updateAvailableRef = useRef(false);
  const padMouseSupportedRef = useRef(false);
  const pickerRef = useRef<Picker | null>(picker);
  const customGameCandidatesRef = useRef<GameDraft[] | null>(customGameCandidates);
  const [ignoredOpen, setIgnoredOpen] = useState(false);
  const ignoredOpenRef = useRef(false);
  ignoredOpenRef.current = ignoredOpen;
  modeRef.current = mode;
  const discovery = useDiscovery(mode === "discovery", discoverySupported);
  const discoveryMoveRef = useRef(discovery.move);
  discoveryMoveRef.current = discovery.move;
  const discoverySupportedRef = useRef(false);
  discoverySupportedRef.current = discoverySupported;
  // Discovery's setup screen shows on first visit, and again on request (G / Y).
  const [setupReopened, setSetupReopened] = useState(false);
  const setupActive =
    mode === "discovery" && discoverySupported && discovery.data !== null && (!discovery.data.setupDone || setupReopened);
  useEffect(() => {
    if (mode !== "discovery") setSetupReopened(false);
  }, [mode]);
  const setupActiveRef = useRef(false);
  setupActiveRef.current = setupActive;
  const setupDoneRef = useRef(false);
  setupDoneRef.current = discovery.data?.setupDone ?? false;
  const setupUiRef = useRef({
    move: (_direction: Direction) => {},
    activate: () => {},
    leave: () => {},
    reopen: () => {},
  });
  setupUiRef.current = {
    move: (direction) => {
      const items = Array.from(document.querySelectorAll<HTMLElement>("#discovery-setup [data-setup-focus]"));
      if (items.length === 0) return;
      const current = items.indexOf(document.activeElement as HTMLElement);
      if (current < 0) {
        items[0].focus();
        return;
      }
      const next = nextByRect(
        items.map((item) => item.getBoundingClientRect()),
        current,
        direction,
      );
      if (next !== null) items[next].focus();
    },
    activate: () => {
      const items = Array.from(document.querySelectorAll<HTMLElement>("#discovery-setup [data-setup-focus]"));
      const active = items.find((item) => item === document.activeElement);
      if (active) active.click();
      else items[0]?.focus();
    },
    leave: () => {
      if (setupDoneRef.current) setSetupReopened(false);
      else switchMode("local");
    },
    reopen: () => {
      if (setupDoneRef.current) setSetupReopened(true);
    },
  };
  const [modeAnnouncement, setModeAnnouncement] = useState("");
  const requestedArt = useRef(new Set<string>());
  const scanPromise = useRef<Promise<number> | null>(null);
  const autoArtworkQueue = useRef<Promise<void>>(Promise.resolve());
  const autoArtworkSkipped = useRef(new Set<string>());
  gamesRef.current = games;
  indexRef.current = index;
  reorderRef.current = reorderState;
  reorderPhaseRef.current = reorderPhase;
  screenRef.current = screen;
  downloadsJobsRef.current = downloads;
  downloadsSupportedRef.current = downloadsSupported;
  themeRef.current = theme;
  languageRef.current = language;
  controllerSchemeRef.current = controllerScheme;
  audioPreferencesRef.current = audioPreferences;
  rowRef.current = settingsRow;
  keepDisplayAwakeSupportedRef.current = keepDisplayAwakeSupported;
  homeButtonAvailableRef.current = homeButton?.available ?? false;
  updateAvailableRef.current = update !== null;
  padMouseSupportedRef.current = padMouseSupported;
  pickerRef.current = picker;
  customGameCandidatesRef.current = customGameCandidates;
  uninstallPlanRef.current = uninstallPlan;
  uninstallErrorRef.current = uninstallError;

  const openControllerDetails = useCallback(() => {
    if (controllerDetailsRef.current || exitOpenRef.current || uninstallOpenRef.current || pickerRef.current) return;
    controllerDetailsRef.current = true;
    setControllerDetailsOpen(true);
  }, []);

  const closeControllerDetails = useCallback(() => {
    controllerDetailsRef.current = false;
    setControllerDetailsOpen(false);
    window.requestAnimationFrame(() => controllerButtonRef.current?.focus({ preventScroll: true }));
  }, []);

  useEffect(() => {
    if (controllerDetailsOpen) controllerCloseRef.current?.focus();
  }, [controllerDetailsOpen]);

  useEffect(() => {
    if (!controllerDetailsOpen) {
      setNativeControllers([]);
      return;
    }

    let active = true;
    const refresh = () => {
      void readControllerSystemDetails()
        .then((details) => {
          if (active) setNativeControllers(details);
        })
        .catch(() => {
          if (active) setNativeControllers([]);
        });
    };
    refresh();
    const timer = window.setInterval(refresh, 8000);

    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [controllerDetailsOpen]);

  const openExit = useCallback(() => {
    if (exitOpenRef.current || uninstallOpenRef.current) return;
    previousFocusRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    exitOpenRef.current = true;
    exitChoiceRef.current = "cancel";
    setExitChoice("cancel");
    setExitOpen(true);
  }, []);

  const cancelExit = useCallback(() => {
    exitOpenRef.current = false;
    setExitOpen(false);
  }, []);

  const chooseExit = useCallback((choice: ExitChoice) => {
    exitChoiceRef.current = choice;
    setExitChoice(choice);
    (choice === "cancel" ? cancelExitRef : choice === "tray" ? trayExitRef : confirmExitRef).current?.focus();
  }, []);

  /// Left/Right stop at the ends: Cancel and Quit do not wrap.
  const moveExit = useCallback(
    (delta: number) => {
      const index = EXIT_CHOICES.indexOf(exitChoiceRef.current);
      chooseExit(EXIT_CHOICES[Math.max(0, Math.min(EXIT_CHOICES.length - 1, index + delta))]);
    },
    [chooseExit],
  );

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  // Discovery: open the focused game in the default browser (store page or
  // search), or queue its FitGirl repack download and open the Downloads
  // screen. A job that already exists just re-opens the screen.
  const openLink = useCallback(
    (game: { id: string; title: string; hasStorePage: boolean } | undefined, target: DiscoveryLink) => {
      if (!game || (target === "store" && !game.hasStorePage)) return;
      if (target === "download") {
        if (downloadsJobsRef.current.some((job) => job.gameId === game.id)) {
          openDownloadsRef.current();
          return;
        }
        void startDownload(game.id, game.title)
          .then((status) => setDownloads(status.jobs))
          .catch((error: unknown) => showToast(messageFor(error)));
        openDownloadsRef.current();
        return;
      }
      openDiscoveryLink(game.id, target).catch((error) =>
        showToast(error instanceof Error ? error.message : String(error)),
      );
    },
    [showToast],
  );
  const openLinkRef = useRef<(target: DiscoveryLink) => void>(() => {});
  openLinkRef.current = (target) => openLink(discovery.games[discovery.index], target);

  // Discovery: A (or Enter) opens a menu of browser targets for the game.
  const openTargetsRef = useRef<DiscoveryLink[]>([]);
  openTargetsRef.current = openMenuTargets(discovery.games[discovery.index]);
  const openOpenMenu = useCallback(() => {
    if (openMenuRef.current === null && openTargetsRef.current.length > 0) {
      openMenuPreviousFocusRef.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
      openMenuRef.current = 0;
      setOpenMenu(0);
    }
  }, []);
  const closeOpenMenu = useCallback(() => {
    openMenuRef.current = null;
    setOpenMenu(null);
  }, []);
  const stepOpenMenu = useCallback((delta: number) => {
    const current = openMenuRef.current;
    if (current === null) return;
    const count = openTargetsRef.current.length;
    if (count === 0) return;
    const next = (((current + delta) % count) + count) % count;
    openMenuRef.current = next;
    setOpenMenu(next);
  }, []);
  const confirmOpenMenu = useCallback(
    (index?: number) => {
      const target = openTargetsRef.current[index ?? openMenuRef.current ?? 0];
      openMenuRef.current = null;
      setOpenMenu(null);
      if (target) openLinkRef.current(target);
    },
    [],
  );

  const t = useCallback(
    (key: TranslationKey, values?: Record<string, string | number>) =>
      translate(languageRef.current, key, values),
    [],
  );
  const setReorder = useCallback((next: ReorderState | null) => {
    reorderRef.current = next;
    setReorderState(next);
  }, []);
  const changeReorderPhase = useCallback((next: ReorderPhase | null) => {
    reorderPhaseRef.current = next;
    setReorderPhase(next);
  }, []);
  const dropReorder = useCallback((complete: () => void) => {
    if (!reorderRef.current || reorderPhaseRef.current === "dropping") return;
    reorderDropCompleteRef.current = complete;
    changeReorderPhase("dropping");
  }, [changeReorderPhase]);
  const confirmExit = useCallback(async () => {
    if (!isDesktop()) {
      cancelExit();
      showToast(t("exitDesktopOnly"));
      return;
    }
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().close();
    } catch (error: unknown) {
      cancelExit();
      showToast(messageFor(error));
    }
  }, [cancelExit, showToast]);
  const sendToTray = useCallback(async () => {
    if (!isDesktop()) {
      cancelExit();
      showToast(t("exitDesktopOnly"));
      return;
    }
    try {
      await minimizeToTray();
      cancelExit();
    } catch (error: unknown) {
      cancelExit();
      showToast(messageFor(error));
    }
  }, [cancelExit, showToast, t]);

  useEffect(() => {
    if (exitOpen) {
      cancelExitRef.current?.focus();
    } else if (previousFocusRef.current) {
      previousFocusRef.current.focus({ preventScroll: true });
      previousFocusRef.current = null;
    }
  }, [exitOpen]);

  // Keep DOM focus on the open menu's chosen button, so arrows and A/Enter
  // and the pointer all agree on the selection. Restore the shelf's focus
  // when the menu closes, like the exit dialog does.
  useEffect(() => {
    if (openMenu !== null) {
      openMenuButtonsRef.current[openMenu]?.focus();
    } else if (openMenuPreviousFocusRef.current) {
      openMenuPreviousFocusRef.current.focus({ preventScroll: true });
      openMenuPreviousFocusRef.current = null;
    }
  }, [openMenu]);

  const applyShelf = useCallback((nextGames: Game[], preferId?: string | null) => {
    gamesRef.current = nextGames;
    setGames(nextGames);
    setIndex((current) => {
      const target = preferId ?? nextGames[current]?.id;
      const found = target ? nextGames.findIndex((game) => game.id === target) : -1;
      if (found >= 0) return found;
      return 0;
    });
  }, []);

  const openSaveSync = useCallback((gameId?: string, outcome: SyncOutcome | null = null) => {
    if (
      saveSyncOpenRef.current ||
      controllerDetailsRef.current ||
      exitOpenRef.current ||
      uninstallOpenRef.current ||
      pickerRef.current ||
      reorderRef.current ||
      screenRef.current !== "shelf"
    ) {
      return;
    }
    const id = gameId ?? gamesRef.current[indexRef.current]?.id;
    if (!id || !gamesRef.current.some((game) => game.id === id)) return;
    if (!isDesktop()) {
      showToast(t("saveSyncOnlyDesktop"));
      return;
    }
    saveSyncOpenRef.current = true;
    setSaveSyncDialog({ gameId: id, outcome });
  }, [showToast, t]);

  const closeSaveSync = useCallback(() => {
    saveSyncOpenRef.current = false;
    setSaveSyncDialog(null);
  }, []);

  const changeSaveSyncSettings = useCallback(async (patch: Partial<SaveSyncSettings>) => {
    const current = saveSyncRef.current;
    if (!current || saveSyncBusy) return;
    setSaveSyncBusy(true);
    try {
      const next = await configureSaveSync({
        enabled: current.enabled,
        folder: current.folder,
        deviceName: current.deviceName,
        sizeCapMb: current.sizeCapMb,
        ...patch,
      });
      setSaveSync(next);
      // The save-location list is downloaded once, right after sync is turned on.
      if (patch.enabled && next.enabled && next.manifestGames === 0) {
        setSaveSync(await refreshSaveSyncManifest(false));
      }
      showToast(t("saveSyncSavedToast"));
    } catch (error: unknown) {
      showToast(messageFor(error));
    } finally {
      setSaveSyncBusy(false);
    }
  }, [saveSyncBusy, showToast, t]);

  const pickSyncFolder = useCallback(async () => {
    try {
      const folder = await pickSaveSyncFolder(t("saveSyncFolderTitle"));
      if (folder) await changeSaveSyncSettings({ folder });
    } catch (error: unknown) {
      showToast(messageFor(error));
    }
  }, [changeSaveSyncSettings, showToast, t]);

  const updateSaveSyncManifest = useCallback(async () => {
    if (saveSyncBusy) return;
    setSaveSyncBusy(true);
    try {
      setSaveSync(await refreshSaveSyncManifest(true));
      showToast(t("saveSyncManifestUpdated"));
    } catch (error: unknown) {
      showToast(messageFor(error));
    } finally {
      setSaveSyncBusy(false);
    }
  }, [saveSyncBusy, showToast, t]);

  const enableAllSaveSync = useCallback(async () => {
    if (saveSyncBusy) return;
    setSaveSyncBusy(true);
    try {
      setSaveSync(await enableAllSaveSyncGames());
      showToast(t("saveSyncEnabledAllToast"));
    } catch (error: unknown) {
      showToast(messageFor(error));
    } finally {
      setSaveSyncBusy(false);
    }
  }, [saveSyncBusy, showToast, t]);

  useEffect(() => {
    if (!isDesktop()) return;
    let active = true;
    const refresh = () => {
      void loadSaveSyncStatus()
        .then((status) => {
          if (active && status) setSaveSync(status);
        })
        .catch(() => {});
    };
    refresh();
    void retryPendingSaveSync().then(refresh).catch(() => {});
    const onFocus = () => {
      void retryPendingSaveSync().then(refresh).catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    let unlisten: (() => void) | null = null;
    void onSaveSyncResult((event) => {
      refresh();
      if (event.outcome.kind === "needsChoice") {
        // A decision is needed, so bring the choice to the screen instead of a toast.
        if (!saveSyncOpenRef.current) openSaveSync(event.gameId, event.outcome);
        return;
      }
      showToast(
        translate(languageRef.current, "saveSyncToast", {
          title: event.title,
          message: describeOutcome(languageRef.current, event.outcome, saveSyncRef.current?.sizeCapMb),
        }),
      );
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    });
    return () => {
      active = false;
      window.removeEventListener("focus", onFocus);
      unlisten?.();
    };
  }, [openSaveSync, showToast]);

  const saveSyncBadge = (gameId: string) => {
    const status = saveSync?.enabled
      ? saveSync.games.find((entry) => entry.id === gameId && entry.enabled)?.lastStatus
      : null;
    if (!status) return null;
    const labels: Record<string, TranslationKey> = {
      synced: "saveSyncBadgeSynced",
      conflict: "saveSyncBadgeConflict",
      "needs-choice": "saveSyncBadgeChoose",
      offline: "saveSyncBadgeOffline",
      "too-large": "saveSyncBadgeTooLarge",
      "needs-location": "saveSyncBadgeLocation",
      unsupported: "saveSyncBadgeUnsupported",
    };
    const label = labels[status];
    if (!label) return null;
    return <span className={`card-sync is-${status}`}>{t(label)}</span>;
  };

  const closeUninstall = useCallback(() => {
    if (uninstallBusyRef.current) return;
    uninstallOpenRef.current = false;
    uninstallGameIdRef.current = null;
    setUninstallOpen(false);
    window.requestAnimationFrame(() => {
      uninstallPreviousFocusRef.current?.focus({ preventScroll: true });
      uninstallPreviousFocusRef.current = null;
    });
  }, []);

  const openUninstall = useCallback(async () => {
    const game = gamesRef.current[indexRef.current];
    if (
      !game ||
      uninstallOpenRef.current ||
      exitOpenRef.current ||
      pickerRef.current ||
      controllerDetailsRef.current
    ) {
      return;
    }
    uninstallPreviousFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    uninstallOpenRef.current = true;
    uninstallGameIdRef.current = game.id;
    uninstallChoiceRef.current = "cancel";
    uninstallBusyRef.current = false;
    removeConfirmOpenRef.current = false;
    setRemoveConfirmOpen(false);
    setRemoveBusy(false);
    uninstallPlanRef.current = null;
    uninstallErrorRef.current = null;
    setUninstallChoice("cancel");
    setUninstallBusy(false);
    setUninstallPlan(null);
    setUninstallError(null);
    setUninstallOpen(true);

    try {
      const plan = await getUninstallPlan(game.id);
      if (uninstallGameIdRef.current !== game.id) return;
      uninstallPlanRef.current = plan;
      setUninstallPlan(plan);
    } catch (error: unknown) {
      if (uninstallGameIdRef.current !== game.id) return;
      const message = messageFor(error);
      uninstallErrorRef.current = message;
      setUninstallError(message);
    }
  }, []);

  const chooseUninstall = useCallback((choice: GameManagementChoice) => {
    if (uninstallBusyRef.current) return;
    uninstallChoiceRef.current = choice;
    setUninstallChoice(choice);
    const ref =
      choice === "cancel"
        ? cancelUninstallRef
        : choice === "remove"
          ? removeFromShelfRef
          : confirmUninstallRef;
    ref.current?.focus();
  }, []);

  const confirmUninstall = useCallback(async () => {
    const plan = uninstallPlanRef.current;
    if (!plan || uninstallBusyRef.current || uninstallErrorRef.current) return;
    uninstallBusyRef.current = true;
    setUninstallBusy(true);
    try {
      const outcome = await uninstallGame(plan.gameId);
      const removedIndex = gamesRef.current.findIndex((game) => game.id === plan.gameId);
      const nextId =
        gamesRef.current[removedIndex + 1]?.id ??
        gamesRef.current[removedIndex - 1]?.id ??
        null;
      applyShelf(outcome.shelf.games, nextId);
      requestedArt.current.delete(plan.gameId);
      autoArtworkSkipped.current.delete(plan.gameId);
      setArt((current) => {
        const next = { ...current };
        delete next[plan.gameId];
        return next;
      });
      uninstallOpenRef.current = false;
      uninstallGameIdRef.current = null;
      setUninstallOpen(false);
      showToast(t("uninstalledToast", { title: plan.title }));
    } catch (error: unknown) {
      const message = messageFor(error);
      uninstallErrorRef.current = message;
      setUninstallError(message);
    } finally {
      uninstallBusyRef.current = false;
      setUninstallBusy(false);
    }
  }, [applyShelf, showToast]);

  const confirmRemoveFromShelf = useCallback(async () => {
    const gameId = uninstallGameIdRef.current;
    const game = gamesRef.current.find((item) => item.id === gameId);
    if (!gameId || !game || uninstallBusyRef.current) return;
    uninstallBusyRef.current = true;
    setUninstallBusy(true);
    setRemoveBusy(true);
    try {
      const shelf = await removeGame(gameId);
      const removedIndex = gamesRef.current.findIndex((item) => item.id === gameId);
      const nextId =
        gamesRef.current[removedIndex + 1]?.id ??
        gamesRef.current[removedIndex - 1]?.id ??
        null;
      applyShelf(shelf.games, nextId);
      requestedArt.current.delete(gameId);
      autoArtworkSkipped.current.delete(gameId);
      setArt((current) => {
        const next = { ...current };
        delete next[gameId];
        return next;
      });
      uninstallOpenRef.current = false;
      removeConfirmOpenRef.current = false;
      uninstallGameIdRef.current = null;
      setUninstallOpen(false);
      setRemoveConfirmOpen(false);
      showToast(t("removedFromShelfToast", { title: game.title }));
    } catch (error: unknown) {
      const message = messageFor(error);
      uninstallErrorRef.current = message;
      setUninstallError(message);
    } finally {
      uninstallBusyRef.current = false;
      setUninstallBusy(false);
      setRemoveBusy(false);
    }
  }, [applyShelf, showToast]);

  useEffect(() => {
    if (uninstallOpen) cancelUninstallRef.current?.focus();
  }, [uninstallOpen]);

  const queueAutomaticArtwork = useCallback((ids: string[]) => {
    if (!desktop || ids.length === 0) return;
    autoArtworkQueue.current = autoArtworkQueue.current.then(async () => {
      let failed = false;
      for (const id of ids) {
        if (autoArtworkSkipped.current.has(id)) continue;
        try {
          const shelf = await autoArtwork(id);
          const updated = shelf?.games.find((game) => game.id === id);
          if (!updated?.artworkPath || autoArtworkSkipped.current.has(id)) continue;
          requestedArt.current.delete(id);
          setGames((current) =>
            current.map((game) =>
              game.id === id && !game.artworkPath
                ? { ...game, artworkPath: updated.artworkPath, artworkCredit: updated.artworkCredit }
                : game,
            ),
          );
        } catch {
          failed = true;
        }
      }
      if (failed) showToast(t("autoArtworkFailed"));
    });
  }, [desktop, showToast]);

  const scanLaunchers = useCallback(
    async (notifyWhenEmpty = true): Promise<number> => {
      if (!desktop) {
        if (notifyWhenEmpty) showToast(t("scanDesktopOnly"));
        return 0;
      }
      if (scanPromise.current) return scanPromise.current;

      const operation = (async () => {
        const discovered = await scanInstalledGames();
        const selectedId = gamesRef.current[indexRef.current]?.id;
        const freshShelf = await loadShelf();
        applyShelf(freshShelf.games, selectedId);
        const currentGames = freshShelf.games;
        const knownIds = new Set(currentGames.map((game) => game.id));
        const knownLinks = new Set(
          currentGames.filter((game) => game.exe).map((game) => game.exe.trim().toLowerCase()),
        );
        const additions = discovered.filter(
          (game) =>
            !knownIds.has(game.id) &&
            (!game.exe || !knownLinks.has(game.exe.trim().toLowerCase())),
        );

        if (additions.length === 0) {
          if (notifyWhenEmpty) showToast(t("noNewGames"));
          return 0;
        }

        const shelf = await saveShelf([...currentGames.map(toDraft), ...additions]);
        applyShelf(shelf.games, selectedId);
        queueAutomaticArtwork(additions.map((game) => game.id));
        showToast(
          additions.length === 1
            ? t("addedOneGame")
            : t("addedManyGames", { count: additions.length }),
        );
        return additions.length;
      })();

      scanPromise.current = operation;
      try {
        return await operation;
      } catch (error: unknown) {
        showToast(messageFor(error));
        return -1;
      } finally {
        scanPromise.current = null;
      }
    },
    [applyShelf, desktop, queueAutomaticArtwork, showToast],
  );

  const dismissCustomGamesReview = useCallback(() => {
    customGameCandidatesRef.current = null;
    setCustomGameCandidates(null);
  }, []);

  const confirmCustomGames = useCallback(
    async (selected: GameDraft[]): Promise<boolean> => {
      try {
        const freshShelf = await loadShelf();
        const knownIds = new Set(freshShelf.games.map((game) => game.id));
        const knownLinks = new Set(
          freshShelf.games
            .filter((game) => game.exe)
            .map((game) => game.exe.trim().toLowerCase()),
        );
        const additions = selected.filter(
          (game) =>
            !knownIds.has(game.id) &&
            (!game.exe || !knownLinks.has(game.exe.trim().toLowerCase())),
        );
        if (additions.length === 0) {
          dismissCustomGamesReview();
          showToast(t("customGamesNoLongerAvailable"));
          return true;
        }
        const shelf = await saveShelf([...freshShelf.games.map(toDraft), ...additions]);
        applyShelf(shelf.games, gamesRef.current[indexRef.current]?.id);
        queueAutomaticArtwork(additions.map((game) => game.id));
        showToast(
          additions.length === 1
            ? t("customGameAddedOne")
            : t("customGamesAddedMany", { count: additions.length }),
        );
        return true;
      } catch (error: unknown) {
        showToast(messageFor(error));
        return false;
      }
    },
    [applyShelf, dismissCustomGamesReview, queueAutomaticArtwork, showToast],
  );

  const ignoreCustomGameCandidates = useCallback(
    async (ignored: GameDraft[]): Promise<boolean> => {
      try {
        await ignoreCustomGames(ignored);
        const ids = new Set(ignored.map((game) => game.id));
        const remaining = (customGameCandidatesRef.current ?? []).filter((game) => !ids.has(game.id));
        showToast(t("customGamesIgnored", { count: ignored.length }));
        if (remaining.length === 0) {
          dismissCustomGamesReview();
        } else {
          customGameCandidatesRef.current = remaining;
          setCustomGameCandidates(remaining);
        }
        return true;
      } catch (error: unknown) {
        showToast(messageFor(error));
        return false;
      }
    },
    [dismissCustomGamesReview, showToast],
  );

  const reviewCustomGames = useCallback(async () => {
    if (!desktop) return;
    try {
      const candidates = await scanCustomGames();
      if (candidates.length > 0 && customGameCandidatesRef.current === null) {
        customGameCandidatesRef.current = candidates;
        setCustomGameCandidates(candidates);
      }
    } catch (error: unknown) {
      showToast(messageFor(error));
    }
  }, [desktop, showToast]);

  const moveCustomGamesFocus = useCallback((direction: -1 | 1) => {
    const controls = Array.from(
      document.querySelectorAll<HTMLElement>(
        ".custom-games-panel button:not(:disabled), .custom-games-panel input:not(:disabled)",
      ),
    );
    const current = controls.indexOf(document.activeElement as HTMLElement);
    controls[(current + direction + controls.length) % controls.length]?.focus();
  }, []);

  const closeIgnoredPrograms = useCallback(() => {
    ignoredOpenRef.current = false;
    setIgnoredOpen(false);
    requestAnimationFrame(() => document.getElementById("manage-ignored")?.focus());
  }, []);

  useEffect(() => {
    let cancelled = false;
    getPlatformInfo()
      .then((info) => {
        if (!cancelled) setPlatformOs(info.os);
        if (!cancelled) setKeepDisplayAwakeSupported(info.keepDisplayAwake);
        if (!cancelled) setPadMouseSupported(info.padMouse);
        if (!cancelled) setDiscoverySupported(info.discovery);
        if (!cancelled) setDownloadsSupported(info.downloads);
      })
      .catch(() => {
        if (!cancelled) setKeepDisplayAwakeSupported(false);
        if (!cancelled) setPadMouseSupported(false);
        if (!cancelled) setDiscoverySupported(false);
        if (!cancelled) setDownloadsSupported(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    loadShelf()
      .then((shelf) => {
        if (cancelled) return;
        gamesRef.current = shelf.games;
        setGames(shelf.games);
        setTheme(shelf.theme);
        setHideCoverLabels(shelf.hideCoverLabels);
        setKeepDisplayAwake(shelf.keepDisplayAwake);
        setAlwaysAnimate(shelf.alwaysAnimate);
        setPadMouse(shelf.padMouse);
        if (shelf.alwaysAnimate) document.documentElement.dataset.motion = "always";
        else delete document.documentElement.dataset.motion;
        setControllerScheme(shelf.controllerScheme);
        languageRef.current = shelf.language;
        setLanguage(shelf.language);
        const found = shelf.lastId ? shelf.games.findIndex((game) => game.id === shelf.lastId) : 0;
        setIndex(found >= 0 ? found : 0);
        setLoaded(true);
        void (async () => {
          await scanLaunchers(false);
          await reviewCustomGames();
        })();
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setLoaded(true);
        showToast(messageFor(error));
      });
    return () => {
      cancelled = true;
    };
  }, [reviewCustomGames, scanLaunchers, showToast]);

  useEffect(() => {
    void steamGridDbStatus()
      .then(setSgdbConfigured)
      .catch(() => {});
  }, []);

  useEffect(() => {
    let cancelled = false;
    const pending = games.filter(
      (game) => game.artworkPath && !art[game.id] && !requestedArt.current.has(game.id),
    );
    if (pending.length === 0) return;

    for (const game of pending) requestedArt.current.add(game.id);
    void Promise.all(
      pending.map(async (game) => [game.id, await artworkImage(game.id)] as const),
    )
      .then((results) => {
        if (cancelled) return;
        setArt((current) => {
          const next = { ...current };
          for (const [id, data] of results) {
            if (data) next[id] = data;
          }
          return next;
        });
      })
      .catch(() => {
        for (const game of pending) requestedArt.current.delete(game.id);
      });

    return () => {
      cancelled = true;
    };
  }, [games, art]);

  useEffect(() => {
    if (!loaded) return;
    const game = games[index];
    if (!game) return;
    const timer = window.setTimeout(() => {
      void rememberGame(game.id).catch(() => {});
    }, 350);
    return () => window.clearTimeout(timer);
  }, [games, index, loaded]);

  useEffect(() => {
    saveAudioPreferences(audioPreferences);
    syncBgm(theme, audioPreferences);
  }, [audioPreferences, theme]);

  useEffect(() => {
    const handleVisibility = () => {
      if (document.hidden) pauseThemeAudio();
      else syncBgm(themeRef.current, audioPreferencesRef.current);
    };
    document.addEventListener("visibilitychange", handleVisibility);
    return () => document.removeEventListener("visibilitychange", handleVisibility);
  }, []);

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    const unlistenLaunch = onGameLaunched(({ tracked }) => {
      if (disposed) return;
      pauseThemeAudio(true);
      gameTrackedRef.current = tracked;
    });
    const unlistenExit = onGameExited(() => {
      if (disposed) return;
      gameTrackedRef.current = null;
      resumeThemeAudio(themeRef.current, audioPreferencesRef.current);
    });
    let resumeTimer: number | null = null;
    const scheduleResume = () => {
      if (disposed || gameTrackedRef.current !== false) return;
      if (resumeTimer !== null) window.clearTimeout(resumeTimer);
      resumeTimer = window.setTimeout(() => {
        resumeTimer = null;
        if (disposed || gameTrackedRef.current !== false || document.hidden) return;
        gameTrackedRef.current = null;
        resumeThemeAudio(themeRef.current, audioPreferencesRef.current);
      }, 400);
    };
    window.addEventListener("focus", scheduleResume);
    document.addEventListener("visibilitychange", scheduleResume);
    return () => {
      disposed = true;
      window.removeEventListener("focus", scheduleResume);
      document.removeEventListener("visibilitychange", scheduleResume);
      if (resumeTimer !== null) window.clearTimeout(resumeTimer);
      void unlistenLaunch.then((unlisten) => unlisten());
      void unlistenExit.then((unlisten) => unlisten());
    };
  }, [desktop]);

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.lang = language === "vi" ? "vi" : "en";
  }, [theme, language]);

  useEffect(() => {
    if (screen === "settings") {
      settingsWasOpen.current = true;
      return;
    }
    if (settingsWasOpen.current) {
      settingsWasOpen.current = false;
      // Only steal focus back when landing on the shelf; the Downloads
      // screen focuses its own first card.
      if (screen === "shelf") settingsButtonRef.current?.focus({ preventScroll: true });
    }
  }, [screen]);

  // Downloads: keep the job list fresh from the backend's event, load the
  // persisted queue on start, and refresh the shelf when a job finishes
  // installing so the new game appears without a restart.
  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void onDownloadsState((status) => {
      if (disposed) return;
      const previous = downloadsJobsRef.current;
      setDownloads(status.jobs);
      const becameInstalled = status.jobs.some(
        (job) =>
          job.state === "installed" &&
          previous.some((old) => old.gameId === job.gameId && old.state !== "installed"),
      );
      if (becameInstalled) {
        void loadShelf()
          .then((shelf) => {
            if (disposed) return;
            applyShelf(shelf.games, gamesRef.current[indexRef.current]?.id);
          })
          .catch(() => {});
      }
    }).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    void getDownloadsStatus()
      .then((status) => {
        if (!disposed) setDownloads(status.jobs);
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [desktop, applyShelf]);

  useEffect(() => {
    if (!loaded || screen !== "shelf") {
      previousCardIndex.current = index;
      return;
    }
    const from = previousCardIndex.current;
    previousCardIndex.current = index;
    if (from === index) return;

    const itemCount = games.length + 1;
    const delta = index - from;
    const wrappedDelta =
      itemCount > 1 && Math.abs(delta) > itemCount / 2
        ? delta > 0
          ? delta - itemCount
          : delta + itemCount
        : delta;
    setCardTransition({
      from,
      to: index,
      direction: wrappedDelta > 0 ? "next" : "previous",
    });
    if (cardTransitionTimer.current !== null) {
      window.clearTimeout(cardTransitionTimer.current);
    }
    cardTransitionTimer.current = window.setTimeout(() => {
      setCardTransition(null);
      cardTransitionTimer.current = null;
    }, 760);
  }, [games.length, index, loaded, screen]);

  useEffect(
    () => () => {
      if (cardTransitionTimer.current !== null) {
        window.clearTimeout(cardTransitionTimer.current);
      }
    },
    [],
  );

  const modeSwitchAllowed = useCallback(
    () =>
      canSwitchMode({
        supported: discoverySupportedRef.current,
        screen: screenRef.current,
        dialogOpen:
          controllerDetailsRef.current ||
          exitOpenRef.current ||
          uninstallOpenRef.current ||
          saveSyncOpenRef.current ||
          ignoredOpenRef.current ||
          fileBrowserOpenRef.current ||
          pickerRef.current !== null ||
          openMenuRef.current !== null ||
          shelfMenuRef.current !== null ||
          customGameCandidatesRef.current !== null,
        reordering: reorderRef.current !== null,
      }),
    [],
  );

  const switchMode = useCallback(
    (next?: AppMode) => {
      if (!modeSwitchAllowed()) return;
      const target = next ?? otherMode(modeRef.current);
      if (target === modeRef.current) return;
      modeRef.current = target;
      setMode(target);
      setModeAnnouncement(
        translate(languageRef.current, "modeShowing", {
          mode: translate(languageRef.current, target === "local" ? "modeLocal" : "modeDiscovery"),
        }),
      );
    },
    [modeSwitchAllowed],
  );

  const openSettings = useCallback(() => {
    settingsReturnRef.current = screenRef.current === "downloads" ? "downloads" : "shelf";
    screenRef.current = "settings";
    rowRef.current = 0;
    setScreen("settings");
    setSettingsRow(0);
    settingsTabRef.current = "general";
    setSettingsTab("general");
    void steamGridDbStatus()
      .then(setSgdbConfigured)
      .catch(() => {});
    // Refreshed on every open: Steam may have started or stopped since.
    void getHomeButtonStatus()
      .then(setHomeButton)
      .catch(() => setHomeButton(null));
  }, []);

  const applyHomeTakeover = useCallback(
    (enabled: boolean) => {
      void setHomeTakeover(enabled)
        .then(setHomeButton)
        .catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  const closeSettings = useCallback(() => {
    const target = settingsReturnRef.current;
    settingsReturnRef.current = "shelf";
    screenRef.current = target;
    setScreen(target);
    setUpdateConfirming(false);
  }, []);

  const openDownloads = useCallback(() => {
    downloadsPreviousFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    downloadsFocusRef.current = 0;
    setDownloadsFocus(0);
    screenRef.current = "downloads";
    setScreen("downloads");
    void getDownloadsStatus()
      .then((status) => setDownloads(status.jobs))
      .catch(() => {});
  }, []);
  openDownloadsRef.current = openDownloads;

  const closeDownloads = useCallback(() => {
    screenRef.current = "shelf";
    setScreen("shelf");
    setRepick(null);
    const previous = downloadsPreviousFocusRef.current;
    downloadsPreviousFocusRef.current = null;
    requestAnimationFrame(() => {
      if (previous && previous.isConnected) previous.focus({ preventScroll: true });
      else downloadsButtonRef.current?.focus({ preventScroll: true });
    });
  }, []);

  /// Up/down steps between download cards, wrapping at both ends like the
  /// Settings rows. DOM focus follows the index.
  const moveDownloadsCard = useCallback((delta: number) => {
    const cards = Array.from(
      document.querySelectorAll<HTMLElement>(".downloads-screen .download-card"),
    );
    if (cards.length === 0) return;
    const current = cards.indexOf(document.activeElement as HTMLElement);
    const next =
      ((((current < 0 ? downloadsFocusRef.current : current) + delta) % cards.length) + cards.length) %
      cards.length;
    downloadsFocusRef.current = next;
    setDownloadsFocus(next);
    cards[next]?.focus({ preventScroll: true });
  }, []);

  /// Left/right steps between the controls inside the focused download card,
  /// the same pattern Settings uses for a row's buttons.
  const moveDownloadsControl = useCallback((delta: number) => {
    const cards = Array.from(
      document.querySelectorAll<HTMLElement>(".downloads-screen .download-card"),
    );
    const card =
      (document.activeElement as HTMLElement | null)?.closest<HTMLElement>(".download-card") ??
      cards[downloadsFocusRef.current];
    if (!card) return;
    const controls = Array.from(card.querySelectorAll<HTMLElement>("button:not(:disabled)"));
    if (controls.length === 0) return;
    const index = controls.indexOf(document.activeElement as HTMLElement);
    controls[(Math.max(0, index) + delta + controls.length) % controls.length]?.focus();
  }, []);

  /// A and Enter press the focused control; on a card itself they press its
  /// first action, or focus the card when it has none.
  const activateDownloads = useCallback(() => {
    const active = document.activeElement;
    if (active instanceof HTMLButtonElement && active.closest(".download-card") && !active.disabled) {
      active.click();
      return;
    }
    const cards = Array.from(
      document.querySelectorAll<HTMLElement>(".downloads-screen .download-card"),
    );
    const card = cards[downloadsFocusRef.current];
    if (!card) return;
    const first = card.querySelector<HTMLElement>("button:not(:disabled)");
    if (first) first.click();
    else card.focus({ preventScroll: true });
  }, []);

  /// The inline exe re-pick for one installed job, owned here so the screen
  /// stays presentational. `null` closes it.
  const [repick, setRepick] = useState<DownloadsRepick | null>(null);
  const repickRef = useRef<DownloadsRepick | null>(null);
  repickRef.current = repick;

  const toggleRepick = useCallback(
    (job: DownloadJob) => {
      const current = repickRef.current;
      if (current !== null && current.gameId === job.gameId) {
        setRepick(null);
        return;
      }
      setRepick({ gameId: job.gameId, current: job.installedExe, choices: null });
      void getDownloadExeChoices(job.gameId)
        .then((choices) =>
          setRepick((live) =>
            live !== null && live.gameId === job.gameId ? { ...live, choices } : live,
          ),
        )
        .catch((error: unknown) => {
          showToast(messageFor(error));
          setRepick(null);
        });
    },
    [showToast],
  );

  const selectRepickExe = useCallback(
    (jobId: string, exe: string) => {
      void repickDownloadExe(jobId, exe)
        .then((status) => {
          setDownloads(status.jobs);
          setRepick(null);
        })
        .catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  /// One job action: run the wrapper, refresh the queue, toast on failure.
  const runDownloadAction = useCallback(
    (action: (jobId: string) => Promise<DownloadsStatus>, jobId: string) => {
      void action(jobId)
        .then((status) => setDownloads(status.jobs))
        .catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  const removeJobFiles = useCallback(
    (jobId: string) => {
      void removeDownloadFiles(jobId)
        .then(() => getDownloadsStatus())
        .then((status) => setDownloads(status.jobs))
        .catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  /// The fallback for a dead or stuck magnet: the FitGirl search page.
  const searchJobOnFitgirl = useCallback(
    (jobId: string) => {
      openDiscoveryLink(jobId, "fitgirl").catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  const openJobFolder = useCallback(
    (jobId: string) => {
      void openDownloadFolder(jobId).catch((error: unknown) => showToast(messageFor(error)));
    },
    [showToast],
  );

  const applyTheme = useCallback(
    (next: ThemeName) => {
      themeRef.current = next;
      setTheme(next);
      void saveTheme(next).catch((error: unknown) => {
        showToast(messageFor(error));
      });
    },
    [showToast],
  );

  const applyHideCoverLabels = useCallback(
    (hide: boolean) => {
      setHideCoverLabels(hide);
      void saveHideCoverLabels(hide).catch((error: unknown) => {
        setHideCoverLabels(!hide);
        showToast(messageFor(error));
      });
    },
    [showToast],
  );

  const applyKeepDisplayAwake = useCallback(
    (keep: boolean) => {
      setKeepDisplayAwake(keep);
      void saveKeepDisplayAwake(keep).catch((error: unknown) => {
        setKeepDisplayAwake(!keep);
        showToast(messageFor(error));
      });
    },
    [showToast],
  );

  const applyPadMouse = useCallback(
    (enabled: boolean) => {
      setPadMouse(enabled);
      void savePadMouse(enabled).catch((error: unknown) => {
        setPadMouse(!enabled);
        showToast(messageFor(error));
      });
    },
    [showToast],
  );

  const applyAlwaysAnimate = useCallback(
    (always: boolean) => {
      const previous = alwaysAnimate;
      setAlwaysAnimate(always);
      if (always) document.documentElement.dataset.motion = "always";
      else delete document.documentElement.dataset.motion;
      void saveAlwaysAnimate(always).catch((error: unknown) => {
        setAlwaysAnimate(previous);
        if (previous) document.documentElement.dataset.motion = "always";
        else delete document.documentElement.dataset.motion;
        showToast(messageFor(error));
      });
    },
    [alwaysAnimate, showToast],
  );

  const applyControllerScheme = useCallback(
    (next: ControllerScheme) => {
      const previous = controllerSchemeRef.current;
      controllerSchemeRef.current = next;
      setControllerScheme(next);
      void saveControllerScheme(next).catch((error: unknown) => {
        controllerSchemeRef.current = previous;
        setControllerScheme(previous);
        showToast(messageFor(error));
      });
    },
    [showToast],
  );

  const applyLanguage = useCallback(
    (next: Language) => {
      const previous = languageRef.current;
      languageRef.current = next;
      setLanguage(next);
      void saveLanguage(next).catch((error: unknown) => {
        languageRef.current = previous;
        setLanguage(previous);
        showToast(messageFor(error, previous));
      });
    },
    [showToast],
  );

  const applyAudioPreferences = useCallback((update: (current: AudioPreferences) => AudioPreferences) => {
    setAudioPreferences((current) => {
      const next = update(current);
      audioPreferencesRef.current = next;
      return next;
    });
  }, []);

  const toggleBgm = useCallback(() => {
    const enabled = !audioPreferencesRef.current.bgmEnabled;
    applyAudioPreferences((current) => ({ ...current, bgmEnabled: enabled }));
    showToast(t(enabled ? "bgmEnabledToast" : "bgmMutedToast"));
  }, [applyAudioPreferences, showToast, t]);

  const nudgeTheme = useCallback(
    (delta: number) => {
      const order: ThemeName[] = ["night", "skeu", "famicom"];
      const current = order.indexOf(themeRef.current);
      const next = order[(current + delta + order.length) % order.length] ?? "night";
      document.getElementById(`theme-${next}`)?.focus({ preventScroll: true });
      applyTheme(next);
    },
    [applyTheme],
  );

  const nudgeLanguage = useCallback(
    () => {
      const next: Language = languageRef.current === "en" ? "vi" : "en";
      document.getElementById(`language-${next}`)?.focus({ preventScroll: true });
      applyLanguage(next);
    },
    [applyLanguage],
  );

  const nudgeControllerScheme = useCallback(
    (delta: number) => {
      const order: ControllerScheme[] = ["playstation", "xbox", "nintendo"];
      const current = order.indexOf(controllerSchemeRef.current);
      const next = order[(current + delta + order.length) % order.length] ?? "playstation";
      document.getElementById(`controller-scheme-${next}`)?.focus({ preventScroll: true });
      applyControllerScheme(next);
    },
    [applyControllerScheme],
  );

  const focusSettingsRow = useCallback((row: number) => {
    rowRef.current = row;
    setSettingsRow(row);
    const target =
      row === 0
        ? `theme-${themeRef.current}`
        : row === 1
          ? `language-${languageRef.current}`
          : row === 2
            ? `controller-scheme-${controllerSchemeRef.current}`
            : row === 3
              ? "sgdb-key"
              : row === 4
                ? "hide-cover-labels"
                : row === 5
                  ? "audio-bgm-toggle"
                  : row === 6
                    ? "audio-sfx-toggle"
                    : row === 7
                      ? document.querySelector<HTMLElement>("[id^='bgm-track-']")?.id ?? "settings-done"
                      : row === 8
                        ? "scan-launchers"
                        : row === 9
                          ? "always-animate"
                          : row === 10
                            ? "keep-display-awake"
                            : row === 12
                              ? "manage-ignored"
                              : row === 22
                                ? "pad-mouse"
                                : row === 23
                                  ? "open-downloads"
                                  : SAVE_SYNC_ROW_IDS[row] ?? "settings-done";
    document.getElementById(target)?.focus();
  }, []);

  const openRemoveConfirmation = useCallback(() => {
    if (uninstallBusyRef.current) return;
    removeConfirmOpenRef.current = true;
    setRemoveConfirmOpen(true);
    uninstallChoiceRef.current = "cancel";
    setUninstallChoice("cancel");
    cancelUninstallRef.current?.focus();
  }, []);

  const cancelRemoveConfirmation = useCallback(() => {
    removeConfirmOpenRef.current = false;
    setRemoveConfirmOpen(false);
    uninstallChoiceRef.current = "cancel";
    setUninstallChoice("cancel");
    cancelUninstallRef.current?.focus();
  }, []);

  const selectSettingsTab = useCallback((tab: SettingsTab) => {
    settingsTabRef.current = tab;
    setSettingsTab(tab);
    const row = SETTINGS_TABS.find((item) => item.id === tab)!.rows[0];
    rowRef.current = row;
    setSettingsRow(row);
    requestAnimationFrame(() => focusSettingsRow(row));
  }, [focusSettingsRow]);

  const stepSettingsTab = useCallback((delta: number) => {
    selectSettingsTab(moveSettingsTab(settingsTabRef.current, delta));
  }, [selectSettingsTab]);

  const moveSettingsFocus = useCallback((delta: number) => {
    focusSettingsRow(
      moveSettingsRow(
        settingsTabRef.current,
        rowRef.current,
        delta,
        keepDisplayAwakeSupportedRef.current,
        homeButtonAvailableRef.current,
        saveSyncRef.current?.enabled ? [] : DEPENDENT_SAVE_SYNC_ROWS,
        updateAvailableRef.current,
        padMouseSupportedRef.current,
        downloadsSupportedRef.current,
      ),
    );
  }, [focusSettingsRow]);

  const moveSettingsControl = useCallback((delta: number) => {
    const active = document.activeElement as HTMLElement | null;
    const section = active?.closest(".setting");
    if (!section) return;
    const controls = Array.from(section.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled)"));
    if (controls.length < 2) return;
    const index = controls.indexOf(active!);
    controls[(Math.max(0, index) + delta + controls.length) % controls.length]?.focus();
  }, []);

  const updateErrorText = (error: unknown): string => {
    if (error === "update:game-running") return t("updateBlockedByGame");
    if (error === "update:none") return t("updateNeedsCheck");
    return messageFor(error);
  };

  const runUpdateAction = async () => {
    const phase = update?.phase;
    if (!phase) return;
    if (phase.kind === "available") {
      if (!updateConfirming) {
        setUpdateConfirming(true);
        return;
      }
      setUpdateConfirming(false);
      try {
        await startUpdateInstall();
      } catch (error: unknown) {
        showToast(updateErrorText(error));
      }
      return;
    }
    if (phase.kind === "checking" || phase.kind === "downloading" || phase.kind === "installing") return;
    try {
      setUpdate(await checkForUpdates());
    } catch (error: unknown) {
      showToast(updateErrorText(error));
    }
  };

  const cancelUpdateAction = async () => {
    setUpdateConfirming(false);
    if (update?.phase.kind !== "downloading") return;
    try {
      await cancelUpdateDownload();
    } catch (error: unknown) {
      showToast(updateErrorText(error));
    }
  };

  const setUpdateLaunchCheck = async (enabled: boolean) => {
    setUpdate((current) => (current ? { ...current, checkOnLaunch: enabled } : current));
    try {
      await saveUpdateCheckOnLaunch(enabled);
    } catch (error: unknown) {
      showToast(messageFor(error));
      const fresh = await getUpdateStatus().catch(() => null);
      if (fresh) setUpdate(fresh);
    }
  };

  // A and Enter press the focused Updates control, or the main action when none has focus.
  const activateUpdateRow = () => {
    const active = document.activeElement;
    if (active instanceof HTMLButtonElement && active.closest(".setting-update") && !active.disabled) active.click();
    else document.getElementById("update-action")?.click();
  };

  // B and Escape back out of a pending install or download before they close Settings.
  const cancelOrCloseSettings = () => {
    const cancel = document.getElementById("update-cancel");
    if (rowRef.current === 21 && cancel) cancel.click();
    else closeSettings();
  };

  const saveKey = useCallback(
    async (key: string): Promise<boolean> => {
      try {
        const configured = await saveSteamGridDbKey(key);
        setSgdbConfigured(configured);
        showToast(configured ? t("keySaved") : t("keyRemoved"));
        return configured;
      } catch (error: unknown) {
        showToast(messageFor(error));
        return false;
      }
    },
    [showToast],
  );

  const clearKey = useCallback(async (): Promise<boolean> => {
    try {
      const configured = await saveSteamGridDbKey(null);
      setSgdbConfigured(configured);
      showToast(t("keyRemoved"));
      return configured;
    } catch (error: unknown) {
      showToast(messageFor(error));
      return false;
    }
  }, [showToast]);

  const selectIndex = useCallback((next: number) => {
    if (next === indexRef.current) return;
    playSwitchSfx(themeRef.current, audioPreferencesRef.current);
    indexRef.current = next;
    setIndex(next);
  }, []);

  const move = useCallback((delta: number) => {
    const last = gamesRef.current.length;
    let next = indexRef.current + delta;
    if (next < 0) next = last;
    else if (next > last) next = 0;
    selectIndex(next);
  }, [selectIndex]);

  const persist = useCallback(
    async (drafts: ReturnType<typeof toDraft>[], preferId: string) => {
      const shelf = await saveShelf(drafts);
      applyShelf(shelf.games, preferId);
    },
    [applyShelf],
  );

  const startReorder = useCallback(() => {
    const currentGames = gamesRef.current;
    const next = beginReorder(currentGames, indexRef.current);
    if (!next) return;
    const title = heroTitleRef.current;
    const selectedCard = trackRef.current?.querySelector<HTMLElement>("[data-active='true']");
    if (title && selectedCard) {
      setReorderLiftDistance(Math.max(0, selectedCard.getBoundingClientRect().top - title.getBoundingClientRect().top));
    }
    changeReorderPhase("raising");
    setReorder(next);
    setReorderAnnouncement(t("reorderStarted", { title: currentGames[indexRef.current].title }));
  }, [changeReorderPhase, setReorder, t]);

  const shiftReorder = useCallback((delta: -1 | 1) => {
    const current = reorderRef.current;
    if (!current || reorderPhaseRef.current === "dropping") return;
    const next = moveDropSlot(current, delta, gamesRef.current.length);
    setReorder(next);
    setReorderAnnouncement(t("reorderPosition", {
      position: next.dropSlot + 1,
      count: gamesRef.current.length,
    }));
  }, [setReorder, t]);

  const cancelReorder = useCallback(() => {
    if (!reorderRef.current) return;
    setReorderAnnouncement(t("reorderCancelled"));
    dropReorder(() => {
      setReorder(null);
      changeReorderPhase(null);
    });
  }, [changeReorderPhase, dropReorder, setReorder, t]);

  const commitReorder = useCallback(async () => {
    const current = reorderRef.current;
    if (!current || reorderSavingRef.current || reorderPhaseRef.current === "dropping") return;
    const reordered = insertGameAt(gamesRef.current, current.originalIndex, current.dropSlot);
    if (reordered.every((game, gameIndex) => game.id === gamesRef.current[gameIndex]?.id)) {
      setReorderAnnouncement(t("reorderUnchanged"));
      dropReorder(() => {
        setReorder(null);
        changeReorderPhase(null);
      });
      return;
    }
    reorderSavingRef.current = true;
    setReorderAnnouncement(t("reorderSaving"));
    try {
      const shelf = await saveShelf(reordered.map(toDraft));
      dropReorder(() => {
        applyShelf(shelf.games, current.gameId);
        setReorder(null);
        changeReorderPhase(null);
        setReorderAnnouncement(t("reorderSaved"));
      });
    } catch (error: unknown) {
      showToast(messageFor(error));
      setReorderAnnouncement(t("reorderSaveFailed"));
      dropReorder(() => {
        setReorder(null);
        changeReorderPhase(null);
      });
    } finally {
      reorderSavingRef.current = false;
    }
  }, [applyShelf, changeReorderPhase, dropReorder, setReorder, showToast, t]);

  const activate = useCallback(async () => {
    const currentGames = gamesRef.current;
    const currentIndex = indexRef.current;
    const game = currentGames[currentIndex];

    if (!game) {
      if (!desktop) {
        const added = {
          id: crypto.randomUUID(),
          title: t("newGame"),
          developer: "",
          blurb: "",
          exe: "",
          accent: "#C6B49A",
        };
        try {
          await persist([...currentGames.map(toDraft), added], added.id);
        } catch (error: unknown) {
          showToast(messageFor(error));
        }
        return;
      }
      try {
        const path = await pickProgram();
        if (!path) return;
        const added = draftFromPath(path, currentGames.length);
        await persist([...currentGames.map(toDraft), added], added.id);
        queueAutomaticArtwork([added.id]);
      } catch (error: unknown) {
        showToast(messageFor(error));
      }
      return;
    }

    if (!desktop) {
      showToast(t("previewLinkLaunch"));
      return;
    }

    if (!game.ready) {
      try {
        const path = await pickProgram();
        if (!path) return;
        const drafts = currentGames.map(toDraft).map((draft) => (draft.id === game.id ? { ...draft, exe: path } : draft));
        await persist(drafts, game.id);
      } catch (error: unknown) {
        showToast(messageFor(error));
      }
      return;
    }

    setStarting(true);
    try {
      await launchGame(game.id);
    } catch (error: unknown) {
      showToast(messageFor(error));
    } finally {
      setStarting(false);
    }
  }, [desktop, persist, queueAutomaticArtwork, showToast]);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    let unlisten: (() => void) | null = null;
    void getUpdateStatus()
      .then((status) => {
        if (active) setUpdate(status);
      })
      .catch(() => {});
    void onUpdateState((status) => {
      if (!active) return;
      setUpdate(status);
      if (status.phase.kind === "available" && screenRef.current === "shelf") {
        showToast(t("updateAvailableToast", { version: status.phase.version }));
      }
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [desktop, showToast, t]);

  useEffect(() => {
    activateRef.current = () => {
      void activate();
    };
  }, [activate]);

  // The shelf's game menu: Play, Move, Remove from G-Spot, Uninstall. Each
  // entry only calls the handler the old dedicated shortcut used.
  const shelfMenuGame = games[index];
  const shelfMenuEntries: ShelfMenuEntry[] = shelfMenuGame
    ? [
        ...(shelfMenuGame.ready ? (["play"] as const) : []),
        "move" as const,
        "remove" as const,
        ...(platformOs === "windows" || (platformOs === "linux" && shelfMenuGame.source === "steam")
          ? (["uninstall"] as const)
          : []),
      ]
    : [];
  shelfMenuEntriesRef.current = shelfMenuEntries;

  const openShelfMenu = useCallback(() => {
    if (
      shelfMenuRef.current !== null ||
      modeRef.current !== "local" ||
      screenRef.current !== "shelf" ||
      !gamesRef.current[indexRef.current] ||
      shelfMenuEntriesRef.current.length === 0 ||
      controllerDetailsRef.current ||
      exitOpenRef.current ||
      uninstallOpenRef.current ||
      saveSyncOpenRef.current ||
      ignoredOpenRef.current ||
      fileBrowserOpenRef.current ||
      pickerRef.current !== null ||
      reorderRef.current !== null ||
      customGameCandidatesRef.current !== null
    ) {
      return;
    }
    shelfMenuPreviousFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    shelfMenuRef.current = 0;
    setShelfMenu(0);
  }, []);

  const closeShelfMenu = useCallback(() => {
    shelfMenuRef.current = null;
    setShelfMenu(null);
    shelfMenuPreviousFocusRef.current?.focus({ preventScroll: true });
    shelfMenuPreviousFocusRef.current = null;
  }, []);

  /// Left/Right and Up/Down stop at the ends: the menu does not wrap.
  const stepShelfMenu = useCallback((delta: number) => {
    const current = shelfMenuRef.current;
    const count = shelfMenuEntriesRef.current.length;
    if (current === null || count === 0) return;
    const next = Math.max(0, Math.min(count - 1, current + delta));
    shelfMenuRef.current = next;
    setShelfMenu(next);
  }, []);

  const confirmShelfMenu = useCallback(
    (chosen?: number) => {
      const entry = shelfMenuEntriesRef.current[chosen ?? shelfMenuRef.current ?? 0];
      shelfMenuRef.current = null;
      setShelfMenu(null);
      // Hand focus back first, so the next dialog remembers the shelf, not the menu button.
      shelfMenuPreviousFocusRef.current?.focus({ preventScroll: true });
      shelfMenuPreviousFocusRef.current = null;
      if (entry === "play") activateRef.current();
      else if (entry === "move") startReorder();
      else if (entry === "remove") {
        void openUninstall();
        openRemoveConfirmation();
      } else if (entry === "uninstall") void openUninstall();
    },
    [openRemoveConfirmation, openUninstall, startReorder],
  );

  useEffect(() => {
    if (shelfMenu !== null) shelfMenuButtonsRef.current[shelfMenu]?.focus();
  }, [shelfMenu]);

  const openArtPicker = useCallback(async () => {
    const game = gamesRef.current[indexRef.current];
    if (!game || uninstallOpenRef.current) return;
    autoArtworkSkipped.current.add(game.id);
    if (!desktop) {
      showToast(t("previewArtwork"));
      return;
    }

    setPicker({
      gameId: game.id,
      loading: true,
      candidates: [],
      index: 0,
      note: null,
      keyConfigured: sgdbConfigured,
      error: null,
    });

    try {
      const result = await searchArtwork(game.id);
      setSgdbConfigured(result.keyConfigured);
      setPicker((current) =>
        current && current.gameId === game.id
          ? {
              ...current,
              loading: false,
              candidates: result.candidates,
              index: 0,
              note: result.note,
              keyConfigured: result.keyConfigured,
            }
          : current,
      );
    } catch (error: unknown) {
      setPicker((current) =>
        current && current.gameId === game.id
          ? { ...current, loading: false, error: messageFor(error) }
          : current,
      );
    }
  }, [desktop, sgdbConfigured, showToast]);

  const movePicker = useCallback((delta: number) => {
    setPicker((current) => {
      if (!current || current.candidates.length === 0) return current;
      const last = current.candidates.length - 1;
      const next = Math.max(0, Math.min(last, current.index + delta));
      return next === current.index ? current : { ...current, index: next };
    });
  }, []);

  useEffect(() => {
    if (!picker || picker.candidates.length === 0) return;
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    artChoiceRefs.current[picker.index]?.scrollIntoView({
      block: "nearest",
      inline: "center",
      behavior: reduceMotion ? "auto" : "smooth",
    });
  }, [picker?.index, picker?.candidates.length, picker?.gameId]);

  const chooseArt = useCallback(async (selectedIndex?: number) => {
    const current = pickerRef.current;
    if (!current || current.loading) return;
    const candidate = current.candidates[selectedIndex ?? current.index];
    if (!candidate) return;

    setPicker({ ...current, loading: true, error: null });
    try {
      const credit =
        candidate.source === "steamgriddb"
          ? candidate.author
            ? `Art by ${candidate.author} · SteamGridDB`
            : "SteamGridDB"
          : "Steam";
      const shelf = await applyArtwork(current.gameId, candidate.fullUrl, credit);
      setGames(shelf.games);
      requestedArt.current.delete(current.gameId);
      setArt((existing) => {
        const next = { ...existing };
        delete next[current.gameId];
        return next;
      });
      setPicker(null);
      showToast(t("artSaved"));
    } catch (error: unknown) {
      setPicker((active) => (active ? { ...active, loading: false, error: messageFor(error) } : active));
    }
  }, [showToast]);

  const removeArt = useCallback(async () => {
    const current = pickerRef.current;
    if (!current || current.loading) return;

    setPicker({ ...current, loading: true, error: null });
    try {
      const shelf = await clearArtwork(current.gameId);
      setGames(shelf.games);
      requestedArt.current.delete(current.gameId);
      setArt((existing) => {
        const next = { ...existing };
        delete next[current.gameId];
        return next;
      });
      setPicker(null);
      showToast(t("artRemoved"));
    } catch (error: unknown) {
      setPicker((active) => (active ? { ...active, loading: false, error: messageFor(error) } : active));
    }
  }, [showToast]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (shouldToggleBgm({
        key: event.key,
        repeat: event.repeat,
        target: event.target as { tagName?: string; isContentEditable?: boolean } | null,
      })) {
        event.preventDefault();
        toggleBgm();
        return;
      }
      if (controllerDetailsRef.current) {
        if (event.key === "Escape" || event.key === "Backspace" || event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          closeControllerDetails();
        } else if (event.key === "Tab") {
          event.preventDefault();
          controllerCloseRef.current?.focus();
        }
        return;
      }
      if (exitOpenRef.current) {
        if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          cancelExit();
        } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          moveExit(event.key === "ArrowLeft" ? -1 : 1);
        } else if (event.key === "Tab") {
          event.preventDefault();
          const index = EXIT_CHOICES.indexOf(exitChoiceRef.current);
          chooseExit(EXIT_CHOICES[(index + 1) % EXIT_CHOICES.length]);
        } else if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          if (exitChoiceRef.current === "exit") void confirmExit();
          else if (exitChoiceRef.current === "tray") void sendToTray();
          else cancelExit();
        }
        return;
      }
      if (uninstallOpenRef.current) {
        if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          closeUninstall();
        } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          chooseUninstall(
            stepGameManagementChoice(
              uninstallChoiceRef.current,
              event.key === "ArrowLeft" ? -1 : 1,
              !removeConfirmOpenRef.current &&
                Boolean(uninstallPlanRef.current && !uninstallErrorRef.current),
            ),
          );
        } else if (event.key === "Tab") {
          event.preventDefault();
          chooseUninstall(
            stepGameManagementChoice(
              uninstallChoiceRef.current,
              1,
              !removeConfirmOpenRef.current &&
                Boolean(uninstallPlanRef.current && !uninstallErrorRef.current),
            ),
          );
        } else if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          if (removeConfirmOpenRef.current) {
            if (uninstallChoiceRef.current === "remove") void confirmRemoveFromShelf();
            else cancelRemoveConfirmation();
          } else if (uninstallChoiceRef.current === "uninstall") void confirmUninstall();
          else if (uninstallChoiceRef.current === "remove") openRemoveConfirmation();
          else closeUninstall();
        }
        return;
      }
      if (shelfMenuRef.current !== null) {
        if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          closeShelfMenu();
        } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
          event.preventDefault();
          stepShelfMenu(-1);
        } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
          event.preventDefault();
          stepShelfMenu(1);
        } else if (event.key === "Tab") {
          event.preventDefault();
          stepShelfMenu(event.shiftKey ? -1 : 1);
        } else if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          confirmShelfMenu();
        }
        return;
      }
      if (event.key === "F11" && isDesktop()) {
        event.preventDefault();
        void import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
          const windowHandle = getCurrentWindow();
          await windowHandle.setFullscreen(!(await windowHandle.isFullscreen()));
        });
        return;
      }

      if (isModeShortcut(event)) {
        event.preventDefault();
        switchMode();
        return;
      }
      if (
        (event.key === "Enter" || event.key === " ") &&
        (event.target as HTMLElement | null)?.closest?.(".mode-tab")
      ) {
        return;
      }
      if (openMenuRef.current !== null) {
        if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          closeOpenMenu();
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          stepOpenMenu(-1);
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          stepOpenMenu(1);
        } else if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          confirmOpenMenu();
        }
        return;
      }
      if (modeRef.current === "discovery" && modeSwitchAllowed()) {
        if (setupActiveRef.current) {
          const arrows: Record<string, Direction> = {
            ArrowLeft: "left",
            ArrowRight: "right",
            ArrowUp: "up",
            ArrowDown: "down",
          };
          if (arrows[event.key]) {
            event.preventDefault();
            setupUiRef.current.move(arrows[event.key]);
          } else if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            setupUiRef.current.activate();
          } else if (event.key === "Escape" || event.key === "Backspace") {
            event.preventDefault();
            setupUiRef.current.leave();
          }
          return;
        }
        // Browse-only: no launch, link, cover, rearrange, uninstall or save sync.
        if (event.key === "g" || event.key === "G") {
          event.preventDefault();
          setupUiRef.current.reopen();
        } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          discoveryMoveRef.current(event.key === "ArrowLeft" ? -1 : 1);
        } else if (event.key === "Enter" || event.key === "`") {
          event.preventDefault();
          openOpenMenu();
        } else if (event.key === "PageUp" || event.key === "PageDown") {
          event.preventDefault();
          switchMode(event.key === "PageUp" ? "local" : "discovery");
        } else if (event.key === ",") {
          event.preventDefault();
          openSettings();
        } else if ((event.key === "d" || event.key === "D") && downloadsSupportedRef.current) {
          event.preventDefault();
          openDownloads();
        } else if ((event.key === "i" || event.key === "I") && navigator.getGamepads().some((pad) => pad?.connected)) {
          event.preventDefault();
          openControllerDetails();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          openExit();
        }
        return;
      }

      if (pickerRef.current) {
        if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
          event.preventDefault();
          movePicker(-1);
        } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
          event.preventDefault();
          movePicker(1);
        } else if (event.key === "Enter") {
          event.preventDefault();
          void chooseArt();
        } else if (event.key === "Delete") {
          event.preventDefault();
          void removeArt();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          setPicker(null);
        }
        return;
      }

      const target = event.target as HTMLElement | null;
      if (screenRef.current === "settings" && (event.key === "PageUp" || event.key === "PageDown")) {
        event.preventDefault();
        stepSettingsTab(event.key === "PageUp" ? -1 : 1);
        return;
      }
      if (screenRef.current === "settings" && target?.getAttribute("role") === "tab" &&
          (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
        event.preventDefault();
        stepSettingsTab(event.key === "ArrowLeft" ? -1 : 1);
        return;
      }
      if (target === controllerButtonRef.current && (event.key === "Enter" || event.key === " ")) {
        return;
      }
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
        if (event.key === "Escape") closeSettings();
        else if (
          screenRef.current === "settings" &&
          target.tagName === "INPUT" &&
          (event.key === "ArrowUp" || event.key === "ArrowDown")
        ) {
          event.preventDefault();
          moveSettingsFocus(event.key === "ArrowUp" ? -1 : 1);
        }
        return;
      }

      if (
        screenRef.current === "settings" &&
        target?.tagName === "BUTTON" &&
        (event.key === "Enter" || event.key === " ")
      ) {
        return;
      }

      if (screenRef.current === "settings") {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          if (rowRef.current === 0) nudgeTheme(event.key === "ArrowLeft" ? -1 : 1);
          else if (rowRef.current === 1) nudgeLanguage();
          else if (rowRef.current === 2) nudgeControllerScheme(event.key === "ArrowLeft" ? -1 : 1);
          else if (rowRef.current === 3 || rowRef.current === 7 || rowRef.current === 19 || rowRef.current === 21) moveSettingsControl(event.key === "ArrowLeft" ? -1 : 1);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          moveSettingsFocus(-1);
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          moveSettingsFocus(1);
        } else if (event.key === "Enter") {
          event.preventDefault();
          if (rowRef.current === 0) nudgeTheme(1);
          else if (rowRef.current === 1) nudgeLanguage();
          else if (rowRef.current === 2) nudgeControllerScheme(1);
          else if (rowRef.current === 3) document.getElementById("sgdb-key")?.focus();
          else if (rowRef.current === 4) document.getElementById("hide-cover-labels")?.click();
          else if (rowRef.current === 5) document.getElementById("audio-bgm-toggle")?.click();
          else if (rowRef.current === 6) document.getElementById("audio-sfx-toggle")?.click();
          else if (rowRef.current === 7) {
            const active = document.activeElement;
            if (active instanceof HTMLElement && active.id.startsWith("bgm-track-")) active.click();
            else document.querySelector<HTMLElement>("[id^='bgm-track-']")?.click();
          } else if (rowRef.current === 8) document.getElementById("scan-launchers")?.click();
          else if (rowRef.current === 9) document.getElementById("always-animate")?.click();
          else if (rowRef.current === 10) document.getElementById("keep-display-awake")?.click();
          else if (rowRef.current === 22) document.getElementById("pad-mouse")?.click();
          else if (rowRef.current === 23) document.getElementById("open-downloads")?.click();
          else if (rowRef.current === 12) document.getElementById("manage-ignored")?.click();
          else if (rowRef.current === 21) activateUpdateRow();
          else if (activateSaveSyncRow(rowRef.current)) { /* handled */ }
          else closeSettings();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          cancelOrCloseSettings();
        }
        return;
      }

      if (screenRef.current === "downloads") {
        if (event.key === "ArrowUp") {
          event.preventDefault();
          moveDownloadsCard(-1);
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          moveDownloadsCard(1);
        } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          moveDownloadsControl(event.key === "ArrowLeft" ? -1 : 1);
        } else if (event.key === "Enter" || event.key === " ") {
          if (target?.tagName === "BUTTON") return;
          event.preventDefault();
          activateDownloads();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          closeDownloads();
        }
        return;
      }

      if (reorderRef.current) {
        if (reorderSavingRef.current) return;
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          shiftReorder(event.key === "ArrowLeft" ? -1 : 1);
        } else if (event.key === "ArrowDown" || event.key === "Enter") {
          event.preventDefault();
          void commitReorder();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          cancelReorder();
        }
        return;
      }

      if (event.key === "ArrowLeft") {
        event.preventDefault();
        move(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        move(1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        startReorder();
      } else if (event.key === ",") {
        event.preventDefault();
        openSettings();
      } else if (event.key === "Enter") {
        event.preventDefault();
        activateRef.current();
      } else if (event.key === "c" || event.key === "C") {
        event.preventDefault();
        void openArtPicker();
      } else if (event.key === "`") {
        event.preventDefault();
        openShelfMenu();
      } else if (event.key === "PageUp" || event.key === "PageDown") {
        event.preventDefault();
        switchMode(event.key === "PageUp" ? "local" : "discovery");
      } else if (event.key === "s" || event.key === "S") {
        event.preventDefault();
        openSaveSync();
      } else if ((event.key === "d" || event.key === "D") && downloadsSupportedRef.current) {
        event.preventDefault();
        openDownloads();
      } else if ((event.key === "i" || event.key === "I") && navigator.getGamepads().some((pad) => pad?.connected)) {
        event.preventDefault();
        openControllerDetails();
      } else if (event.key === "Escape" || event.key === "Backspace") {
        event.preventDefault();
        openExit();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [cancelExit, cancelReorder, cancelRemoveConfirmation, chooseArt, chooseExit, moveExit, sendToTray, chooseUninstall, closeControllerDetails, closeSettings, closeUninstall, commitReorder, confirmExit, confirmRemoveFromShelf, confirmUninstall, dismissCustomGamesReview, moveCustomGamesFocus, moveSettingsControl, moveSettingsFocus, stepSettingsTab, move, movePicker, nudgeControllerScheme, nudgeLanguage, nudgeTheme, openArtPicker, openControllerDetails, openExit, openRemoveConfirmation, openSaveSync, openSettings, openUninstall, removeArt, shiftReorder, startReorder, switchMode, modeSwitchAllowed, toggleBgm, closeShelfMenu, confirmShelfMenu, openShelfMenu, stepShelfMenu, closeOpenMenu, confirmOpenMenu, openOpenMenu, stepOpenMenu, activateDownloads, closeDownloads, moveDownloadsCard, moveDownloadsControl, openDownloads]);

  useEffect(() => {
    const held = new Map<string, number>();
    let frame = 0;
    let previousA = false;
    const press = (active: boolean, key: string, now: number, fire: () => void) => {
      if (!active) {
        held.delete(key);
        return;
      }
      const due = held.get(key);
      if (due == null) {
        held.set(key, now + 380);
        fire();
        return;
      }
      if (now >= due) {
        held.set(key, now + 160);
        fire();
      }
    };

    let previousB = false;
    let previousStart = false;
    let previousUp = false;
    let previousDown = false;
    let previousLeft = false;
    let previousRight = false;
    let previousY = false;
    let previousX = false;
    let previousRightBumper = false;
    let previousLeftBumper = false;
    let previousSelect = false;
    let previousR3 = false;
    let previousL3 = false;
    let wasConnected = false;
    let controllerSignature = "";

    const loop = (now: number) => {
      if (!document.hidden) {
        let left = false;
        let right = false;
        let up = false;
        let down = false;
        let buttonA = false;
        let buttonB = false;
        let buttonY = false;
        let buttonX = false;
        let rightBumper = false;
        let leftBumper = false;
        let start = false;
        let buttonSelect = false;
        let buttonR3 = false;
        let buttonL3 = false;
        let connected = false;
        const pads = navigator.getGamepads();
        const availableControllers: ControllerInfo[] = [];
        for (const pad of pads) {
          if (!pad) continue;
          if (!pad.connected) continue;
          connected = true;
            availableControllers.push(controllerInfo(pad, languageRef.current));
          left = left || Boolean(pad.buttons[14]?.pressed) || pad.axes[0] < -0.55;
          right = right || Boolean(pad.buttons[15]?.pressed) || pad.axes[0] > 0.55;
          up = up || Boolean(pad.buttons[12]?.pressed) || pad.axes[1] < -0.55;
          down = down || Boolean(pad.buttons[13]?.pressed) || pad.axes[1] > 0.55;
          buttonA = buttonA || Boolean(pad.buttons[0]?.pressed);
          buttonB = buttonB || Boolean(pad.buttons[1]?.pressed);
          buttonY = buttonY || Boolean(pad.buttons[3]?.pressed);
          buttonX = buttonX || Boolean(pad.buttons[2]?.pressed);
          leftBumper = leftBumper || Boolean(pad.buttons[4]?.pressed);
          rightBumper = rightBumper || Boolean(pad.buttons[5]?.pressed);
          start = start || Boolean(pad.buttons[9]?.pressed);
          buttonSelect = buttonSelect || Boolean(pad.buttons[8]?.pressed);
          buttonR3 = buttonR3 || Boolean(pad.buttons[11]?.pressed);
          buttonL3 = buttonL3 || Boolean(pad.buttons[10]?.pressed);
        }
        if (padInputActive(pads)) markHandsOff("pad");
        if (connected !== wasConnected) {
          wasConnected = connected;
          setControllerConnected(connected);
        }
        const signature = JSON.stringify(availableControllers);
        if (signature !== controllerSignature) {
          controllerSignature = signature;
          setControllers(availableControllers);
        }
        // L3 mutes the background music everywhere except Settings and Downloads.
        if (buttonL3 && !previousL3 && screenRef.current !== "settings" && screenRef.current !== "downloads") {
          toggleBgm();
        }
        if (fileBrowserOpenRef.current) {
          const send = fileBrowserInputRef.current;
          if (send) {
            press(up && !down, "fb-up", now, () => send("up"));
            press(down && !up, "fb-down", now, () => send("down"));
            if (buttonA && !previousA) send("open");
            if (buttonB && !previousB) send("parent");
            if (buttonY && !previousY) send("choose");
            if (buttonX && !previousX) send("places");
            if (leftBumper && !previousLeftBumper) send("pageUp");
            if (rightBumper && !previousRightBumper) send("pageDown");
            if (start && !previousStart) send("cancel");
          }
        } else if (saveSyncOpenRef.current) {
          held.clear();
          const send = saveSyncInputRef.current;
          if (send) {
            if ((left && !previousLeft) || (up && !previousUp)) send("prev");
            if ((right && !previousRight) || (down && !previousDown)) send("next");
            if (buttonA && !previousA) send("confirm");
            if (buttonB && !previousB) send("back");
          }
        } else if (ignoredOpenRef.current) {
          held.clear();
          const rows = Array.from(
            document.querySelectorAll<HTMLElement>(".ignored-panel button:not(:disabled)"),
          );
          const step = (direction: -1 | 1) => {
            const at = rows.indexOf(document.activeElement as HTMLElement);
            rows[(at + direction + rows.length) % rows.length]?.focus();
          };
          if ((left && !previousLeft) || (up && !previousUp)) step(-1);
          if ((right && !previousRight) || (down && !previousDown)) step(1);
          if (buttonB && !previousB) closeIgnoredPrograms();
          if (buttonA && !previousA) {
            const active = document.activeElement;
            if (active instanceof HTMLElement) active.click();
          }
        } else if (customGameCandidatesRef.current) {
          held.clear();
          if ((left && !previousLeft) || (up && !previousUp)) moveCustomGamesFocus(-1);
          if ((right && !previousRight) || (down && !previousDown)) moveCustomGamesFocus(1);
          if (buttonB && !previousB) dismissCustomGamesReview();
          if (buttonA && !previousA) {
            const active = document.activeElement;
            if (active instanceof HTMLElement) active.click();
          }
        } else if (controllerDetailsRef.current) {
          held.clear();
          if ((buttonB && !previousB) || (buttonA && !previousA) || !connected) closeControllerDetails();
        } else if (exitOpenRef.current) {
          held.clear();
          if (left && !previousLeft) moveExit(-1);
          if (right && !previousRight) moveExit(1);
          if (buttonB && !previousB) cancelExit();
          if (buttonA && !previousA) {
            if (exitChoiceRef.current === "exit") void confirmExit();
            else if (exitChoiceRef.current === "tray") void sendToTray();
            else cancelExit();
          }
        } else if (uninstallOpenRef.current) {
          held.clear();
          if ((left && !previousLeft) || (right && !previousRight)) {
            chooseUninstall(
              stepGameManagementChoice(
                uninstallChoiceRef.current,
                left ? -1 : 1,
                !removeConfirmOpenRef.current &&
                  Boolean(uninstallPlanRef.current && !uninstallErrorRef.current),
              ),
            );
          }
          if (buttonB && !previousB) closeUninstall();
          if (buttonA && !previousA) {
            if (removeConfirmOpenRef.current) {
              if (uninstallChoiceRef.current === "remove") void confirmRemoveFromShelf();
              else cancelRemoveConfirmation();
            } else if (uninstallChoiceRef.current === "uninstall") void confirmUninstall();
            else if (uninstallChoiceRef.current === "remove") openRemoveConfirmation();
            else closeUninstall();
          }
        } else if (shelfMenuRef.current !== null) {
          held.clear();
          if ((left && !previousLeft) || (up && !previousUp)) stepShelfMenu(-1);
          if ((right && !previousRight) || (down && !previousDown)) stepShelfMenu(1);
          if (buttonB && !previousB) closeShelfMenu();
          else if (buttonA && !previousA) confirmShelfMenu();
        } else if (pickerRef.current) {
          held.clear();
          if ((left && !previousLeft) || (up && !previousUp)) movePicker(-1);
          if ((right && !previousRight) || (down && !previousDown)) movePicker(1);
          if (buttonA && !previousA) void chooseArt();
          if (buttonX && !previousX) void removeArt();
          if (buttonB && !previousB) setPicker(null);
          if (buttonY && !previousY) setPicker(null);
        } else if (reorderRef.current) {
          if (!reorderSavingRef.current) {
            press(left && !right, "left", now, () => shiftReorder(-1));
            press(right && !left, "right", now, () => shiftReorder(1));
            if ((down && !previousDown) || (buttonA && !previousA)) void commitReorder();
            if (buttonB && !previousB) cancelReorder();
          }
        } else if (screenRef.current === "downloads") {
          held.clear();
          if (up && !previousUp) moveDownloadsCard(-1);
          if (down && !previousDown) moveDownloadsCard(1);
          if (left && !previousLeft) moveDownloadsControl(-1);
          if (right && !previousRight) moveDownloadsControl(1);
          if (buttonB && !previousB) closeDownloads();
          if (start && !previousStart) closeDownloads();
          if (buttonA && !previousA) activateDownloads();
        } else if (screenRef.current === "settings") {
          held.clear();
          if (leftBumper && !previousLeftBumper) stepSettingsTab(-1);
          else if (rightBumper && !previousRightBumper) stepSettingsTab(1);
          if (buttonX && !previousX) openControllerDetails();
            if (left && !previousLeft && rowRef.current === 0) nudgeTheme(-1);
            if (right && !previousRight && rowRef.current === 0) nudgeTheme(1);
            if ((left && !previousLeft || right && !previousRight) && rowRef.current === 1) nudgeLanguage();
             if ((left && !previousLeft || right && !previousRight) && rowRef.current === 2) {
               nudgeControllerScheme(left && !previousLeft ? -1 : 1);
             }
          if ((left && !previousLeft || right && !previousRight) && (rowRef.current === 3 || rowRef.current === 7 || rowRef.current === 19 || rowRef.current === 21)) {
            moveSettingsControl(left && !previousLeft ? -1 : 1);
          }
          if (up && !previousUp) {
            moveSettingsFocus(-1);
          }
          if (down && !previousDown) {
            moveSettingsFocus(1);
          }
          if (buttonB && !previousB) cancelOrCloseSettings();
          if (start && !previousStart) closeSettings();
          if (buttonA && !previousA) {
            if (rowRef.current === 0) nudgeTheme(1);
            else if (rowRef.current === 1) nudgeLanguage();
            else if (rowRef.current === 2) nudgeControllerScheme(1);
            else if (rowRef.current === 3) {
              const active = document.activeElement;
              if (active instanceof HTMLButtonElement && active.closest(".setting-key")) active.click();
              else document.getElementById("sgdb-key")?.focus();
            }
            else if (rowRef.current === 4) document.getElementById("hide-cover-labels")?.click();
            else if (rowRef.current === 5) document.getElementById("audio-bgm-toggle")?.click();
            else if (rowRef.current === 6) document.getElementById("audio-sfx-toggle")?.click();
            else if (rowRef.current === 7) {
              const active = document.activeElement;
              if (active instanceof HTMLElement && active.id.startsWith("bgm-track-")) active.click();
              else document.querySelector<HTMLElement>("[id^='bgm-track-']")?.click();
            } else if (rowRef.current === 8) document.getElementById("scan-launchers")?.click();
            else if (rowRef.current === 9) document.getElementById("always-animate")?.click();
            else if (rowRef.current === 10) document.getElementById("keep-display-awake")?.click();
            else if (rowRef.current === 22) document.getElementById("pad-mouse")?.click();
            else if (rowRef.current === 23) document.getElementById("open-downloads")?.click();
            else if (rowRef.current === 12) document.getElementById("manage-ignored")?.click();
            else if (rowRef.current === 21) activateUpdateRow();
            else if (activateSaveSyncRow(rowRef.current)) { /* handled */ }
            else closeSettings();
          }
        } else if (modeRef.current === "discovery" && setupActiveRef.current) {
          held.clear();
          if (buttonB && !previousB) setupUiRef.current.leave();
          else {
            if (left && !previousLeft) setupUiRef.current.move("left");
            if (right && !previousRight) setupUiRef.current.move("right");
            if (up && !previousUp) setupUiRef.current.move("up");
            if (down && !previousDown) setupUiRef.current.move("down");
            if (buttonA && !previousA) setupUiRef.current.activate();
          }
        } else if (modeRef.current === "discovery") {
          // Browse-only: no launch, link, cover, rearrange, uninstall or save sync.
          if (openMenuRef.current !== null) {
            held.clear();
            if (buttonB && !previousB) closeOpenMenu();
            else if (buttonA && !previousA) confirmOpenMenu();
            else {
              if (up && !previousUp) stepOpenMenu(-1);
              if (down && !previousDown) stepOpenMenu(1);
            }
          } else if (buttonB && !previousB) {
            held.clear();
            openExit();
          } else {
            if (buttonY && !previousY) setupUiRef.current.reopen();
            press(left && !right, "left", now, () => discoveryMoveRef.current(-1));
            press(right && !left, "right", now, () => discoveryMoveRef.current(1));
            if (leftBumper && !previousLeftBumper) switchMode("local");
            if (rightBumper && !previousRightBumper) switchMode("discovery");
            if (buttonSelect && !previousSelect) openOpenMenu();
            if (buttonA && !previousA) openOpenMenu();
            if (buttonX && !previousX) openControllerDetails();
            if (start && !previousStart) openSettings();
          }
          if (!left) held.delete("left");
          if (!right) held.delete("right");
        } else {
          if (buttonB && !previousB) {
            held.clear();
            openExit();
          } else {
            press(left && !right, "left", now, () => move(-1));
            press(right && !left, "right", now, () => move(1));
            if (buttonA && !previousA) activateRef.current();
            if (buttonY && !previousY) void openArtPicker();
            if (buttonX && !previousX) openControllerDetails();
            if (leftBumper && !previousLeftBumper) switchMode("local");
            if (rightBumper && !previousRightBumper) switchMode("discovery");
            if (buttonSelect && !previousSelect) openShelfMenu();
            if (buttonR3 && !previousR3) openSaveSync();
            if (up && !previousUp) startReorder();
            if (start && !previousStart) openSettings();
          }
          if (!left) held.delete("left");
          if (!right) held.delete("right");
        }
        previousA = buttonA;
        previousB = buttonB;
        previousStart = start;
        previousUp = up;
        previousDown = down;
        previousLeft = left;
        previousRight = right;
        previousY = buttonY;
        previousX = buttonX;
        previousRightBumper = rightBumper;
        previousLeftBumper = leftBumper;
        previousSelect = buttonSelect;
        previousR3 = buttonR3;
        previousL3 = buttonL3;
      } else {
        held.clear();
        previousA = false;
        previousB = false;
        previousStart = false;
        previousUp = false;
        previousDown = false;
        previousLeft = false;
        previousRight = false;
        previousY = false;
        previousX = false;
        previousRightBumper = false;
        previousLeftBumper = false;
        previousSelect = false;
        previousR3 = false;
        previousL3 = false;
      }
      frame = window.requestAnimationFrame(loop);
    };

    frame = window.requestAnimationFrame(loop);
    return () => {
      window.cancelAnimationFrame(frame);
    };
  }, [cancelExit, cancelReorder, cancelRemoveConfirmation, chooseArt, chooseExit, moveExit, sendToTray, chooseUninstall, closeControllerDetails, closeSettings, closeUninstall, commitReorder, confirmExit, confirmRemoveFromShelf, confirmUninstall, moveSettingsControl, moveSettingsFocus, stepSettingsTab, move, movePicker, nudgeControllerScheme, nudgeLanguage, nudgeTheme, openArtPicker, openControllerDetails, openExit, openRemoveConfirmation, openSaveSync, openSettings, openUninstall, removeArt, shiftReorder, startReorder, switchMode, modeSwitchAllowed, toggleBgm, closeShelfMenu, confirmShelfMenu, openShelfMenu, stepShelfMenu, closeOpenMenu, confirmOpenMenu, openOpenMenu, stepOpenMenu, activateDownloads, closeDownloads, moveDownloadsCard, moveDownloadsControl, openDownloads]);

  useEffect(() => {
    const onKeyDown = () => markHandsOff("keys");
    const onPointerInput = () => clearHandsOff();
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("mousemove", onPointerInput);
    window.addEventListener("pointerdown", onPointerInput);
    window.addEventListener("wheel", onPointerInput, { passive: true });
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("mousemove", onPointerInput);
      window.removeEventListener("pointerdown", onPointerInput);
      window.removeEventListener("wheel", onPointerInput);
    };
  }, []);

  useLayoutEffect(() => {
    const shelf = shelfRef.current;
    const track = trackRef.current;
    if (!shelf || !track || screen === "settings") return;

    const place = () => {
      const card = track.querySelector<HTMLElement>("[data-active='true']");
      if (card) {
        const delta = shelf.clientWidth / 2 - (card.offsetLeft + card.offsetWidth / 2);
        track.style.transform = `translate3d(${delta}px, 0, 0)`;
      }
      const title = heroTitleRef.current;
      if (title) {
        const top = title.getBoundingClientRect().top - shelf.getBoundingClientRect().top;
        setReorderTop((current) => current === top ? current : top);
      }
    };

    place();
    const frame = window.requestAnimationFrame(() => track.classList.add("is-settled"));
    const observer = new ResizeObserver(place);
    observer.observe(shelf);
    if (heroTitleRef.current) observer.observe(heroTitleRef.current);
    return () => {
      window.cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [index, games, loaded, screen, reorderState, mode]);

  const discoveryActive = mode === "discovery";
  const discoverySelected = discoveryActive && !setupActive ? discovery.games[discovery.index] : undefined;
  const selected = games[index];
  const adding = !selected;
  const title = selected?.title ?? t("addGame");
  const accent = discoveryActive ? discoverySelected?.accent ?? ADD_ACCENT : selected?.accent ?? ADD_ACCENT;
  const actionLabel = starting ? t("starting") : selected ? (selected.ready ? t("play") : t("linkProgram")) : t("add");
  const statusLabel = !selected
    ? t("pickProgram")
    : selected.ready
      ? t("onThisPc")
      : selected.exe
        ? t("programMissing")
        : t("notLinked");
  const trackItems = reorderState
    ? buildReorderItems(games, reorderState)
    : games.map((game) => ({ kind: "game" as const, game }));
  const liftedGame = reorderState ? games.find((game) => game.id === reorderState.gameId) ?? null : null;
  const activeOptionId = reorderState ? "reorder-gap" : selected ? `game-${selected.id}` : "game-add";

  const settingsOpen = screen === "settings";
  const downloadsOpen = screen === "downloads";
  /// Jobs still needing attention: everything except finished installs.
  const downloadsActiveCount = downloads.filter((job) => job.state !== "installed").length;
  const pickerGame = picker ? games.find((game) => game.id === picker.gameId) ?? null : null;
  const pickerHasArt = pickerGame ? Boolean(art[pickerGame.id] ?? pickerGame.artworkPath) : false;

  return (
    <main className={settingsOpen ? "shell is-settings" : downloadsOpen ? "shell is-downloads" : "shell"} style={{ "--glow": accent } as CSSProperties}>
      <ArtworkBackdrop
        src={discoveryActive
          ? discoverySelected ? discovery.art[discoverySelected.id] ?? null : null
          : selected ? art[selected.id] ?? null : null}
      />
      <div className="glow" />
      {reorderState && <div className="reorder-dim" aria-hidden="true" />}
      <header className="top" inert={exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null}>
        <div className="brand">
          <img className="brand-logo" src="/g-spot-logo.svg" alt="" aria-hidden="true" />
          <span className="wordmark">G-Spot</span>
          {!desktop && <span className="preview-flag">{t("browserPreview")}</span>}
        </div>
        <div className="top-tools">
          {discoverySupported && (
            <div className="mode-tabs" role="tablist" aria-label={t("modeSwitcher")}>
              {(["local", "discovery"] as const).map((tab) => (
                <button
                  key={tab}
                  type="button"
                  role="tab"
                  id={`mode-tab-${tab}`}
                  aria-selected={mode === tab}
                  className={mode === tab ? "mode-tab menu-button is-open is-active" : "mode-tab menu-button"}
                  disabled={settingsOpen || downloadsOpen}
                  onClick={() => switchMode(tab)}
                >
                  {t(tab === "local" ? "modeLocal" : "modeDiscovery")}
                </button>
              ))}
            </div>
          )}
          {discoveryActive && discoverySupported && !setupActive && !settingsOpen && !downloadsOpen && (
            <button
              type="button"
              className="menu-button discovery-genres-button"
              onClick={() => setupUiRef.current.reopen()}
            >
              {t("discoveryGenresButton")}
              {(discovery.data?.selectedGenres.length ?? 0) > 0 && ` (${discovery.data?.selectedGenres.length})`}
            </button>
          )}
          <div role="status" aria-live="polite" aria-atomic="true">
            <button
              ref={controllerButtonRef}
              type="button"
              className={controllerConnected ? "input-status is-connected" : "input-status"}
              disabled={!controllerConnected}
              aria-haspopup={controllerConnected ? "dialog" : undefined}
              aria-expanded={controllerConnected ? controllerDetailsOpen : undefined}
              onClick={openControllerDetails}
            >
            <span className="input-status-icon" aria-hidden="true">
              {controllerConnected ? (
                <svg viewBox="0 0 24 24" fill="none">
                  <path d="M7.4 8h9.2a4 4 0 0 1 3.9 3.1l1 4.5a2.2 2.2 0 0 1-3.5 2.2L15.7 16H8.3L6 17.8a2.2 2.2 0 0 1-3.5-2.2l1-4.5A4 4 0 0 1 7.4 8Z" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
                  <path d="M7.5 10.5v4M5.5 12.5h4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
                  <circle cx="16.3" cy="11.5" r="1" fill="currentColor" />
                  <circle cx="18.3" cy="13.5" r="1" fill="currentColor" />
                </svg>
              ) : (
                <svg viewBox="0 0 24 24" fill="none">
                  <rect x="2.5" y="6" width="19" height="12" rx="2.5" stroke="currentColor" strokeWidth="1.8" />
                  <path d="M6 9.5h.01M9 9.5h.01M12 9.5h.01M15 9.5h.01M18 9.5h.01M6 12.5h.01M9 12.5h.01M12 12.5h.01M15 12.5h.01M18 12.5h.01M8 15.5h8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
                </svg>
              )}
              <span className="input-status-dot" />
            </span>
            <span className="input-status-copy">
              <span className="input-status-mode">{controllerConnected ? t("controllerMode") : t("keyboardMode")}</span>
            </span>
            </button>
          </div>
          {downloadsSupported && (
            <button
              ref={downloadsButtonRef}
              type="button"
              className={downloadsOpen ? "menu-button is-open" : "menu-button"}
              aria-expanded={downloadsOpen}
              aria-controls={downloadsOpen ? "downloads-panel" : undefined}
              aria-label={t("downloads")}
              onClick={() => (downloadsOpen ? closeDownloads() : openDownloads())}
            >
              {t("downloads")}
              {downloadsActiveCount > 0 && (
                <span className="downloads-badge" aria-hidden="true">
                  {downloadsActiveCount}
                </span>
              )}
            </button>
          )}
          <button
            ref={settingsButtonRef}
            type="button"
            className={settingsOpen ? "menu-button is-open" : "menu-button"}
            aria-expanded={settingsOpen}
            aria-controls={settingsOpen ? "settings-panel" : undefined}
            aria-label={settingsOpen ? t("closeSettings") : t("openSettings")}
            onClick={() => (settingsOpen ? closeSettings() : openSettings())}
          >
            {t("settings")}
          </button>
          <Clock language={language} />
        </div>
      </header>

      {discoveryActive && !settingsOpen && !downloadsOpen && setupActive ? (
        <DiscoverySetup
          language={language}
          state={discovery.data}
          loading={discovery.loading}
          failed={discovery.failed}
          preview={!desktop}
          onConfirm={(genres, controllerOnly) => {
            void discovery.complete(genres, controllerOnly).then(() => setSetupReopened(false));
          }}
          onBack={() => setupUiRef.current.leave()}
        />
      ) : discoveryActive && !settingsOpen && !downloadsOpen ? (
        <DiscoveryShelf
          language={language}
          snapshot={discovery.snapshot}
          games={discovery.games}
          genresKey={controllerConnected ? "Y" : "G"}
          loading={discovery.loading}
          failed={discovery.failed}
          preview={!desktop}
          index={discovery.index}
          art={discovery.art}
          hideCoverLabels={hideCoverLabels}
          inert={exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null || openMenu !== null}
          onSelect={(next) => discovery.setIndex(next)}
          onActivate={openOpenMenu}
        />
      ) : (
      <>
      <section
        className="hero"
        id={downloadsOpen ? "downloads-panel" : undefined}
        inert={exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null}
        aria-live={settingsOpen || downloadsOpen ? undefined : "polite"}
      >
        {settingsOpen ? (
          <Settings
            theme={theme}
            language={language}
            controllerScheme={controllerScheme}
            hideCoverLabels={hideCoverLabels}
            keepDisplayAwake={keepDisplayAwake}
            alwaysAnimate={alwaysAnimate}
            padMouse={padMouse}
            padMouseSupported={padMouseSupported}
            keepDisplayAwakeSupported={keepDisplayAwakeSupported}
            homeButton={homeButton}
            onHomeTakeover={applyHomeTakeover}
            audioPreferences={audioPreferences}
            row={settingsRow}
            tab={settingsTab}
            onTab={selectSettingsTab}
            sgdbConfigured={sgdbConfigured}
            onTheme={applyTheme}
            onLanguage={applyLanguage}
            onControllerScheme={applyControllerScheme}
            onHideCoverLabels={applyHideCoverLabels}
            onKeepDisplayAwake={applyKeepDisplayAwake}
            onPadMouse={applyPadMouse}
            onAlwaysAnimate={applyAlwaysAnimate}
            onBgmEnabled={(enabled) =>
              applyAudioPreferences((current) => ({ ...current, bgmEnabled: enabled }))
            }
            onSfxEnabled={(enabled) =>
              applyAudioPreferences((current) => ({ ...current, sfxEnabled: enabled }))
            }
            onToggleBgmTrack={(trackId) =>
              applyAudioPreferences((current) => {
                const selected = current.selectedBgmTracks[theme] ?? [];
                const next = selected.includes(trackId)
                  ? selected.filter((id) => id !== trackId)
                  : [...selected, trackId];
                return {
                  ...current,
                  selectedBgmTracks: { ...current.selectedBgmTracks, [theme]: next },
                };
              })
            }
            onRow={(row) => {
              rowRef.current = row;
              setSettingsRow(row);
            }}
            onClose={closeSettings}
            onSaveKey={saveKey}
            onClearKey={clearKey}
            onScan={() => scanLaunchers(true)}
            saveSync={saveSync}
            saveSyncBusy={saveSyncBusy}
            onSaveSyncSettings={(patch) => void changeSaveSyncSettings(patch)}
            onSaveSyncPickFolder={() => void pickSyncFolder()}
            onSaveSyncManifest={() => void updateSaveSyncManifest()}
            onSaveSyncEnableAll={() => void enableAllSaveSync()}
            update={desktop ? update : null}
            updateConfirming={updateConfirming}
            onUpdateAction={() => void runUpdateAction()}
            onUpdateCancel={() => void cancelUpdateAction()}
            onUpdateCheckOnLaunch={(enabled) => void setUpdateLaunchCheck(enabled)}
            onManageIgnored={() => {
              ignoredOpenRef.current = true;
              setIgnoredOpen(true);
            }}
            downloadsSupported={downloadsSupported}
            downloadsActive={downloadsActiveCount}
            onOpenDownloads={openDownloads}
          />
        ) : downloadsOpen ? (
          <DownloadsScreen
            jobs={downloads}
            language={language}
            focusIndex={downloadsFocus}
            repick={repick}
            onFocus={(next) => {
              downloadsFocusRef.current = next;
              setDownloadsFocus(next);
            }}
            onCancel={(jobId) => runDownloadAction(cancelDownload, jobId)}
            onRetry={(jobId) => runDownloadAction(retryDownload, jobId)}
            onPause={(jobId) => runDownloadAction(pauseDownload, jobId)}
            onResume={(jobId) => runDownloadAction(resumeDownload, jobId)}
            onSearch={searchJobOnFitgirl}
            onOpenFolder={openJobFolder}
            onRemoveFiles={removeJobFiles}
            onRepick={toggleRepick}
            onRepickSelect={selectRepickExe}
            onClose={closeDownloads}
          />
        ) : (
          loaded && (
            <div className="hero-copy" key={selected?.id ?? "add"}>
              {(selected?.developer || adding) && <p className="eyebrow">{selected?.developer || t("shelf")}</p>}
              <h1 ref={heroTitleRef} style={{ "--title-length": title.length } as CSSProperties}>{title}</h1>
              {(selected?.blurb || adding) && (
                <p className="blurb">
                  {selected?.blurb || t("addBlurb")}
                </p>
              )}
              <div className="hero-status-row">
                <p className="status">{statusLabel}</p>
                {selected && (
                  <span className="hero-source-mark" role="img" aria-label={t(SOURCE_LABELS[selected.source])}>
                    <img src={SOURCE_ICONS[selected.source]} alt="" aria-hidden="true" draggable={false} />
                  </span>
                )}
              </div>
              {selected && selected.dlcCount > 0 && (
                <p className="dlc-count">
                  {t(selected.dlcCount === 1 ? "installedDlc" : "installedDlcs", { count: selected.dlcCount })}
                </p>
              )}
              {selected?.artworkCredit && <p className="credit">{localizedCredit(selected.artworkCredit, language)}</p>}
              {reorderState && <p className="reorder-position">{t("reorderPosition", {
                position: reorderState.dropSlot + 1,
                count: games.length,
              })}</p>}
            </div>
          )
        )}
      </section>

      <div className={reorderState ? "shelf is-rearranging" : "shelf"} ref={shelfRef} aria-hidden={settingsOpen || downloadsOpen || exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null} inert={settingsOpen || downloadsOpen || exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null}>
        {liftedGame && reorderState && reorderPhase && (
          <article
            className={`card reorder-lifted is-${reorderPhase}`}
            aria-hidden="true"
            style={{
              "--accent": liftedGame.accent,
              "--ink": inkFor(liftedGame.accent),
              "--reorder-top": `${reorderTop}px`,
              "--reorder-lift-distance": `${reorderLiftDistance}px`,
            } as CSSProperties}
            onAnimationEnd={(event) => {
              if (event.target !== event.currentTarget) return;
              if (
                reorderPhase === "raising" &&
                (event.animationName === "reorder-raise" || event.animationName === "reorder-fade-in")
              ) {
                changeReorderPhase("held");
              } else if (
                reorderPhase === "dropping" &&
                (event.animationName === "reorder-drop" || event.animationName === "reorder-fade-out")
              ) {
                const complete = reorderDropCompleteRef.current;
                reorderDropCompleteRef.current = null;
                complete?.();
              }
            }}
          >
            <span className="card-index">{String(reorderState.originalIndex + 1).padStart(2, "0")}</span>
            {!liftedGame.ready && <span className="card-pill">{t("link")}</span>}
            {art[liftedGame.id] ? (
              <img className="card-art" src={art[liftedGame.id]} alt="" draggable={false} />
            ) : (
              <span className="card-mark" aria-hidden="true">{markFor(liftedGame.title)}</span>
            )}
            <div className="card-copy">
              <h2>{liftedGame.title}</h2>
              {liftedGame.developer && <p>{liftedGame.developer}</p>}
            </div>
          </article>
        )}
        <div
          className="track"
          ref={trackRef}
          role="listbox"
          aria-label={t("shelf")}
          aria-activedescendant={activeOptionId}
        >
          {trackItems.map((item, itemIndex) => item.kind === "gap" ? (
            <div
              key={`reorder-gap-${itemIndex}`}
              id="reorder-gap"
              role="option"
              aria-label={t("reorderPosition", { position: (reorderState?.dropSlot ?? 0) + 1, count: games.length })}
              aria-selected={Boolean(reorderState)}
              data-active={Boolean(reorderState)}
              className="reorder-gap"
            >
              <span>{t("drop")}</span>
            </div>
          ) : (
            (() => {
              const { game } = item;
              const gameIndex = games.findIndex((candidate) => candidate.id === game.id);
              return (
            <article
              key={game.id}
              id={`game-${game.id}`}
              role="option"
              aria-selected={!reorderState && gameIndex === index}
              data-active={!reorderState && gameIndex === index}
              className={[
                "card",
                !reorderState && gameIndex === index ? "is-focused" : "",
                gameIndex < index ? "is-left-of-focus" : gameIndex > index ? "is-right-of-focus" : "",
                cardTransition?.from === gameIndex ? `is-shuffle-out-${cardTransition.direction}` : "",
                cardTransition?.to === gameIndex ? `is-shuffle-in-${cardTransition.direction}` : "",
                art[game.id] ? "has-art" : "",
                hideCoverLabels && art[game.id] ? "hide-labels" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              style={{ "--accent": game.accent, "--ink": inkFor(game.accent) } as CSSProperties}
              onClick={(event) => {
                event.stopPropagation();
                if (reorderRef.current) return;
                const nextIndex = pointerSelection(index, gameIndex);
                if (nextIndex !== null) selectIndex(nextIndex);
              }}
            >
              <span className="card-index">{String(gameIndex + 1).padStart(2, "0")}</span>
              {!game.ready && <span className="card-pill">{t("link")}</span>}
              {saveSyncBadge(game.id)}
              {art[game.id] ? (
                <img className="card-art" src={art[game.id]} alt="" draggable={false} />
              ) : (
                <span className="card-mark" aria-hidden="true">
                  {markFor(game.title)}
                </span>
              )}
              <div className="card-copy">
                <h2>{game.title}</h2>
                {game.developer && <p>{game.developer}</p>}
              </div>
            </article>
              );
            })()
          ))}
          <article
            id="game-add"
            role="option"
            aria-selected={adding}
            data-active={!reorderState && adding}
            className={[
              "card",
              "is-add",
              adding ? "is-focused" : "",
              cardTransition?.from === games.length ? `is-shuffle-out-${cardTransition.direction}` : "",
              cardTransition?.to === games.length ? `is-shuffle-in-${cardTransition.direction}` : "",
            ]
              .filter(Boolean)
              .join(" ")}
            onClick={(event) => {
              event.stopPropagation();
              if (reorderRef.current) return;
              if (adding) activateRef.current();
              else selectIndex(games.length);
            }}
          >
            <span className="plus" aria-hidden="true" />
            <h2>{t("add")}</h2>
          </article>
        </div>
      </div>
      </>
      )}

      <footer className="hints" inert={exitOpen || controllerDetailsOpen || uninstallOpen || shelfMenu !== null || saveSyncDialog !== null} aria-label={settingsOpen ? t("settingsControls") : downloadsOpen ? t("downloadsControls") : t("shelfControls")}>
        {reorderState ? (
          <>
            <p>
              <kbd>{controllerConnected ? "D-pad ← →" : "← →"}</kbd>
              <span>{t("move")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "D-pad ↓ / A" : "↓ / Enter"}</kbd>
              <span>{t(reorderSavingRef.current ? "reorderSaving" : "drop")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "B" : "Esc"}</kbd>
              <span>{t("cancel")}</span>
            </p>
          </>
        ) : settingsOpen ? (
          <>
            <p>
              <kbd>{controllerConnected ? "LB / RB" : "PgUp / PgDn"}</kbd>
              <span>{t("switchTab")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "D-pad ← →" : "← →"}</kbd>
              <span>{t("choose")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "D-pad ↑ ↓" : "↑ ↓"}</kbd>
              <span>{t("move")}</span>
            </p>
            <p>
              {controllerConnected ? <GamepadButtonHint index={1} scheme={controllerScheme} /> : <kbd>Esc</kbd>}
              <span>{t("back")}</span>
            </p>
          </>
        ) : downloadsOpen ? (
          <>
            <p>
              <kbd>{controllerConnected ? "D-pad ↑ ↓" : "↑ ↓"}</kbd>
              <span>{t("move")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "D-pad ← →" : "← →"}</kbd>
              <span>{t("choose")}</span>
            </p>
            <p>
              {controllerConnected ? <GamepadButtonHint index={0} scheme={controllerScheme} /> : <kbd>Enter</kbd>}
              <span>{t("downloadActivate")}</span>
            </p>
            <p>
              {controllerConnected ? <GamepadButtonHint index={1} scheme={controllerScheme} /> : <kbd>Esc</kbd>}
              <span>{t("back")}</span>
            </p>
          </>
        ) : discoveryActive && setupActive ? (
          <>
            <p>
              <kbd>{controllerConnected ? "D-pad" : "Arrows"}</kbd>
              <span>{t("browse")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "A" : "Enter"}</kbd>
              <span>{t("discoverySetupChoose")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "B" : "Esc"}</kbd>
              <span>{t("discoverySetupBack")}</span>
            </p>
          </>
        ) : discoveryActive ? (
          <>
            <p>
              <kbd>{controllerConnected ? "A" : "Enter"}</kbd>
              <span>{t("discoveryOpenLinks")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "D-pad ← →" : "← →"}</kbd>
              <span>{t("browse")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "Y" : "G"}</kbd>
              <span>{t("discoveryGenresButton")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "Select" : "`"}</kbd>
              <span>{t("shelfMenuHint")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "LB / RB" : "PgUp / PgDn"}</kbd>
              <span>{t("switchModeHint")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "Start" : ","}</kbd>
              <span>{t("settings")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "B" : "Esc"}</kbd>
              <span>{t("exit")}</span>
            </p>
          </>
        ) : (
          <>
            <p>
              {controllerConnected ? <GamepadButtonHint index={0} scheme={controllerScheme} /> : <kbd>Enter</kbd>}
              <span>{actionLabel}</span>
            </p>
            {selected && (
              <p>
                {controllerConnected ? <GamepadButtonHint index={3} scheme={controllerScheme} /> : <kbd>C</kbd>}
                <span>{t("cover")}</span>
              </p>
            )}
            {selected && (
              <p>
                <kbd>{controllerConnected ? "Select" : "`"}</kbd>
                <span>{t("shelfMenuHint")}</span>
              </p>
            )}
            {selected && saveSync?.enabled && saveSync.games.some((entry) => entry.id === selected.id && entry.eligible) && (
              <p>
                <kbd>{controllerConnected ? "R3" : "S"}</kbd>
                <span>{t("saveSyncHint")}</span>
              </p>
            )}
            <p>
              <kbd>{controllerConnected ? "Start" : ","}</kbd>
              <span>{t("settings")}</span>
            </p>
            {discoverySupported && (
              <p>
                <kbd>{controllerConnected ? "LB / RB" : "PgUp / PgDn"}</kbd>
                <span>{t("switchModeHint")}</span>
              </p>
            )}
            <p>
              <kbd>{controllerConnected ? "D-pad ↑" : "↑"}</kbd>
              <span>{t("rearrange")}</span>
            </p>
            <p>
              <kbd>{controllerConnected ? "B" : "Esc"}</kbd>
              <span>{t("exit")}</span>
            </p>
          </>
        )}
        <p className="hint-quiet">
          <kbd>{controllerConnected ? t("pressL3ForMute") : "M"}</kbd>
          <span>{t(audioPreferences.bgmEnabled ? "muteBgmHint" : "unmuteBgmHint")}</span>
        </p>
        {controllerConnected && (
          <p>
            <GamepadButtonHint index={2} scheme={controllerScheme} />
            <span>{t("controllerInfo")}</span>
          </p>
        )}
      </footer>
      <p className="reorder-announcement" role="status" aria-live="polite" aria-atomic="true">
        {reorderAnnouncement}
      </p>
      <p className="reorder-announcement" role="status" aria-live="polite" aria-atomic="true">
        {modeAnnouncement}
      </p>

      {ignoredOpen && (
        <IgnoredProgramsDialog
          language={language}
          controllerConnected={controllerConnected}
          controllerScheme={controllerScheme}
          onRestored={(title) => showToast(t("ignoredRestored", { title }))}
          onError={(error) => showToast(messageFor(error))}
          onClose={closeIgnoredPrograms}
        />
      )}

      {customGameCandidates && (
        <CustomGamesReview
          candidates={customGameCandidates}
          language={language}
          controllerConnected={controllerConnected}
          controllerScheme={controllerScheme}
          onConfirm={confirmCustomGames}
          onIgnore={ignoreCustomGameCandidates}
          onDismiss={dismissCustomGamesReview}
        />
      )}

      {controllerDetailsOpen && (
        <div className="art-picker">
          <section
            className="exit-panel controller-panel"
            role="dialog"
            aria-modal="true"
            aria-labelledby="controller-details-title"
          >
            <p className="eyebrow">{t("inputDevice")}</p>
            <h2 id="controller-details-title">{t("controllerDetails")}</h2>
            {controllers.map((controller) => {
              const native = associateNativeController(
                controller,
                controllers,
                nativeControllers,
              );
              const nativeTelemetryIsTrusted = native !== null
                && nativeTelemetryIsTrustworthyFor(controller, native);
              const reportedLevel = nativeTelemetryIsTrusted ? native?.batteryPercent ?? null : null;
              const batteryStatus = batteryStatusForLevel(reportedLevel);
              const hasBattery = batteryStatus !== null && reportedLevel !== null;
              const displayName = native?.displayName.trim() || controller.name;
              const connectionText = native && nativeTelemetryIsTrusted && native.isWireless !== null
                ? t(native.isWireless ? "wireless" : "wired")
                : t("notAvailable");

              return (
                <div className="controller-detail" key={controller.index}>
                  <div className="controller-identity">
                    <span className="controller-device-icon" aria-hidden="true">
                      <Gamepad2 size="62%" strokeWidth={1.7} />
                    </span>
                    <div>
                      <p className="controller-kicker">{t("connected")}</p>
                      <h3>{displayName}</h3>
                    </div>
                  </div>
                  <section className="controller-battery" aria-label={t("battery")}>
                    <div className="controller-battery-heading">
                      <h4>{t("battery")}</h4>
                      {hasBattery ? (
                        <span className={`battery-percent is-${batteryStatus}`}>
                          {reportedLevel}%
                          {native?.charging ? ` · ${t("charging")}` : ""}
                        </span>
                      ) : (
                        <span className="battery-percent is-unavailable">
                          {native && !nativeTelemetryIsTrusted
                            ? t("batteryUnavailableXInput")
                            : t("batteryUnavailable")}
                        </span>
                      )}
                    </div>
                    {hasBattery && (
                      <div
                        className={`battery-meter is-${batteryStatus}`}
                        role="progressbar"
                        aria-label={t("battery")}
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={reportedLevel}
                        aria-valuetext={`${reportedLevel}%${native?.charging ? `, ${t("charging")}` : ""}`}
                      >
                        <span className="battery-meter-fill" style={{ width: `${reportedLevel}%` }} />
                      </div>
                    )}
                  </section>
                  <dl className="controller-facts">
                    <div>
                      <dt>{t("connection")}</dt>
                      <dd>{connectionText}</dd>
                    </div>
                    <div><dt>{t("mapping")}</dt><dd>{controller.mapping}</dd></div>
                  </dl>
                </div>
              );
            })}
            <div className="exit-actions">
              <button ref={controllerCloseRef} type="button" className="art-button is-focused" onClick={closeControllerDetails}>
                {t("close")}
              </button>
            </div>
            <p className="exit-hint">
              {controllerConnected
                ? t("closeControllerHint", {
                    confirm: gamepadButtonLabel(0, controllerScheme),
                    cancel: gamepadButtonLabel(1, controllerScheme),
                  })
                : t("closeKeyboardHint")}
            </p>
          </section>
        </div>
      )}

      {exitOpen && (
        <div className="art-picker exit-overlay">
          <div
            className="exit-panel"
            role="dialog"
            aria-modal="true"
            aria-labelledby="exit-title"
            aria-describedby="exit-description"
          >
            <p className="eyebrow">G-Spot</p>
            <h2 id="exit-title">{t("exitQuestion")}</h2>
            <p id="exit-description">{t("exitDescription")}</p>
            <div className="exit-actions">
              <button
                ref={cancelExitRef}
                type="button"
                className={exitChoice === "cancel" ? "art-button is-focused" : "art-button"}
                onFocus={() => {
                  exitChoiceRef.current = "cancel";
                  setExitChoice("cancel");
                }}
                onClick={cancelExit}
              >
                {t("cancel")}
              </button>
              <button
                ref={trayExitRef}
                type="button"
                className={exitChoice === "tray" ? "art-button is-focused" : "art-button"}
                onFocus={() => {
                  exitChoiceRef.current = "tray";
                  setExitChoice("tray");
                }}
                onClick={() => void sendToTray()}
              >
                {t("exitMinimizeToTray")}
              </button>
              <button
                ref={confirmExitRef}
                type="button"
                className={exitChoice === "exit" ? "art-button is-focused" : "art-button"}
                onFocus={() => {
                  exitChoiceRef.current = "exit";
                  setExitChoice("exit");
                }}
                onClick={() => void confirmExit()}
              >
                {t("exitQuit")}
              </button>
            </div>
            <p className="exit-hint">
              {controllerConnected
                ? t("chooseConfirmCancelGamepad", {
                    confirm: gamepadButtonLabel(0, controllerScheme),
                    cancel: gamepadButtonLabel(1, controllerScheme),
                  })
                : t("chooseConfirmCancelKeyboard")}
            </p>
          </div>
        </div>
      )}

      {shelfMenu !== null && selected && (
        <div className="art-picker exit-overlay">
          <div
            className="exit-panel"
            role="dialog"
            aria-modal="true"
            aria-labelledby="shelf-menu-title"
          >
            <p className="eyebrow">{t("shelfMenuTitle")}</p>
            <h2 id="shelf-menu-title">{selected.title}</h2>
            <div className="exit-actions">
              {shelfMenuEntries.map((entry, entryIndex) => (
                <button
                  key={entry}
                  ref={(element) => {
                    shelfMenuButtonsRef.current[entryIndex] = element;
                  }}
                  type="button"
                  className={
                    shelfMenu === entryIndex
                      ? entry === "uninstall"
                        ? "art-button is-danger is-focused"
                        : "art-button is-focused"
                      : entry === "uninstall"
                        ? "art-button is-danger"
                        : "art-button"
                  }
                  onFocus={() => {
                    shelfMenuRef.current = entryIndex;
                    setShelfMenu(entryIndex);
                  }}
                  onClick={() => confirmShelfMenu(entryIndex)}
                >
                  {t(SHELF_MENU_LABELS[entry])}
                </button>
              ))}
            </div>
            <p className="exit-hint">
              {controllerConnected
                ? t("shelfMenuGamepad", {
                    confirm: gamepadButtonLabel(0, controllerScheme),
                    cancel: gamepadButtonLabel(1, controllerScheme),
                  })
                : t("shelfMenuKeyboard")}
            </p>
          </div>
        </div>
      )}

      {openMenu !== null && discoverySelected && (
        <div className="art-picker exit-overlay">
          <div
            className="exit-panel"
            role="dialog"
            aria-modal="true"
            aria-labelledby="discovery-open-title"
          >
            <p className="eyebrow">{t("modeDiscovery")}</p>
            <h2 id="discovery-open-title">{discoverySelected.title}</h2>
            <div className="exit-actions">
              {openMenuTargets(discoverySelected).map((target, optionIndex) => (
                <button
                  key={target}
                  ref={(element) => {
                    openMenuButtonsRef.current[optionIndex] = element;
                  }}
                  type="button"
                  className={openMenu === optionIndex ? "art-button is-focused" : "art-button"}
                  aria-label={t(OPEN_MENU_ARIA[target], { title: discoverySelected.title })}
                  onFocus={() => {
                    openMenuRef.current = optionIndex;
                    setOpenMenu(optionIndex);
                  }}
                  onClick={() => confirmOpenMenu(optionIndex)}
                >
                  {t(OPEN_MENU_LABELS[target])}
                </button>
              ))}
            </div>
            <p className="exit-hint">
              {controllerConnected
                ? t("discoveryOpenMenuGamepad", {
                    confirm: gamepadButtonLabel(0, controllerScheme),
                    cancel: gamepadButtonLabel(1, controllerScheme),
                  })
                : t("discoveryOpenMenuKeyboard")}
            </p>
          </div>
        </div>
      )}

      {saveSyncDialog && games.some((game) => game.id === saveSyncDialog.gameId) && (
        <SaveSyncDialog
          language={language}
          game={games.find((game) => game.id === saveSyncDialog.gameId)!}
          status={saveSync}
          initialOutcome={saveSyncDialog.outcome}
          inputRef={saveSyncInputRef}
          onClose={closeSaveSync}
          onStatus={setSaveSync}
        />
      )}

      {fileBrowser && (
        <FileBrowser
          language={language}
          controllerConnected={controllerConnected}
          controllerScheme={controllerScheme}
          request={fileBrowser.request}
          inputRef={fileBrowserInputRef}
          onDone={finishFileBrowser}
        />
      )}

      {uninstallOpen && (
        <div className="art-picker exit-overlay">
          <div
            className="exit-panel uninstall-panel"
            role="dialog"
            aria-modal="true"
            aria-labelledby="uninstall-title"
            aria-describedby="uninstall-description"
          >
            <p className="eyebrow">{removeConfirmOpen ? t("removeFromGSpot") : t("manageGame")}</p>
            <h2 id="uninstall-title">
              {removeConfirmOpen
                ? t("removeFromGSpotConfirm", {
                    title:
                      uninstallPlan?.title ??
                      games.find((game) => game.id === uninstallGameIdRef.current)?.title ??
                      t("manageGame"),
                  })
                : t("manageGameTitle", {
                    title:
                      uninstallPlan?.title ??
                      games.find((game) => game.id === uninstallGameIdRef.current)?.title ??
                      t("manageGame"),
                  })}
            </h2>
            <p id="uninstall-description">
              {removeConfirmOpen
                ? t("removeFromShelfDescription")
                : uninstallError ??
                  (uninstallPlan
                    ? uninstallPlan.source === "GOG"
                      ? t("gogUninstallDetail")
                      : uninstallPlan.source === "Steam"
                        ? t("steamUninstallDetail")
                        : uninstallPlan.source === "Epic Games"
                          ? t("epicUninstallDetail")
                          : uninstallPlan.quiet
                            ? t("quietUninstallDetail")
                            : t("interactiveUninstallDetail")
                    : t("checkingUninstaller"))}
            </p>
            {!removeConfirmOpen && <p>{t("removeFromShelfDescription")}</p>}
            {!removeConfirmOpen && uninstallPlan && (
              <dl className="uninstall-details">
                <div>
                  <dt>{t("source")}</dt>
                  <dd>{uninstallPlan.source}</dd>
                </div>
                <div>
                  <dt>{t("uninstaller")}</dt>
                  <dd>{uninstallPlan.command}</dd>
                </div>
                <div>
                  <dt>{t("mode")}</dt>
                  <dd>{uninstallPlan.quiet ? t("silent") : t("interactive")}</dd>
                </div>
              </dl>
            )}
            <div className="exit-actions">
              <button
                ref={cancelUninstallRef}
                type="button"
                className={uninstallChoice === "cancel" ? "art-button is-focused" : "art-button"}
                disabled={uninstallBusy}
                onFocus={() => {
                  uninstallChoiceRef.current = "cancel";
                  setUninstallChoice("cancel");
                }}
                onClick={removeConfirmOpen ? cancelRemoveConfirmation : closeUninstall}
              >
                {t("cancel")}
              </button>
              <button
                ref={removeFromShelfRef}
                type="button"
                className={uninstallChoice === "remove" ? "art-button is-focused" : "art-button"}
                disabled={uninstallBusy}
                onFocus={() => {
                  uninstallChoiceRef.current = "remove";
                  setUninstallChoice("remove");
                }}
                onClick={() => {
                  if (removeConfirmOpen) void confirmRemoveFromShelf();
                  else openRemoveConfirmation();
                }}
              >
                {t("removeFromGSpot")}
              </button>
              {!removeConfirmOpen && (
                <button
                  ref={confirmUninstallRef}
                  type="button"
                  className={uninstallChoice === "uninstall" ? "art-button is-danger is-focused" : "art-button is-danger"}
                  disabled={!uninstallPlan || Boolean(uninstallError) || uninstallBusy}
                  onFocus={() => {
                    uninstallChoiceRef.current = "uninstall";
                    setUninstallChoice("uninstall");
                  }}
                  onClick={() => void confirmUninstall()}
                >
                  {uninstallBusy
                    ? t("uninstalling")
                    : uninstallPlan?.quiet
                      ? t("uninstallSilently")
                      : t("uninstall")}
                </button>
              )}
            </div>
            <p className="exit-hint">
              {removeBusy
                ? t("waitingRemoval")
                : uninstallBusy
                  ? t("waitingUninstaller")
                : controllerConnected
                  ? t("chooseConfirmCancelGamepad", {
                      confirm: gamepadButtonLabel(0, controllerScheme),
                      cancel: gamepadButtonLabel(1, controllerScheme),
                    })
                  : t("chooseConfirmCancelKeyboard")}
            </p>
          </div>
        </div>
      )}

      {picker && (
        <div className="art-picker" role="dialog" aria-label={t("coverArt")} aria-modal="true">
          <div className="art-panel">
            <header className="art-head">
              <div>
                <p className="eyebrow">{picker.loading ? t("searching") : t("coverArt")}</p>
                <h2>{pickerGame?.title ?? t("coverArt")}</h2>
              </div>
              <button
                type="button"
                className="art-close"
                onClick={(event) => {
                  event.stopPropagation();
                  setPicker(null);
                }}
              >
                {t("close")}
              </button>
            </header>

            {picker.error && <p className="art-note is-error">{picker.error}</p>}
            {!picker.error && picker.loading && <p className="art-note">{t("lookingForArt")}</p>}
            {!picker.error && !picker.loading && picker.candidates.length === 0 && (
              <p className="art-note">{picker.note ? messageFor(new Error(picker.note)) : t("noCoverArt")}</p>
            )}

            {picker.candidates.length > 0 && (
              <div className="art-browser">
                <div className="art-preview">
                  {picker.candidates[picker.index] ? (
                    <>
                      <img
                        src={picker.candidates[picker.index].fullUrl}
                        alt=""
                        loading="lazy"
                      />
                      <p className="art-preview-meta">
                        {picker.candidates[picker.index].source === "steamgriddb" ? "SteamGridDB" : "Steam"}
                        {picker.candidates[picker.index].author
                          ? ` · ${picker.candidates[picker.index].author}`
                          : ""}
                      </p>
                    </>
                  ) : (
                    <div className="art-preview-empty">{t("noPreview")}</div>
                  )}
                </div>
                <div className="art-strip" role="listbox" aria-label={t("coverArtChoices")}>
                  {picker.candidates.map((candidate, artIndex) => (
                    <button
                      key={candidate.id}
                      ref={(node) => {
                        artChoiceRefs.current[artIndex] = node;
                      }}
                      type="button"
                      role="option"
                      aria-selected={artIndex === picker.index}
                      className={artIndex === picker.index ? "art-choice is-focused" : "art-choice"}
                      onMouseEnter={() =>
                        setPicker((current) => (current ? { ...current, index: artIndex } : current))
                      }
                      onFocus={() =>
                        setPicker((current) => (current ? { ...current, index: artIndex } : current))
                      }
                      onClick={(event) => {
                        event.stopPropagation();
                        void chooseArt(artIndex);
                      }}
                    >
                      <img src={candidate.thumbUrl} alt="" loading="lazy" />
                      <span className="art-source">
                        {candidate.source === "steamgriddb" ? "SteamGridDB" : "Steam"}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            <footer className="art-actions">
              <button
                type="button"
                className="art-button"
                disabled={picker.loading || picker.candidates.length === 0}
                onClick={() => void chooseArt()}
              >
                {t("useThisArt")}
              </button>
              {pickerHasArt && (
                <button
                  type="button"
                  className="art-button is-quiet"
                  disabled={picker.loading}
                  onClick={() => void removeArt()}
                >
                  {t("removeArt")}
                </button>
              )}
              {!picker.keyConfigured && (
                <span className="art-note">{t("addKeyForMoreArt")}</span>
              )}
            </footer>
            <p className="art-hint">
              {controllerConnected
                  ? t("pickerControllerHint", {
                      confirm: gamepadButtonLabel(0, controllerScheme),
                      remove: gamepadButtonLabel(2, controllerScheme),
                      cancel: gamepadButtonLabel(1, controllerScheme),
                    })
                : t("pickerKeyboardHint")}
            </p>
          </div>
        </div>
      )}

      {toast && (
        <p className="toast" role="status">
          {toast}
        </p>
      )}
    </main>
  );
}
