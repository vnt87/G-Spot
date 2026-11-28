//! Shelf behaviour added on top of the core screen: launcher autoscan, cover art
//! loading, and the background artwork queue. Blocking work (registry/disk
//! scans, HTTP, image decoding) runs on the background executor; results come
//! back to the main thread, which is the only place the library is mutated.

use crate::{Shelf, art, library::Game, scan};
use gpui::{Context, Image, ImageFormat};
use std::{collections::HashSet, fs, path::Path, sync::Arc};

/// What `fetch_cover` found and stored.
struct Fetched {
    name: String,
    credit: String,
}

/// Finds candidates and stores the `pick`-th one (wrapping). Automatic fetches
/// always take the first (best) candidate.
fn fetch_cover(
    dir: &Path,
    id: &str,
    title: &str,
    exe: &str,
    key: Option<&str>,
    pick: usize,
) -> Result<Option<Fetched>, String> {
    let candidates = art::candidates(title, exe, key)?;
    // Nothing found is not a failure; only errors (network, TLS, key) are.
    if candidates.is_empty() {
        return Ok(None);
    }
    let chosen = &candidates[pick % candidates.len()];
    let name = art::fetch_and_store(dir, id, &chosen.url)?;
    Ok(Some(Fetched {
        name,
        credit: chosen.credit.clone(),
    }))
}

impl Shelf {
    pub fn art_dir(&self) -> std::path::PathBuf {
        art::artwork_dir(&self.path)
    }

