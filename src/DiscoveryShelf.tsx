import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { inkFor, markFor } from "./cardStyle";
import { rowMeetsRecommended } from "./discoveryLogic";
import { translate, type TranslationKey } from "./i18n";
import type { DiscoveryCheck, DiscoveryGame, DiscoverySnapshot, Language } from "./types";

type Props = {
  language: Language;
  snapshot: DiscoverySnapshot | null;
  /// The games to show: the snapshot narrowed by the saved genres.
  games: DiscoveryGame[];
  /// The key or button that reopens the genre setup, named in the empty state.
  genresKey: string;
  loading: boolean;
  failed: boolean;
  preview: boolean;
  index: number;
  art: Record<string, string>;
  hideCoverLabels: boolean;
  inert: boolean;
  onSelect: (index: number) => void;
  /// Clicking the focused card: opens the browser-links menu.
  onActivate: () => void;
};

const CHECK_LABELS: Record<DiscoveryCheck["kind"], TranslationKey> = {
  os: "discoveryCheckOs",
  cpu: "discoveryCheckCpu",
  gpu: "discoveryCheckGpu",
  ram: "discoveryCheckRam",
};

type Transition = { from: number; to: number; direction: "next" | "previous" };

function formatValue(language: Language, kind: DiscoveryCheck["kind"], value: number): string {
  if (kind === "ram") return translate(language, "discoveryRamValue", { gb: value });
  if (kind === "os") return translate(language, "discoveryWindowsValue", { version: value });
  return translate(language, "discoveryTierValue", { tier: value });
}

function CheckRow({ language, check }: { language: Language; check: DiscoveryCheck }) {
  const t = (key: TranslationKey, values?: Record<string, string | number>) => translate(language, key, values);
  const recommended = check.recommended !== null && check.recommended !== check.minimum;
  const met = rowMeetsRecommended(check);
  const have = formatValue(language, check.kind, check.detected);
  return (
    <li className={met ? "discovery-check is-met" : "discovery-check is-minimum"}>
      <span className="discovery-check-label">{t(CHECK_LABELS[check.kind])}</span>
      <span className="discovery-check-detail">
        {t("discoveryRow", { need: formatValue(language, check.kind, check.minimum), have })}
        {check.estimated && <em> · {t("discoveryRowEstimated")}</em>}
        {recommended && (
          <span className="discovery-check-rec">
            {" · "}
            {t("discoveryRowRecommended", { rec: formatValue(language, check.kind, check.recommended as number) })}
          </span>
        )}
      </span>
      <span
        className="discovery-bar"
        role="img"
        aria-label={t("discoveryBarLabel", {
          label: t(CHECK_LABELS[check.kind]),
          have,
          need: formatValue(language, check.kind, check.minimum),
        })}
      >
        <span className="discovery-bar-fill" style={{ width: `${check.bar.fill / 10}%` }} />
        <span className="discovery-bar-mark is-min" style={{ left: `${check.bar.minimum / 10}%` }} />
        {check.bar.recommended !== null && check.bar.recommended !== check.bar.minimum && (
          <span className="discovery-bar-mark is-rec" style={{ left: `${check.bar.recommended / 10}%` }} />
        )}
      </span>
    </li>
  );
}

function EmptyState({ language, snapshot, failed, loading, preview, genresKey }: {
  language: Language;
  genresKey: string;
  snapshot: DiscoverySnapshot | null;
  failed: boolean;
  loading: boolean;
  preview: boolean;
}) {
  const t = (key: TranslationKey, values?: Record<string, string | number>) => translate(language, key, values);
  let title: string;
  let body: string | null = null;
  if (loading) title = t("discoveryLoading");
  else if (failed || !snapshot) title = t("discoveryLoadFailed");
  else if (snapshot.status === "unsupported") {
    title = t("discoveryUnsupportedTitle");
    body = t("discoveryUnsupportedBody");
  } else if (snapshot.status === "unclassified") {
    title = t("discoveryUnclassifiedTitle");
    body = t("discoveryUnclassifiedBody");
  } else if (snapshot.status === "ready") {
    title = t("discoveryNoFilterTitle");
    body = t("discoveryNoFilterBody", { key: genresKey });
  } else {
    title = t("discoveryNoMatchesTitle");
    body = t("discoveryNoMatchesBody", { count: snapshot.hiddenCount });
  }
  const hardware = snapshot?.hardware;
  return (
    <div className="hero-copy discovery-empty">
      <p className="eyebrow">{t("modeDiscovery")}</p>
      <h1 style={{ "--title-length": title.length } as CSSProperties}>{title}</h1>
      {body && <p className="blurb">{body}</p>}
      {hardware && (
        <p className="status">
          {t("discoveryHardwareLine", { cpu: hardware.cpu, gpu: hardware.gpu, ram: hardware.ramGb })}
        </p>
      )}
      {preview && <p className="credit">{t("discoveryBrowserPreview")}</p>}
    </div>
  );
}

