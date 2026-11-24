import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import {
  draftFromPath,
  isDesktop,
  launchGame,
  loadShelf,
  pickProgram,
  rememberGame,
  saveShelf,
  toDraft,
} from "./shelf";
import type { Game } from "./types";
import "./App.css";

const ADD_ACCENT = "#F0B429";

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
  const shelfRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const gamesRef = useRef(games);
  const indexRef = useRef(index);
  const toastTimer = useRef(0);
  const activateRef = useRef<() => void>(() => {});
  gamesRef.current = games;
  indexRef.current = index;

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  const applyShelf = useCallback((nextGames: Game[], preferId?: string | null) => {
    setGames(nextGames);
    setIndex((current) => {
      const target = preferId ?? nextGames[current]?.id;
      const found = target ? nextGames.findIndex((game) => game.id === target) : -1;
      if (found >= 0) return found;
      return 0;
    });
  }, []);

  useEffect(() => {
    let cancelled = false;
    loadShelf()
      .then((shelf) => {
        if (cancelled) return;
        setGames(shelf.games);
        const found = shelf.lastId ? shelf.games.findIndex((game) => game.id === shelf.lastId) : 0;
        setIndex(found >= 0 ? found : 0);
        setLoaded(true);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setLoaded(true);
        showToast(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
  }, [showToast]);

  useEffect(() => {
    if (!loaded) return;
    const game = games[index];
    if (!game) return;
    const timer = window.setTimeout(() => {
      void rememberGame(game.id).catch(() => {});
    }, 350);
    return () => window.clearTimeout(timer);
  }, [games, index, loaded]);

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
          showToast(error instanceof Error ? error.message : String(error));
        }
        return;
      }
      try {
        const path = await pickProgram();
        if (!path) return;
        const added = draftFromPath(path, currentGames.length);
        await persist([...currentGames.map(toDraft), added], added.id);
      } catch (error: unknown) {
        showToast(error instanceof Error ? error.message : String(error));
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
        showToast(error instanceof Error ? error.message : String(error));
      }
      return;
    }

    setStarting(true);
    try {
      await launchGame(game.id);
    } catch (error: unknown) {
      showToast(error instanceof Error ? error.message : String(error));
    } finally {
      setStarting(false);
    }
  }, [desktop, persist, showToast]);

  useEffect(() => {
    activateRef.current = () => {
      void activate();
    };
  }, [activate]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        move(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        move(1);
      } else if (event.key === "Enter") {
        event.preventDefault();
        activateRef.current();
      } else if (event.key === "F11" && isDesktop()) {
        event.preventDefault();
        void import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
          const windowHandle = getCurrentWindow();
          await windowHandle.setFullscreen(!(await windowHandle.isFullscreen()));
        });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [move]);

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

    const loop = (now: number) => {
      if (!document.hidden) {
        let left = false;
        let right = false;
        let buttonA = false;
        for (const pad of navigator.getGamepads()) {
          if (!pad) continue;
          left = left || Boolean(pad.buttons[14]?.pressed) || pad.axes[0] < -0.55;
          right = right || Boolean(pad.buttons[15]?.pressed) || pad.axes[0] > 0.55;
          buttonA = buttonA || Boolean(pad.buttons[0]?.pressed);
        }
        press(left && !right, "left", now, () => move(-1));
        press(right && !left, "right", now, () => move(1));
        if (buttonA && !previousA) activateRef.current();
        previousA = buttonA;
        if (!left) held.delete("left");
        if (!right) held.delete("right");
      } else {
        held.clear();
        previousA = false;
      }
      frame = window.requestAnimationFrame(loop);
    };

    frame = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(frame);
  }, [move]);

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

  return (
    <main className="shell" style={{ "--glow": accent } as CSSProperties}>
      <div className="glow" />
      <header className="top">
        <div className="brand">
          <span className="led" aria-hidden="true" />
          <span className="wordmark">D-mote</span>
          {!desktop && <span className="preview-flag">Browser preview</span>}
        </div>
        <Clock />
      </header>

      <section className="hero" onClick={() => activateRef.current()} aria-live="polite">
        {loaded && (
          <div className="hero-copy" key={selected?.id ?? "add"}>
            {(selected?.developer || adding) && <p className="eyebrow">{selected?.developer || "Shelf"}</p>}
            <h1>{selected?.title ?? "Add a game"}</h1>
            {(selected?.blurb || adding) && (
              <p className="blurb">
                {selected?.blurb || "Pick an .exe or a shortcut. It joins the row, ready for the couch."}
              </p>
            )}
            <p className="status">{statusLabel}</p>
          </div>
        )}
      </section>

      <div className="shelf" ref={shelfRef}>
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
              className={gameIndex === index ? "card is-focused" : "card"}
              style={{ "--accent": game.accent, "--ink": inkFor(game.accent) } as CSSProperties}
              onClick={(event) => {
                event.stopPropagation();
                if (gameIndex === index) activateRef.current();
                else setIndex(gameIndex);
              }}
            >
              <span className="card-index">{String(gameIndex + 1).padStart(2, "0")}</span>
              {!game.ready && <span className="card-pill">Link</span>}
              <span className="card-mark" aria-hidden="true">
                {markFor(game.title)}
              </span>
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

      <footer className="hints">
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
        <p className="hint-quiet">
          <kbd>F11</kbd>
          <span>Full screen</span>
        </p>
      </footer>

      {toast && (
        <p className="toast" role="status">
          {toast}
        </p>
      )}
    </main>
  );
}
