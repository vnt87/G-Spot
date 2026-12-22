import { useEffect, useMemo, useState } from "react";
import { filterDiscoveryGames, toggleGenre } from "./discoveryLogic";
import { translate, type TranslationKey } from "./i18n";
import type { DiscoveryState, Language } from "./types";

type Props = {
  language: Language;
  state: DiscoveryState | null;
  loading: boolean;
  failed: boolean;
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

const TIERS = [1, 2, 3, 4, 5, 6];

/// Legend keys carry hardware examples that the 10 ft setup screen leaves out;
/// the short tier name before the colon is what the scale shows.
function tierName(legend: string): string {
  const match = legend.match(/^\d+\s*·\s*([^:]+):/);
  return match ? match[1].trim() : legend.replace(/^\d+\s*·\s*/, "");
}

/// The first-time (and re-openable) Discovery setup: this PC's detected specs,
/// optional genre chips, and one button to show the matching games. All input
/// goes through real buttons, so keyboard focus, the gamepad's synthetic
/// clicks and the pointer all behave the same; `App` moves focus between them.
export default function DiscoverySetup({ language, state, loading, failed, onConfirm, onBack }: Props) {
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

  return (
    <section className="discovery-setup" aria-labelledby="discovery-setup-title" id="discovery-setup">
      <div className={ready ? "discovery-setup-grid" : "discovery-setup-grid is-single"}>
        <div className="discovery-setup-main">
          <header className="discovery-setup-head">
            <h1 id="discovery-setup-title">{t("discoverySetupTitle")}</h1>
            {message && (
              <p className="blurb" role={loading ? "status" : undefined}>
                {message}
              </p>
            )}
          </header>

          {hardware && (
            <section className="discovery-setup-section" aria-labelledby="discovery-specs-title">
              <h2 className="discovery-setup-heading discovery-setup-sr" id="discovery-specs-title">
                {t("discoverySetupSpecs")}
              </h2>
              <ul className="discovery-setup-specs">
                {rows.map(([label, value, tier, estimated]) => (
                  <li key={label}>
                    <span className="discovery-setup-label">{t(label)}</span>
                    <span className="discovery-setup-value">
                      {estimated && (
                        <span className="discovery-setup-estimate" aria-hidden="true">
                          ≈{" "}
                        </span>
                      )}
                      {value}
                      {estimated && <span className="discovery-setup-sr"> ({t("discoverySetupEstimated")})</span>}
                    </span>
                    {tier !== null && (
                      <span className="discovery-tier-readout" role="img" aria-label={t("discoverySetupTier", { tier })}>
                        <span className="discovery-tier-count" aria-hidden="true">
                          {tier}
                        </span>
                        <span className="discovery-tier-meter" aria-hidden="true">
                          {TIERS.map((step) => (
                            <span key={step} className={step <= tier ? "is-filled" : ""} />
                          ))}
                        </span>
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            </section>
          )}

          {ready && (
            <div className="discovery-setup-section discovery-controller-row">
              <button
                type="button"
                className={controllerOnly ? "discovery-toggle is-on" : "discovery-toggle"}
                aria-pressed={controllerOnly}
                aria-describedby="discovery-controller-hint"
                data-setup-focus
                onClick={() => setControllerOnly((on) => !on)}
              >
                <span className="discovery-toggle-mark" aria-hidden="true">
                  {controllerOnly ? "✓" : ""}
                </span>
                <span className="discovery-toggle-label">{t("discoverySetupControllerOnly")}</span>
              </button>
              <p className="discovery-setup-sr" id="discovery-controller-hint">
                {t("discoverySetupControllerHint")}
              </p>
            </div>
          )}

          {ready && state && state.allGenres.length > 0 && (
            <section className="discovery-setup-section" aria-labelledby="discovery-genres-title">
              <h2 className="discovery-setup-heading" id="discovery-genres-title">
                {t("discoverySetupGenres")}
              </h2>
              <div className="discovery-genres" role="group" aria-label={t("discoverySetupGenres")}>
                {state.allGenres.map((genre) => {
                  const on = chosen.includes(genre);
                  return (
                    <button
                      key={genre}
                      type="button"
                      className={on ? "genre-chip is-on" : "genre-chip"}
                      aria-pressed={on}
                      data-setup-focus
                      onClick={() => setChosen((current) => toggleGenre(current, genre))}
                    >
                      {on && (
                        <span className="genre-chip-check" aria-hidden="true">
                          ✓
                        </span>
                      )}
                      {genre}
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          {ready && (
            <div className="discovery-setup-actions">
              <button
                type="button"
                className="discovery-setup-confirm"
                data-setup-focus
                onClick={() => onConfirm(chosen, controllerOnly)}
              >
                {t("discoverySetupConfirm")}
              </button>
              <p className="discovery-setup-count" aria-live="polite">
                {matching === 0
                  ? t("discoverySetupNoMatches")
                  : t(matching === 1 ? "discoverySetupMatchesOne" : "discoverySetupMatches", { count: matching })}
              </p>
            </div>
          )}

          {!ready && !loading && (
            <button type="button" className="discovery-setup-back" data-setup-focus onClick={onBack}>
              {t("discoverySetupBack")}
            </button>
          )}
        </div>

        {ready && (
          <aside className="discovery-help" aria-labelledby="discovery-help-title">
            <h2 className="discovery-setup-heading" id="discovery-help-title">
              {t("discoveryHelpTitle")}
            </h2>
            <p className="discovery-help-note">{t("discoverySetupTierNote")}</p>
            <ol className="discovery-tier-legend" role="list">
              {TIER_KEYS.map((key, index) => {
                const tier = index + 1;
                return (
                  <li key={key}>
                    <span className="discovery-tier-num">{tier}</span>
                    <span className="discovery-tier-name">{tierName(t(key))}</span>
                    <span className="discovery-tier-pips" aria-hidden="true">
                      {TIERS.map((step) => (
                        <span key={step} className={step <= tier ? "is-filled" : ""} />
                      ))}
                    </span>
                  </li>
                );
              })}
            </ol>
          </aside>
        )}
      </div>
    </section>
  );
}
