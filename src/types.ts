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
};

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
