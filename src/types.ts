export type Game = {
  id: string;
  source: GameSource;
  title: string;
  developer: string;
  blurb: string;
  exe: string;
  accent: string;
  artworkPath: string | null;
  artworkCredit: string | null;
  ready: boolean;
  dlcCount: number;
};

export type GameSource = "steam" | "epic" | "gog" | "custom";
export type ThemeName = "night" | "skeu" | "famicom";
export type Language = "en" | "vi";
export type ControllerScheme = "playstation" | "xbox" | "nintendo";
export type PlatformInfo = {
  os: "windows" | "linux" | "macos";
  targetTypes: string[];
  keepDisplayAwake: boolean;
  padMouse: boolean;
  discovery: boolean;
  downloads: boolean;
};

export type DiscoveryStatus = "ready" | "noMatches" | "unclassified" | "unsupported";
export type DiscoveryLevel = "minimum" | "recommended";
/// Where a Discovery game can be opened: its GOG store page, a search for its
/// name on appnetica.com or fitgirl-repacks.site, or the FitGirl repack
/// download (which replaces the FitGirl search when the catalog has a magnet).
export type DiscoveryLink = "store" | "appnetica" | "fitgirl" | "download";
export type DiscoveryCheckKind = "os" | "cpu" | "gpu" | "ram";

/// One checklist row. Values are a tier, GB or a Windows version by `kind`.
export type DiscoveryCheck = {
  kind: DiscoveryCheckKind;
  minimum: number;
  recommended: number | null;
  detected: number;
  recommendedMet: boolean;
  estimated: boolean;
  /// Where this row sits on its bar, in thousandths of the bar's width.
  bar: { fill: number; minimum: number; recommended: number | null };
};

export type DiscoveryGame = {
  id: string;
  title: string;
  developer: string;
  blurb: string;
  accent: string;
  steamAppId: string;
  gogId: string;
  coverUrl: string;
  /// The game has a GOG store page to open.
  hasStorePage: boolean;
  /// The bundled catalog carries a FitGirl repack magnet for this game.
  hasMagnet: boolean;
  genres: string[];
  /// The store lists controller support (GOG has one tag; full or partial is not stated).
  controller: boolean;
  level: DiscoveryLevel;
  checks: DiscoveryCheck[];
};

export type DiscoveryHardware = {
  cpu: string;
  gpu: string;
  ramGb: number;
  windows: number;
  cpuTier: number | null;
  gpuTier: number | null;
  cpuEstimated: boolean;
  gpuEstimated: boolean;
};

export type DiscoverySnapshot = {
  status: DiscoveryStatus;
  hardware: DiscoveryHardware | null;
  games: DiscoveryGame[];
  hiddenCount: number;
  /** Catalog games left out because they are already installed. */
  installedCount: number;
  genreFilteredCount: number;
  catalogRevision: number;
};

/// What the Discovery screen loads: the saved setup plus the matched catalog.
/// The snapshot is not narrowed by genre; the UI applies `selectedGenres`.
export type DiscoveryState = {
  setupDone: boolean;
  selectedGenres: string[];
  /// Only games with controller support are shown. On unless turned off.
  controllerOnly: boolean;
  allGenres: string[];
  snapshot: DiscoverySnapshot;
};

export type AppMode = "local" | "discovery";

/// Who owns the controller Home button (Windows). `available` decides whether
/// the Settings row is shown.
export type HomeButtonStatus = {
  available: boolean;
  takeover: boolean;
  gameBarOwns: boolean;
  steamRunning: boolean;
};

/// In-app update phase from `update.rs`. Tagged by `kind`.
export type UpdatePhase =
  | { kind: "unsupported"; reason: "debugBuild" | "notConfigured" | "packageManaged" }
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "upToDate" }
  | { kind: "available"; version: string; notes: string | null }
  | { kind: "downloading"; percent: number | null }
  | { kind: "installing" }
  | { kind: "failed"; reason: "check" | "download" | "blocked" | "install" };

export type UpdateStatus = {
  phase: UpdatePhase;
  currentVersion: string;
  checkOnLaunch: boolean;
};

export type Shelf = {
  games: Game[];
  lastId: string | null;
  theme: ThemeName;
  hideCoverLabels: boolean;
  keepDisplayAwake: boolean;
  alwaysAnimate: boolean;
  padMouse: boolean;
  controllerScheme: ControllerScheme;
  language: Language;
};

export type GameDraft = Omit<Game, "source" | "ready" | "artworkPath" | "artworkCredit" | "dlcCount">;

export type ArtSource = "steam" | "steamgriddb";

export type ArtCandidate = {
  id: string;
  source: ArtSource;
  thumbUrl: string;
  fullUrl: string;
  width: number;
  height: number;
  author: string | null;
  style: string | null;
};

export type ArtSearch = {
  candidates: ArtCandidate[];
  steamAppId: string | null;
  keyConfigured: boolean;
  note: string | null;
};

export type UninstallPlan = {
  gameId: string;
  title: string;
  source: string;
  command: string;
  arguments: string[];
  quiet: boolean;
  detail: string;
};

export type UninstallOutcome = {
  shelf: Shelf;
  message: string;
};

/// A download job's lifecycle state. The keys are the Rust `JobState` keys,
/// which double as the i18n keys.
export type DownloadJobState =
  | "queued"
  | "fetchingMetadata"
  | "downloading"
  | "paused"
  | "stalled"
  | "installing"
  | "installed"
  | "error";

/// One repack download, as `downloads.rs` sees it.
export type DownloadJob = {
  gameId: string;
  title: string;
  state: DownloadJobState;
  /// 0–1; 0 while the total size is unknown.
  progress: number;
  downloadedBytes: number;
  totalBytes: number;
  speedBytes: number;
  error: string | null;
  installDir: string;
  stagingDir: string;
  installedExe: string | null;
};

export type DownloadsStatus = {
  jobs: DownloadJob[];
};

/// One executable in an installed game's folder, for re-picking.
export type ExeChoice = {
  name: string;
  path: string;
  size: number;
};
