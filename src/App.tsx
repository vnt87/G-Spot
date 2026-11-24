import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import Settings from "./Settings";
import {
  applyArtwork,
  artworkImage,
  clearArtwork,
  draftFromPath,
  isDesktop,
  launchGame,
  loadShelf,
  pickProgram,
  rememberGame,
  saveShelf,
  saveSteamGridDbKey,
  saveTheme,
  scanInstalledGames,
  searchArtwork,
  steamGridDbStatus,
  toDraft,
} from "./shelf";
import type { ArtCandidate, Game, ThemeName } from "./types";
import "./App.css";

const ADD_ACCENT = "#F0B429";
const PICKER_COLUMNS = 4;

type Picker = {
  gameId: string;
  loading: boolean;
  candidates: ArtCandidate[];
  index: number;
  note: string | null;
  keyConfigured: boolean;
  error: string | null;
};

function inkFor(hex: string): string {
  const value = Number.parseInt(hex.slice(1), 16);
  if (!Number.isFinite(value)) return "#fffaf3";
  const red = (value >> 16) & 255;
  const green = (value >> 8) & 255;
  const blue = value & 255;
  const luminance = (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
  return luminance > 0.62 ? "#1a140f" : "#fffaf3";
}

function markFor(title: string): string {
  return Array.from(title)[0] ?? "•";
}

function messageFor(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function Clock() {
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 15000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <time dateTime={now.toISOString()} className="clock">
      {now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}
    </time>
  );
}

export default function App() {
  const desktop = isDesktop();
  const [games, setGames] = useState<Game[]>([]);
  const [index, setIndex] = useState(0);
  const [loaded, setLoaded] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [screen, setScreen] = useState<"shelf" | "settings">("shelf");
  const [theme, setTheme] = useState<ThemeName>("night");
  const [settingsRow, setSettingsRow] = useState(0);
  const [sgdbConfigured, setSgdbConfigured] = useState(false);
  const [art, setArt] = useState<Record<string, string>>({});
  const [picker, setPicker] = useState<Picker | null>(null);
  const shelfRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const gamesRef = useRef(games);
  const indexRef = useRef(index);
  const toastTimer = useRef(0);
  const activateRef = useRef<() => void>(() => {});
  const screenRef = useRef(screen);
  const themeRef = useRef(theme);
  const settingsButtonRef = useRef<HTMLButtonElement>(null);
  const settingsWasOpen = useRef(false);
  const rowRef = useRef(settingsRow);
  const pickerRef = useRef<Picker | null>(picker);
  const requestedArt = useRef(new Set<string>());
  const scanPromise = useRef<Promise<number> | null>(null);
  gamesRef.current = games;
  indexRef.current = index;
  screenRef.current = screen;
  themeRef.current = theme;
  rowRef.current = settingsRow;
  pickerRef.current = picker;

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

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

  const scanLaunchers = useCallback(
    async (notifyWhenEmpty = true): Promise<number> => {
      if (!desktop) {
        if (notifyWhenEmpty) showToast("Launcher scanning runs in the desktop app.");
        return 0;
      }
      if (scanPromise.current) return scanPromise.current;

      const operation = (async () => {
        const discovered = await scanInstalledGames();
        const currentGames = gamesRef.current;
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
          if (notifyWhenEmpty) showToast("No new Steam, Epic, or GOG games found.");
          return 0;
        }

        const selectedId = currentGames[indexRef.current]?.id;
        const shelf = await saveShelf([...currentGames.map(toDraft), ...additions]);
        applyShelf(shelf.games, selectedId);
        showToast(`Added ${additions.length} new game${additions.length === 1 ? "" : "s"} from your launchers.`);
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
    [applyShelf, desktop, showToast],
  );

  useEffect(() => {
    let cancelled = false;
    loadShelf()
      .then((shelf) => {
        if (cancelled) return;
        gamesRef.current = shelf.games;
        setGames(shelf.games);
        setTheme(shelf.theme);
        const found = shelf.lastId ? shelf.games.findIndex((game) => game.id === shelf.lastId) : 0;
        setIndex(found >= 0 ? found : 0);
        setLoaded(true);
        void scanLaunchers(false);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setLoaded(true);
        showToast(messageFor(error));
      });
    return () => {
      cancelled = true;
    };
  }, [scanLaunchers, showToast]);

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

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    if (screen === "settings") {
      settingsWasOpen.current = true;
      return;
    }
    if (settingsWasOpen.current) {
      settingsWasOpen.current = false;
      settingsButtonRef.current?.focus({ preventScroll: true });
    }
  }, [screen]);

  const openSettings = useCallback(() => {
    screenRef.current = "settings";
    rowRef.current = 0;
    setScreen("settings");
    setSettingsRow(0);
    void steamGridDbStatus()
      .then(setSgdbConfigured)
      .catch(() => {});
  }, []);

  const closeSettings = useCallback(() => {
    screenRef.current = "shelf";
    setScreen("shelf");
  }, []);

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

  const focusSettingsRow = useCallback((row: number) => {
    rowRef.current = row;
    setSettingsRow(row);
    const target =
      row === 0
        ? `theme-${themeRef.current}`
        : row === 1
          ? "sgdb-key"
          : row === 2
            ? "scan-launchers"
            : "settings-done";
    document.getElementById(target)?.focus();
  }, []);

  const saveKey = useCallback(
    async (key: string): Promise<boolean> => {
      try {
        const configured = await saveSteamGridDbKey(key);
        setSgdbConfigured(configured);
        showToast(configured ? "SteamGridDB key saved." : "SteamGridDB key removed.");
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
      showToast("SteamGridDB key removed.");
      return configured;
    } catch (error: unknown) {
      showToast(messageFor(error));
      return false;
    }
  }, [showToast]);

  const move = useCallback((delta: number) => {
    const last = gamesRef.current.length;
    const current = indexRef.current;
    let next = current + delta;
    if (next < 0) next = last;
    else if (next > last) next = 0;
    indexRef.current = next;
    setIndex(next);
  }, []);

  const persist = useCallback(
    async (drafts: ReturnType<typeof toDraft>[], preferId: string) => {
      const shelf = await saveShelf(drafts);
      applyShelf(shelf.games, preferId);
    },
    [applyShelf],
  );

  const activate = useCallback(async () => {
    const currentGames = gamesRef.current;
    const currentIndex = indexRef.current;
    const game = currentGames[currentIndex];

    if (!game) {
      if (!desktop) {
        const added = {
          id: crypto.randomUUID(),
          title: "New game",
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
      } catch (error: unknown) {
        showToast(messageFor(error));
      }
      return;
    }

    if (!desktop) {
      showToast("Browser preview. Run the desktop app to link and launch games.");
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
  }, [desktop, persist, showToast]);

  useEffect(() => {
    activateRef.current = () => {
      void activate();
    };
  }, [activate]);

  const openArtPicker = useCallback(async () => {
    const game = gamesRef.current[indexRef.current];
    if (!game) return;
    if (!desktop) {
      showToast("Cover art search runs in the desktop app.");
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

  const movePicker = useCallback((deltaX: number, deltaY: number) => {
    setPicker((current) => {
      if (!current || current.candidates.length === 0) return current;
      const last = current.candidates.length - 1;
      let next = current.index;
      if (deltaX) next += deltaX;
      if (deltaY) next += deltaY * PICKER_COLUMNS;
      next = Math.max(0, Math.min(last, next));
      return next === current.index ? current : { ...current, index: next };
    });
  }, []);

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
      showToast("Cover art saved.");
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
      showToast("Cover art removed.");
    } catch (error: unknown) {
      setPicker((active) => (active ? { ...active, loading: false, error: messageFor(error) } : active));
    }
  }, [showToast]);

  useEffect(() => {
    const chooseRow = (row: number) => {
      focusSettingsRow(row);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "F11" && isDesktop()) {
        event.preventDefault();
        void import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
          const windowHandle = getCurrentWindow();
          await windowHandle.setFullscreen(!(await windowHandle.isFullscreen()));
        });
        return;
      }

      if (pickerRef.current) {
        if (event.key === "ArrowLeft") {
          event.preventDefault();
          movePicker(-1, 0);
        } else if (event.key === "ArrowRight") {
          event.preventDefault();
          movePicker(1, 0);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          movePicker(0, -1);
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          movePicker(0, 1);
        } else if (event.key === "Enter") {
          event.preventDefault();
          void chooseArt();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          setPicker(null);
        }
        return;
      }

      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
        if (event.key === "Escape") closeSettings();
        else if (
          screenRef.current === "settings" &&
          target.tagName === "INPUT" &&
          (event.key === "ArrowUp" || event.key === "ArrowDown")
        ) {
          event.preventDefault();
          focusSettingsRow(
            event.key === "ArrowUp"
              ? Math.max(0, rowRef.current - 1)
              : Math.min(3, rowRef.current + 1),
          );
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
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          chooseRow(Math.max(0, rowRef.current - 1));
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          chooseRow(Math.min(3, rowRef.current + 1));
        } else if (event.key === "Enter") {
          event.preventDefault();
          if (rowRef.current === 0) nudgeTheme(1);
          else if (rowRef.current === 1) document.getElementById("sgdb-key")?.focus();
          else if (rowRef.current === 2) document.getElementById("scan-launchers")?.click();
          else closeSettings();
        } else if (event.key === "Escape" || event.key === "Backspace") {
          event.preventDefault();
          closeSettings();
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
        openSettings();
      } else if (event.key === "Enter") {
        event.preventDefault();
        activateRef.current();
      } else if (event.key === "c" || event.key === "C") {
        event.preventDefault();
        void openArtPicker();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [chooseArt, closeSettings, focusSettingsRow, move, movePicker, nudgeTheme, openArtPicker, openSettings]);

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

    const loop = (now: number) => {
      if (!document.hidden) {
        let left = false;
        let right = false;
        let up = false;
        let down = false;
        let buttonA = false;
        let buttonB = false;
        let buttonY = false;
        let start = false;
        for (const pad of navigator.getGamepads()) {
          if (!pad) continue;
          left = left || Boolean(pad.buttons[14]?.pressed) || pad.axes[0] < -0.55;
          right = right || Boolean(pad.buttons[15]?.pressed) || pad.axes[0] > 0.55;
          up = up || Boolean(pad.buttons[12]?.pressed) || pad.axes[1] < -0.55;
          down = down || Boolean(pad.buttons[13]?.pressed) || pad.axes[1] > 0.55;
          buttonA = buttonA || Boolean(pad.buttons[0]?.pressed);
          buttonB = buttonB || Boolean(pad.buttons[1]?.pressed);
          buttonY = buttonY || Boolean(pad.buttons[3]?.pressed);
          start = start || Boolean(pad.buttons[9]?.pressed);
        }
        if (pickerRef.current) {
          held.clear();
          if (left && !previousLeft) movePicker(-1, 0);
          if (right && !previousRight) movePicker(1, 0);
          if (up && !previousUp) movePicker(0, -1);
          if (down && !previousDown) movePicker(0, 1);
          if (buttonA && !previousA) void chooseArt();
          if (buttonB && !previousB) setPicker(null);
          if (buttonY && !previousY) setPicker(null);
        } else if (screenRef.current === "settings") {
          held.clear();
          if (left && !previousLeft && rowRef.current === 0) nudgeTheme(-1);
          if (right && !previousRight && rowRef.current === 0) nudgeTheme(1);
          if (up && !previousUp) {
            focusSettingsRow(Math.max(0, rowRef.current - 1));
          }
          if (down && !previousDown) {
            focusSettingsRow(Math.min(3, rowRef.current + 1));
          }
          if (buttonB && !previousB) closeSettings();
          if (start && !previousStart) closeSettings();
          if (buttonA && !previousA) {
            if (rowRef.current === 0) nudgeTheme(1);
            else if (rowRef.current === 1) document.getElementById("sgdb-key")?.focus();
            else if (rowRef.current === 2) document.getElementById("scan-launchers")?.click();
            else closeSettings();
          }
        } else {
          press(left && !right, "left", now, () => move(-1));
          press(right && !left, "right", now, () => move(1));
          if (buttonA && !previousA) activateRef.current();
          if (buttonY && !previousY) void openArtPicker();
          if ((up && !previousUp) || (start && !previousStart)) openSettings();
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
      }
      frame = window.requestAnimationFrame(loop);
    };

    frame = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(frame);
  }, [chooseArt, closeSettings, focusSettingsRow, move, movePicker, nudgeTheme, openArtPicker, openSettings]);

  useLayoutEffect(() => {
    const shelf = shelfRef.current;
    const track = trackRef.current;
    if (!shelf || !track) return;

    const place = () => {
      const card = track.querySelector<HTMLElement>("[data-active='true']");
      if (!card) return;
      const delta = shelf.clientWidth / 2 - (card.offsetLeft + card.offsetWidth / 2);
      track.style.transform = `translate3d(${delta}px, 0, 0)`;
    };

    place();
    const frame = window.requestAnimationFrame(() => track.classList.add("is-settled"));
    const observer = new ResizeObserver(place);
    observer.observe(shelf);
    return () => {
      window.cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [index, games, loaded]);

  const selected = games[index];
  const adding = !selected;
  const accent = selected?.accent ?? ADD_ACCENT;
  const actionLabel = starting ? "Starting" : selected ? (selected.ready ? "Play" : "Link a program") : "Add";
  const statusLabel = !selected ? "Pick an .exe or a shortcut" : selected.ready ? "On this PC" : selected.exe ? "Program missing" : "Not linked yet";

  const settingsOpen = screen === "settings";
  const pickerGame = picker ? games.find((game) => game.id === picker.gameId) ?? null : null;
  const pickerHasArt = pickerGame ? Boolean(art[pickerGame.id] ?? pickerGame.artworkPath) : false;

  return (
    <main className={settingsOpen ? "shell is-settings" : "shell"} style={{ "--glow": accent } as CSSProperties}>
      <div className="glow" />
      <header className="top">
        <div className="brand">
          <img className="brand-logo" src="/g-spot-logo.svg" alt="" aria-hidden="true" />
          <span className="wordmark">G-Spot</span>
          {!desktop && <span className="preview-flag">Browser preview</span>}
        </div>
        <div className="top-tools">
          <button
            ref={settingsButtonRef}
            type="button"
            className={settingsOpen ? "menu-button is-open" : "menu-button"}
            aria-expanded={settingsOpen}
            aria-controls={settingsOpen ? "settings-panel" : undefined}
            aria-label={settingsOpen ? "Close settings" : "Open settings"}
            onClick={() => (settingsOpen ? closeSettings() : openSettings())}
          >
            Settings
          </button>
          <Clock />
        </div>
      </header>

      <section
        className="hero"
        onClick={() => {
          if (!settingsOpen) activateRef.current();
        }}
        aria-live={settingsOpen ? undefined : "polite"}
      >
        {settingsOpen ? (
          <Settings
            theme={theme}
            row={settingsRow}
            sgdbConfigured={sgdbConfigured}
            onTheme={applyTheme}
            onRow={(row) => {
              rowRef.current = row;
              setSettingsRow(row);
            }}
            onClose={closeSettings}
            onSaveKey={saveKey}
            onClearKey={clearKey}
            onScan={() => scanLaunchers(true)}
          />
        ) : (
          loaded && (
            <div className="hero-copy" key={selected?.id ?? "add"}>
              {(selected?.developer || adding) && <p className="eyebrow">{selected?.developer || "Shelf"}</p>}
              <h1>{selected?.title ?? "Add a game"}</h1>
              {(selected?.blurb || adding) && (
                <p className="blurb">
                  {selected?.blurb || "Pick an .exe or a shortcut. It joins the row, ready for the couch."}
                </p>
              )}
              <p className="status">{statusLabel}</p>
              {selected?.artworkCredit && <p className="credit">{selected.artworkCredit}</p>}
            </div>
          )
        )}
      </section>

      <div className="shelf" ref={shelfRef} aria-hidden={settingsOpen} inert={settingsOpen}>
        <div
          className="track"
          ref={trackRef}
          role="listbox"
          aria-label="Games"
          aria-activedescendant={selected ? `game-${selected.id}` : "game-add"}
        >
          {games.map((game, gameIndex) => (
            <article
              key={game.id}
              id={`game-${game.id}`}
              role="option"
              aria-selected={gameIndex === index}
              data-active={gameIndex === index}
              className={[
                "card",
                gameIndex === index ? "is-focused" : "",
                art[game.id] ? "has-art" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              style={{ "--accent": game.accent, "--ink": inkFor(game.accent) } as CSSProperties}
              onClick={(event) => {
                event.stopPropagation();
                if (gameIndex === index) activateRef.current();
                else setIndex(gameIndex);
              }}
            >
              <span className="card-index">{String(gameIndex + 1).padStart(2, "0")}</span>
              {!game.ready && <span className="card-pill">Link</span>}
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
          ))}
          <article
            id="game-add"
            role="option"
            aria-selected={adding}
            data-active={adding}
            className={adding ? "card is-add is-focused" : "card is-add"}
            onClick={(event) => {
              event.stopPropagation();
              if (adding) activateRef.current();
              else setIndex(games.length);
            }}
          >
            <span className="plus" aria-hidden="true" />
            <h2>Add</h2>
          </article>
        </div>
      </div>

      <footer className="hints" aria-label={settingsOpen ? "Settings controls" : "Shelf controls"}>
        {settingsOpen ? (
          <>
            <p>
              <kbd>←</kbd>
              <kbd>→</kbd>
              <span>Choose</span>
            </p>
            <p>
              <kbd>↑</kbd>
              <kbd>↓</kbd>
              <span>Move</span>
            </p>
            <p>
              <kbd>B</kbd>
              <span>Back</span>
            </p>
          </>
        ) : (
          <>
            <p>
              <kbd>←</kbd>
              <kbd>→</kbd>
              <span>Move</span>
            </p>
            <p>
              <kbd>A</kbd>
              <kbd>Enter</kbd>
              <span>{actionLabel}</span>
            </p>
            {selected && (
              <p>
                <kbd>C</kbd>
                <kbd>Y</kbd>
                <span>Cover art</span>
              </p>
            )}
            <p>
              <kbd>↑</kbd>
              <span>Settings</span>
            </p>
          </>
        )}
        <p className="hint-quiet">
          <kbd>F11</kbd>
          <span>Full screen</span>
        </p>
      </footer>

      {picker && (
        <div className="art-picker" role="dialog" aria-label="Cover art" aria-modal="true">
          <div className="art-panel">
            <header className="art-head">
              <div>
                <p className="eyebrow">{picker.loading ? "Searching" : "Cover art"}</p>
                <h2>{pickerGame?.title ?? "Cover art"}</h2>
              </div>
              <button
                type="button"
                className="art-close"
                onClick={(event) => {
                  event.stopPropagation();
                  setPicker(null);
                }}
              >
                Close
              </button>
            </header>

            {picker.error && <p className="art-note is-error">{picker.error}</p>}
            {!picker.error && picker.loading && <p className="art-note">Looking for cover art…</p>}
            {!picker.error && !picker.loading && picker.candidates.length === 0 && (
              <p className="art-note">{picker.note ?? "No cover art found for this game."}</p>
            )}

            {picker.candidates.length > 0 && (
              <div className="art-grid" role="listbox" aria-label="Cover art choices">
                {picker.candidates.map((candidate, artIndex) => (
                  <button
                    key={candidate.id}
                    type="button"
                    role="option"
                    aria-selected={artIndex === picker.index}
                    className={artIndex === picker.index ? "art-choice is-focused" : "art-choice"}
                    onMouseEnter={() =>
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
            )}

            <footer className="art-actions">
              <button
                type="button"
                className="art-button"
                disabled={picker.loading || picker.candidates.length === 0}
                onClick={() => void chooseArt()}
              >
                Use this art
              </button>
              {pickerHasArt && (
                <button
                  type="button"
                  className="art-button is-quiet"
                  disabled={picker.loading}
                  onClick={() => void removeArt()}
                >
                  Remove art
                </button>
              )}
              {!picker.keyConfigured && (
                <span className="art-note">Add a SteamGridDB key in Settings for more art.</span>
              )}
            </footer>
            <p className="art-hint">Arrows choose · Enter apply · B back</p>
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
