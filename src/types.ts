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
};

/// Who owns the controller Home button (Windows). `available` decides whether
/// the Settings row is shown.
export type HomeButtonStatus = {
  available: boolean;
  takeover: boolean;
  gameBarOwns: boolean;
  steamRunning: boolean;
};

export type Shelf = {
  games: Game[];
  lastId: string | null;
  theme: ThemeName;
  hideCoverLabels: boolean;
  keepDisplayAwake: boolean;
  alwaysAnimate: boolean;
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
