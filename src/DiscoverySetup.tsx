import { useEffect, useMemo, useState } from "react";
import { filterDiscoveryGames, toggleGenre } from "./discoveryLogic";
import { translate, type TranslationKey } from "./i18n";
import type { DiscoveryState, Language } from "./types";

type Props = {
  language: Language;
  state: DiscoveryState | null;
  loading: boolean;
  failed: boolean;
  preview: boolean;
  onConfirm: (genres: string[], controllerOnly: boolean) => void;
  onBack: () => void;
};

const TIER_KEYS: TranslationKey[] = [
  "discoveryTierLegend1",
  "discoveryTierLegend2",
  "discoveryTierLegend3",
  "discoveryTierLegend4",
  "discoveryTierLegend5",
  "discoveryTierLegend6",
];

/// The first-time (and re-openable) Discovery setup: this PC's detected specs,
/// optional genre chips, and one button to show the matching games. All input
/// goes through real buttons, so keyboard focus, the gamepad's synthetic
/// clicks and the pointer all behave the same; `App` moves focus between them.
export default function DiscoverySetup({ language, state, loading, failed, preview, onConfirm, onBack }: Props) {
  const t = (key: TranslationKey, values?: Record<string, string | number>) => translate(language, key, values);
  const [chosen, setChosen] = useState<string[]>(state?.selectedGenres ?? []);
  const saved = state?.selectedGenres;
  useEffect(() => {
    if (saved) setChosen(saved);
  }, [saved]);
  const [controllerOnly, setControllerOnly] = useState<boolean>(state?.controllerOnly ?? true);
  const savedController = state?.controllerOnly;
  useEffect(() => {
    if (savedController !== undefined) setControllerOnly(savedController);
  }, [savedController]);

  const snapshot = state?.snapshot ?? null;
  const ready = snapshot?.status === "ready" || snapshot?.status === "noMatches";
  const matching = useMemo(
    () => (snapshot?.status === "ready" ? filterDiscoveryGames(snapshot.games, chosen, controllerOnly).length : 0),
    [snapshot, chosen, controllerOnly],
  );
  const hardware = snapshot?.hardware ?? null;

  const rows: Array<[TranslationKey, string, number | null, boolean]> = hardware
    ? [
        ["discoveryCheckCpu", hardware.cpu, hardware.cpuTier, hardware.cpuEstimated],
        ["discoveryCheckGpu", hardware.gpu, hardware.gpuTier, hardware.gpuEstimated],
        ["discoveryCheckRam", t("discoveryRamValue", { gb: hardware.ramGb }), null, false],
        ["discoveryCheckOs", t("discoveryWindowsValue", { version: hardware.windows }), null, false],
      ]
    : [];

  let message: string | null = null;
  if (loading) message = t("discoveryLoading");
  else if (failed || !snapshot) message = t("discoveryLoadFailed");
  else if (snapshot.status === "unsupported") message = t("discoveryUnsupportedBody");
  else if (snapshot.status === "unclassified") message = t("discoveryUnclassifiedBody");

  const catalogTotal = snapshot ? snapshot.games.length + snapshot.hiddenCount + snapshot.installedCount : 0;

  return (
    <section className="discovery-setup" aria-labelledby="discovery-setup-title" id="discovery-setup">
      <p className="eyebrow">{t("modeDiscovery")}</p>
      <h1 id="discovery-setup-title">{t("discoverySetupTitle")}</h1>
      {message && <p className="blurb">{message}</p>}
      {hardware && (
        <>
          <p className="blurb">{t("discoverySetupIntro", { count: catalogTotal })}</p>
          <h2 className="discovery-setup-heading">{t("discoverySetupSpecs")}</h2>
          <ul className="discovery-setup-specs">
            {rows.map(([label, value, tier, estimated]) => (
              <li key={label}>
                <span className="discovery-check-label">{t(label)}</span>
                <span className="discovery-check-detail">
                  {value}
                  {tier !== null && ` · ${t("discoverySetupTier", { tier })}`}
                  {estimated && <em> · {t("discoverySetupEstimated")}</em>}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      {ready && (
        <div className="discovery-controller-row">
          <button
            type="button"
            className={controllerOnly ? "genre-chip is-on" : "genre-chip"}
            aria-pressed={controllerOnly}
            data-setup-focus
            onClick={() => setControllerOnly((on) => !on)}
          >
            {controllerOnly ? "✓ " : ""}{t("discoverySetupControllerOnly")}
          </button>
          <p className="discovery-setup-hint">{t("discoverySetupControllerHint")}</p>
        </div>
      )}
      {ready && state && state.allGenres.length > 0 && (
        <>
          <h2 className="discovery-setup-heading">{t("discoverySetupGenres")}</h2>
          <p className="discovery-setup-hint">{t("discoverySetupGenresHint")}</p>
          <div className="discovery-genres" role="group" aria-label={t("discoverySetupGenres")}>
            {state.allGenres.map((genre) => (
              <button
                key={genre}
                type="button"
                className={chosen.includes(genre) ? "genre-chip is-on" : "genre-chip"}
                aria-pressed={chosen.includes(genre)}
                data-setup-focus
                onClick={() => setChosen((current) => toggleGenre(current, genre))}
              >
                {genre}
              </button>
            ))}
          </div>
        </>
      )}
      {ready && (
        <div className="discovery-setup-actions">
          <p className="discovery-setup-count" aria-live="polite">
            {matching === 0
              ? t("discoverySetupNoMatches")
              : t(matching === 1 ? "discoverySetupMatchesOne" : "discoverySetupMatches", { count: matching })}
          </p>
          <button
            type="button"
            className="menu-button discovery-setup-confirm"
            data-setup-focus
            onClick={() => onConfirm(chosen, controllerOnly)}
          >
            {t("discoverySetupConfirm")}
          </button>
        </div>
      )}
      {ready && (
        <section className="discovery-help" aria-labelledby="discovery-help-title">
          <h2 className="discovery-setup-heading" id="discovery-help-title">{t("discoveryHelpTitle")}</h2>
          <p className="discovery-setup-hint">{t("discoveryHelpBody")}</p>
          <ol className="discovery-tier-legend">
            {TIER_KEYS.map((key) => (
              <li key={key}>{t(key)}</li>
            ))}
          </ol>
        </section>
      )}
      {!ready && !loading && (
        <button type="button" className="menu-button" data-setup-focus onClick={onBack}>
          {t("discoverySetupBack")}
        </button>
      )}
      {preview && <p className="credit">{t("discoveryBrowserPreview")}</p>}
    </section>
  );
}
