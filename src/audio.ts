import type { ThemeName } from "./types";

export type BgmTrack = {
  id: string;
  label: string;
  src: string;
};

export type AudioPreferences = {
  bgmEnabled: boolean;
  sfxEnabled: boolean;
  selectedBgmTracks: Record<ThemeName, string[]>;
};

const STORAGE_KEY = "g-spot-audio-preferences-v1";

export const BGM_TRACKS: Record<ThemeName, BgmTrack[]> = {
  night: [
    { id: "night-epic-a", label: "Heroic Overture", src: "night-epic-a.mp3" },
    { id: "night-epic-b", label: "Rising Horizon", src: "night-epic-b.mp3" },
  ],
  skeu: [{ id: "physical-arcade", label: "Arcade Lounge", src: "physical-bgm.mp3" }],
  famicom: [{ id: "famicom-chiptune", label: "Pixel Parade", src: "famicom-bgm.mp3" }],
};

const SWITCH_SFX: Record<ThemeName, string[]> = {
  night: ["night-switch.mp3"],
  skeu: ["physical-switch.mp3"],
  famicom: ["famicom-switch-a.mp3", "famicom-switch-b.mp3"],
};

const DEFAULT_PREFERENCES: AudioPreferences = {
  bgmEnabled: true,
  sfxEnabled: true,
  selectedBgmTracks: {
    night: ["night-epic-a"],
    skeu: ["physical-arcade"],
    famicom: ["famicom-chiptune"],
  },
};

function isTheme(value: string): value is ThemeName {
  return value === "night" || value === "skeu" || value === "famicom";
}

export function readAudioPreferences(): AudioPreferences {
  if (typeof window === "undefined") return DEFAULT_PREFERENCES;
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (!stored) return DEFAULT_PREFERENCES;
    const parsed: unknown = JSON.parse(stored);
    if (!parsed || typeof parsed !== "object") return DEFAULT_PREFERENCES;
    const value = parsed as Partial<AudioPreferences>;
    const selectedBgmTracks = { ...DEFAULT_PREFERENCES.selectedBgmTracks };
    if (value.selectedBgmTracks && typeof value.selectedBgmTracks === "object") {
      for (const [theme, trackIds] of Object.entries(value.selectedBgmTracks)) {
        if (!isTheme(theme) || !Array.isArray(trackIds)) continue;
        const validIds = new Set(BGM_TRACKS[theme].map((track) => track.id));
        const validSelection = trackIds.filter(
          (trackId): trackId is string => typeof trackId === "string" && validIds.has(trackId),
        );
        selectedBgmTracks[theme] =
          validSelection.length === 0 && trackIds.length > 0
            ? [...DEFAULT_PREFERENCES.selectedBgmTracks[theme]]
            : validSelection;
      }
    }
    return {
      bgmEnabled: typeof value.bgmEnabled === "boolean" ? value.bgmEnabled : true,
      sfxEnabled: typeof value.sfxEnabled === "boolean" ? value.sfxEnabled : true,
      selectedBgmTracks,
    };
  } catch {
    return DEFAULT_PREFERENCES;
  }
}

export function saveAudioPreferences(preferences: AudioPreferences): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(preferences));
  } catch {
    // Audio preferences are best-effort when storage is unavailable.
  }
}

let bgm: HTMLAudioElement | null = null;
let sfx: HTMLAudioElement | null = null;
let activeTrackIds: string[] = [];
let activeTheme: ThemeName | null = null;
let activeTrackIndex = 0;
let sfxIndex = 0;
let audioSuspended = false;

function audioPath(filename: string): string {
  return `${import.meta.env.BASE_URL}audio/${filename}`;
}

function getBgm(): HTMLAudioElement | null {
  if (typeof window === "undefined" || typeof Audio === "undefined") return null;
  if (!bgm) {
    bgm = new Audio();
    bgm.volume = 0.18;
    bgm.addEventListener("ended", advanceTrack);
  }
  return bgm;
}

function advanceTrack(): void {
  const player = getBgm();
  if (!player || audioSuspended || activeTrackIds.length === 0 || !activeTheme) return;
  activeTrackIndex = (activeTrackIndex + 1) % activeTrackIds.length;
  const track = BGM_TRACKS[activeTheme].find((candidate) => candidate.id === activeTrackIds[activeTrackIndex]);
  if (!track) return;
  player.src = audioPath(track.src);
  player.loop = activeTrackIds.length === 1;
  void player.play().catch(() => {});
}

export function syncBgm(theme: ThemeName, preferences: AudioPreferences): void {
  const player = getBgm();
  if (!player) return;
  if (audioSuspended) {
    player.pause();
    return;
  }
  const tracks = BGM_TRACKS[theme].filter((track) => preferences.selectedBgmTracks[theme]?.includes(track.id));
  activeTheme = theme;
  activeTrackIds = tracks.map((track) => track.id);

  if (!preferences.bgmEnabled || tracks.length === 0 || document.hidden) {
    player.pause();
    return;
  }

  const existingIndex = tracks.findIndex((track) => player.src.endsWith(audioPath(track.src)));
  activeTrackIndex = existingIndex >= 0 ? existingIndex : 0;
  const track = tracks[activeTrackIndex];
  if (!track) return;
  const trackUrl = audioPath(track.src);
  if (!player.src.endsWith(trackUrl)) player.src = trackUrl;
  player.loop = tracks.length === 1;
  void player.play().catch(() => {});
}

export function playSwitchSfx(theme: ThemeName, preferences: AudioPreferences): void {
  syncBgm(theme, preferences);
  if (!preferences.sfxEnabled || audioSuspended || document.hidden) return;
  const files = SWITCH_SFX[theme];
  const filename = files[sfxIndex++ % files.length];
  if (!sfx) {
    sfx = new Audio();
    sfx.volume = 0.32;
  }
  sfx.src = audioPath(filename ?? files[0] ?? "");
  sfx.currentTime = 0;
  void sfx.play().catch(() => {});
}

export function pauseThemeAudio(suspend = false): void {
  if (suspend) audioSuspended = true;
  bgm?.pause();
  sfx?.pause();
}

export function resumeThemeAudio(theme: ThemeName, preferences: AudioPreferences): void {
  audioSuspended = false;
  syncBgm(theme, preferences);
}
