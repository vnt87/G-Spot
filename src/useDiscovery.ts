import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { completeDiscoverySetup, discoveryArtwork, loadDiscovery } from "./shelf";
import { filterDiscoveryGames, nextCoverIndex, wrapIndex } from "./discoveryLogic";
import type { DiscoveryGame, DiscoverySnapshot, DiscoveryState } from "./types";

/// Discovery state: the matched catalog, the saved setup, the focused card and
/// lazily loaded covers. Nothing runs until `active` is first true, so Local
/// mode never pays for hardware detection or cover downloads.
export function useDiscovery(active: boolean, supported: boolean) {
  const [data, setData] = useState<DiscoveryState | null>(null);
  const [failed, setFailed] = useState(false);
  const [index, setIndex] = useState(0);
  const [art, setArt] = useState<Record<string, string>>({});
  const [tick, setTick] = useState(0);
  const requested = useRef(new Set<string>());
  const inflight = useRef(false);
  const loading = useRef(false);
  const countRef = useRef(0);

  const snapshot: DiscoverySnapshot | null = data?.snapshot ?? null;
  const selectedGenres = data?.selectedGenres;
  const controllerOnly = data?.controllerOnly ?? true;
  const games: DiscoveryGame[] = useMemo(
    () => (snapshot?.status === "ready" ? filterDiscoveryGames(snapshot.games, selectedGenres ?? [], controllerOnly) : []),
    [snapshot, selectedGenres, controllerOnly],
  );
  countRef.current = games.length;

  useEffect(() => {
    if (!active || !supported || data || loading.current) return;
    loading.current = true;
    setFailed(false);
    loadDiscovery()
      .then((loaded) => {
        setData(loaded);
        setIndex(0);
      })
      .catch(() => setFailed(true))
      .finally(() => {
        loading.current = false;
      });
  }, [active, supported, data]);

  // Returning to Discovery re-checks what is installed, so a game installed in
  // the meantime drops off. The old shelf stays up until the answer arrives.
  const gamesRef = useRef<DiscoveryGame[]>([]);
  gamesRef.current = games;
  const indexRef = useRef(0);
  indexRef.current = index;
  const loadedRef = useRef(false);
  loadedRef.current = data !== null;
  const wasActive = useRef(false);
  useEffect(() => {
    const returning = active && !wasActive.current;
    wasActive.current = active;
    if (!returning || !supported || !loadedRef.current) return;
    const focusedId = gamesRef.current[indexRef.current]?.id;
    loadDiscovery()
      .then((loaded) => {
        setData(loaded);
        const kept = filterDiscoveryGames(
          loaded.snapshot.status === "ready" ? loaded.snapshot.games : [],
          loaded.selectedGenres,
          loaded.controllerOnly,
        ).findIndex((game) => game.id === focusedId);
        setIndex(kept >= 0 ? kept : 0);
      })
      .catch(() => {});
  }, [active, supported]);

  useEffect(() => {
    if (!active || !data || !data.setupDone || inflight.current) return;
    const ids = games.map((game) => game.id);
    const next = nextCoverIndex(ids, index, (id) => requested.current.has(id));
    if (next === null) return;
    const id = ids[next];
    requested.current.add(id);
    inflight.current = true;
    discoveryArtwork(id)
      .then((url) => {
        if (url) setArt((current) => ({ ...current, [id]: url }));
      })
      .catch(() => {})
      .finally(() => {
        inflight.current = false;
        setTick((value) => value + 1);
      });
  }, [active, data, games, index, tick]);

  const move = useCallback((delta: number) => {
    setIndex((current) => wrapIndex(current, delta, countRef.current));
  }, []);

  const retry = useCallback(() => {
    setData(null);
  }, []);

  /// Saves the first-time setup and narrows the shelf to `genres`.
  const complete = useCallback(async (genres: string[], onlyController: boolean) => {
    const saved = await completeDiscoverySetup(genres, onlyController);
    setData((current) =>
      current ? { ...current, setupDone: true, selectedGenres: saved, controllerOnly: onlyController } : current,
    );
    setIndex(0);
  }, []);

  return {
    data,
    snapshot,
    games,
    failed,
    loading: active && supported && !data && !failed,
    index,
    setIndex,
    art,
    move,
    retry,
    complete,
  };
}