/// The Discovery shelf: a hero for the focused game plus the card carousel.
/// Browse-only; there is no Add card and nothing here launches or links.
export default function DiscoveryShelf({
  language,
  snapshot,
  games,
  genresKey,
  loading,
  failed,
  preview,
  index,
  art,
  hideCoverLabels,
  inert,
  onSelect,
  onActivate,
}: Props) {
  const t = (key: TranslationKey, values?: Record<string, string | number>) => translate(language, key, values);
  const selected = games[index];
  const shelfRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const previousIndex = useRef(index);
  const timer = useRef<number | null>(null);
  const [transition, setTransition] = useState<Transition | null>(null);

  useEffect(() => {
    const from = previousIndex.current;
    previousIndex.current = index;
    if (from === index || games.length < 2) return;
    const delta = index - from;
    const wrapped = Math.abs(delta) > games.length / 2 ? (delta > 0 ? delta - games.length : delta + games.length) : delta;
    setTransition({ from, to: index, direction: wrapped > 0 ? "next" : "previous" });
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      setTransition(null);
      timer.current = null;
    }, 760);
  }, [index, games.length]);

  useEffect(() => () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
  }, []);

  useLayoutEffect(() => {
    const shelf = shelfRef.current;
    const track = trackRef.current;
    if (!shelf || !track) return;
    const place = () => {
      const card = track.querySelector<HTMLElement>("[data-active='true']");
      if (card) {
        const delta = shelf.clientWidth / 2 - (card.offsetLeft + card.offsetWidth / 2);
        track.style.transform = `translate3d(${delta}px, 0, 0)`;
      }
    };
    place();
    const frame = window.requestAnimationFrame(() => track.classList.add("is-settled"));
    const observer = new ResizeObserver(place);
    observer.observe(shelf);
    return () => {
      window.cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [index, games.length]);

  const level = selected?.level;
  return (
    <>
      <section className="hero discovery-hero" inert={inert} aria-live="polite">
        {selected ? (
          <div className="hero-copy" key={selected.id}>
            <p className="eyebrow">{selected.developer || t("discoveryEyebrow")}</p>
            <h1 style={{ "--title-length": selected.title.length } as CSSProperties}>{selected.title}</h1>
            <p className="blurb">{selected.blurb || selected.genres.join(" · ")}</p>
            <div className="hero-status-row">
              <p className={level === "recommended" ? "status discovery-level is-recommended" : "status discovery-level"}>
                {t(level === "recommended" ? "discoveryMeetsRecommended" : "discoveryMeetsMinimum")}
              </p>
            </div>
            <ul className="discovery-checks" aria-label={t("discoveryEyebrow")}>
              {selected.checks.map((check) => (
                <CheckRow key={check.kind} language={language} check={check} />
              ))}
            </ul>
            <p className="credit discovery-bar-legend">{t("discoveryBarLegend")}</p>
            <p className="credit">
              {t("discoveryEstimate")}
              {" "}
              {t(games.length === 1 ? "discoveryCountOne" : "discoveryCount", { count: games.length })}
              {" · "}
              {t("discoveryPosition", { position: index + 1, count: games.length })}
              {preview && ` · ${t("discoveryBrowserPreview")}`}
            </p>
          </div>
        ) : (
          <EmptyState language={language} snapshot={snapshot} failed={failed} loading={loading} preview={preview} genresKey={genresKey} />
        )}
      </section>

      <div className="shelf discovery-shelf" ref={shelfRef} inert={inert} aria-hidden={inert}>
        <div
          className="track"
          ref={trackRef}
          role="listbox"
          aria-label={t("modeDiscovery")}
          aria-activedescendant={selected ? `discovery-${selected.id}` : undefined}
        >
          {games.map((game, gameIndex) => (
            <article
              key={game.id}
              id={`discovery-${game.id}`}
              role="option"
              aria-selected={gameIndex === index}
              data-active={gameIndex === index}
              className={[
                "card",
                gameIndex === index ? "is-focused" : "",
                gameIndex < index ? "is-left-of-focus" : gameIndex > index ? "is-right-of-focus" : "",
                transition?.from === gameIndex ? `is-shuffle-out-${transition.direction}` : "",
                transition?.to === gameIndex ? `is-shuffle-in-${transition.direction}` : "",
                art[game.id] ? "has-art" : "",
                hideCoverLabels && art[game.id] ? "hide-labels" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              style={{ "--accent": game.accent, "--ink": inkFor(game.accent) } as CSSProperties}
              onClick={(event) => {
                event.stopPropagation();
                if (gameIndex !== index) onSelect(gameIndex);
                else onActivate();
              }}
            >
              <span className="card-index">{String(gameIndex + 1).padStart(2, "0")}</span>
              {art[game.id] ? (
                <img className="card-art" src={art[game.id]} alt="" draggable={false} />
              ) : (
                <span className="card-mark" aria-hidden="true">{markFor(game.title)}</span>
              )}
              <div className="card-copy">
                <h2>{game.title}</h2>
                {game.developer && <p>{game.developer}</p>}
                <p className={game.level === "recommended" ? "card-level is-recommended" : "card-level"}>
                  {t(game.level === "recommended" ? "discoveryPillRecommended" : "discoveryPillMinimum")}
                </p>
              </div>
            </article>
          ))}
        </div>
      </div>
    </>
  );
}