    pub fn sgdb_key(&self) -> Option<String> {
        self.state
            .extra
            .get("steamgriddb_key")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string)
    }

    /// (Re)reads a game's cover from disk. Covers are held as in-memory images
    /// so a replaced file at the same path is never shown stale.
    pub fn load_cover(&mut self, id: &str) {
        let bytes = self
            .games
            .iter()
            .find(|g| g.id == id)
            .and_then(Game::artwork)
            .and_then(|name| fs::read(self.art_dir().join(name)).ok());
        match bytes {
            Some(bytes) => {
                let image = Image::from_bytes(ImageFormat::Jpeg, bytes);
                self.covers.insert(id.to_string(), Arc::new(image));
            }
            None => {
                self.covers.remove(id);
            }
        }
        // The cover changed, so any blurred copy is stale.
        self.backdrops.remove(id);
        self.backdrop_pending.remove(id);
    }

    /// Builds the blurred backdrop for the selected game's cover, once, in the
    /// background. Until it is ready the sharp cover is used.
    pub fn ensure_backdrop(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.selected() else { return };
        let id = game.id.clone();
        if self.backdrops.contains_key(&id) || self.backdrop_pending.contains_key(&id) {
            return;
        }
        let Some(cover) = self.covers.get(&id) else {
            return;
        };
        let source = cover.id();
        let Some(name) = game.artwork() else { return };
        let path = self.art_dir().join(name);
        self.backdrop_pending.insert(id.clone(), source);
        let task = cx.background_executor().spawn(async move {
            fs::read(path)
                .ok()
                .and_then(|bytes| art::blurred_backdrop(&bytes))
        });
        cx.spawn(async move |this, cx| {
            let bytes = task.await;
            let _ = this.update(cx, |this, cx| {
                // Drop the result if the cover was replaced while we worked.
                let current = this.backdrop_pending.remove(&id) == Some(source)
                    && this.covers.get(&id).map(|c| c.id()) == Some(source);
                if let (true, Some(bytes)) = (current, bytes) {
                    let image = Image::from_bytes(ImageFormat::Jpeg, bytes);
                    this.backdrops.insert(id, Arc::new(image));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn load_covers(&mut self) {
        let ids: Vec<String> = self.games.iter().map(|g| g.id.clone()).collect();
        for id in ids {
            self.load_cover(&id);
        }
    }

    // ---- autoscan ----

    pub fn start_scan(&mut self, announce: bool, then_custom: bool, cx: &mut Context<Self>) {
        if self.scanning {
            if announce {
                self.say("Already looking for games.");
                cx.notify();
            }
            return;
        }
        self.scanning = true;
        if announce {
            let message = self.t("scanningLaunchers");
            self.say(message);
        }
        cx.notify();

        let ids: HashSet<String> = self
            .games
            .iter()
            .map(|g| g.id.clone())
            .chain(self.hidden.iter().cloned())
            .collect();
        let links: HashSet<String> = self
            .games
            .iter()
            .filter(|g| !g.exe.trim().is_empty())
            .map(|g| scan::normalized(&g.exe))
            .collect();
        let removed = crate::uninstall::manually_removed_game_ids(&self.state.extra);

        let task = cx
            .background_executor()
            .spawn(async move { scan::scan_all(&ids, &links, &removed) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.finish_scan(found, announce, then_custom, cx)
            });
        })
        .detach();
    }

    fn finish_scan(
        &mut self,
        found: Vec<scan::ScannedGame>,
        announce: bool,
        then_custom: bool,
        cx: &mut Context<Self>,
    ) {
        self.scanning = false;
        let mut next = self.games.clone();
        let mut added = Vec::new();
        for scanned in found {
            if next.iter().any(|g| g.id == scanned.id) || self.hidden.contains(&scanned.id) {
                continue;
            }
            added.push(scanned.id.clone());
            next.push(Game {
                id: scanned.id,
                title: scanned.title,
                developer: scanned.developer,
                blurb: scanned.blurb,
                exe: scanned.exe,
                accent: scanned.accent,
                extra: Default::default(),
            });
        }
        if added.is_empty() {
            if announce {
                let message = self.t("scanCompleteNone");
                self.settings.scan_message = Some(message.clone());
                self.say(message);
            }
        } else {
            match self.persist(&next) {
                Ok(()) => {
                    self.games = next;
                    let count = added.len();
                    let message = if count == 1 {
                        self.t("scanCompleteAddedOne")
                    } else {
                        self.tf("scanCompleteAddedMany", &[("count", count.to_string())])
                    };
                    self.settings.scan_message = Some(message.clone());
                    self.say(message);
                    self.queue_art(added, cx);
                }
                Err(error) => self.say(error),
            }
        }
        cx.notify();
        if then_custom {
            self.start_custom_scan(cx);
        }
    }

    // ---- artwork ----

    /// Queues sequential background cover searches for games without art.
    pub fn queue_art(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.art_queue.extend(ids);
        self.pump_art(cx);
    }

    fn pump_art(&mut self, cx: &mut Context<Self>) {
        if self.art_busy {
            return;
        }
        // Like the old app: one toast after a batch if any automatic search failed.
        if self.art_queue.is_empty() && std::mem::take(&mut self.art_failed) {
            let message = self.t("autoArtworkFailed");
            self.say(message);
        }
        while let Some(id) = self.art_queue.pop_front() {
            let Some(game) = self.games.iter().find(|g| g.id == id) else {
                continue;
            };
            if game.artwork().is_some() {
                continue;
            }
            let (title, exe) = (game.title.clone(), game.exe.clone());
            let key = self.sgdb_key();
            // Nothing to search with: no key and not a Steam link.
            if key.is_none() && art::steam_app_id(&exe).is_none() {
                continue;
            }
            let dir = self.art_dir();
            self.art_busy = true;
            let job_id = id.clone();
            let task = cx
                .background_executor()
                .spawn(async move { fetch_cover(&dir, &job_id, &title, &exe, key.as_deref(), 0) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.art_busy = false;
                    match result {
                        Ok(Some(found)) => {
                            this.apply_cover(&id, found.name, found.credit, false);
                        }
                        Ok(None) => {}
                        Err(_) => this.art_failed = true,
                    }
                    cx.notify();
                    this.pump_art(cx);
                });
            })
            .detach();
            return;
        }
    }

    /// Records a stored cover on the game. Automatic fetches never replace art
    /// that is already there (`force == false`).
    pub fn apply_cover(&mut self, id: &str, name: String, credit: String, force: bool) {
        let Some(position) = self.games.iter().position(|g| g.id == id) else {
            return;
        };
        if !force && self.games[position].artwork().is_some() {
            return;
        }
        let mut next = self.games.clone();
        next[position].set_artwork(Some((name, credit)));
        match self.persist(&next) {
            Ok(()) => {
                self.games = next;
                self.load_cover(id);
            }
            Err(error) => self.say(error),
        }
    }
}
