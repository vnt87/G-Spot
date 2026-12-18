// Fetches a FitGirl magnet for each catalog game into a JSON map. Run by a
// maintainer when publishing a catalog; the app never runs it.
//
//   node tools/catalog/fitgirl-fetch.mjs --out tools/catalog/out/magnets.json \
//     --existing tools/catalog/out/magnets.json
//
// Options (all optional):
//   --catalog    the catalog to read titles from (default catalog/discovery/catalog.json)
//   --out        where to write the magnet map (default tools/catalog/out/magnets.json)
//   --existing   an earlier magnet map; its entries seed the output and are kept
//                (the game is not re-fetched) unless --refetch is given
//   --refetch    re-fetch every game even when --existing already has a magnet
//   --delay      milliseconds between requests (default 500)
//   --limit      only the first N games (smoke runs)
//   --direct     fetch the site directly instead of through the reader proxy
//
// FitGirl is WordPress: each game is found by searching its title, the closest
// matching post is opened, and its first torrent magnet is recorded. Post
// titles carry versions and bonuses ("Hollow Knight v1.5.68.11808 + 2 Bonus
// Soundtracks"), and the search can rank a different game first ("Silksong"
// before "Hollow Knight"), so the closest title wins, never the first result.
// Magnets are trimmed to the info-hash, the display name and four trackers to
// keep the catalog small. Misses are reported, never guessed.
//
// The origin host resets connections from some networks, so requests go
// through the r.jina.ai reader by default; --direct forces the origin.

import { mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { dirname } from "node:path";

const args = Object.fromEntries(
  process.argv.slice(2).reduce((pairs, arg, i, all) => {
    if (arg.startsWith("--")) pairs.push([arg.slice(2), all[i + 1]]);
    return pairs;
  }, []),
);
const catalogPath = args.catalog ?? "catalog/discovery/catalog.json";
const out = args.out ?? "tools/catalog/out/magnets.json";
const existingPath = args.existing;
const delayMs = Number(args.delay ?? 500);
const limit = args.limit ? Number(args.limit) : 0;
const direct = args.direct !== undefined;
const refetch = args.refetch !== undefined;
const BASE = "https://fitgirl-repacks.site";
const READER = "https://r.jina.ai/";
const UA = "gspot-catalog-builder/1";
const MAX_TRACKERS = 4;
const MAX_MAGNET = 500;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function getText(url) {
  const target = direct ? url : READER + url;
  for (let attempt = 0; attempt < 4; attempt++) {
    try {
      const response = await fetch(target, {
        headers: { "user-agent": UA },
        signal: AbortSignal.timeout(30000),
      });
      if (response.ok) return await response.text();
      if (response.status === 404) return null;
    } catch {
      /* retry */
    }
    // The reader proxy allows ~20 requests a minute and a rejected one still
    // counts, so a short retry usually lands in the same exhausted window.
    // Back off hard enough to reach a refilled one.
    await sleep(4000 + 2000 * attempt);
  }
  return null;
}

/** Lowercase letters and digits, every other character a space, runs joined.
 * Mirrors gspot_discovery::search_term. */
function searchTerm(title) {
  let term = "";
  let pendingSpace = false;
  for (const c of title) {
    if (/[\p{L}\p{N}]/u.test(c)) {
      if (pendingSpace && term) term += "+";
      pendingSpace = false;
      term += c.toLowerCase();
    } else {
      pendingSpace = true;
    }
  }
  return term;
}

const ROMAN = {
  i: "1", ii: "2", iii: "3", iv: "4", v: "5", vi: "6",
  vii: "7", viii: "8", ix: "9", x: "10", xi: "11", xii: "12",
};

/** A comparable form of a title: lowercase tokens, roman numerals folded to
 * digits ("Might and Magic III" reads as "might and magic 3"), punctuation
 * and version noise collapsed to single spaces. */
function normalize(title) {
  return title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
    .split(" ")
    .map((token) => ROMAN[token] ?? token)
    .join(" ");
}

/** Keeps the info-hash, the display name and a few trackers. */
function trimMagnet(magnet) {
  const [head, ...params] = magnet.split("&");
  const kept = [];
  let trackers = 0;
  for (const param of params) {
    if (param.startsWith("xt=") || param.startsWith("dn=")) kept.push(param);
    else if (param.startsWith("tr=") && trackers < MAX_TRACKERS) {
      kept.push(param);
      trackers++;
    }
  }
  const trimmed = [head, ...kept].join("&");
  return trimmed.length <= MAX_MAGNET ? trimmed : null;
}

/** The first magnet link in a post page's markdown, unescaped and trimmed. */
function firstMagnet(markdown) {
  const match = markdown.match(/\]\((magnet:[^)\s]+)\)/);
  if (!match) return null;
  const unescaped = match[1]
    .replace(/&amp;/g, "&")
    .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(Number(code)));
  return trimMagnet(unescaped);
}

/** The post links on a search page: [Continue reading <title>](<url>). */
function searchResults(markdown) {
  const results = [];
  const pattern = /\[Continue reading ([^\]]+?)→?\]\((https:\/\/fitgirl-repacks\.site\/[^)\s]+)\)/g;
  for (const match of markdown.matchAll(pattern)) {
    const title = match[1]
      .replace(/^Continue reading\s*/, "")
      .replace(/→\s*$/, "")
      .trim();
    if (title) results.push({ title, url: match[2] });
  }
  return results;
}

/** The best result for `title`. The game's name must appear as a whole-word
 * run in the post title (never the first result by default — search can rank a
 * sequel or bundle first). Candidates are ranked by what follows the name:
 *   0  an exact title, or a name followed by a version/build/DLC marker — the
 *      base-game post, e.g. "Hollow Knight v1.5…";
 *   1  a name followed by a bare single digit — a sequel number, e.g. "Frostpunk 2";
 *   2  a name followed by any other word — a variant or sequel name, e.g.
 *      "Hollow Knight: Silksong…".
 * Ties go to the shortest title. */
function bestResult(results, title) {
  const phrase = normalize(title);
  if (!phrase) return null;
  const phraseTokens = phrase.split(" ");
  let best = null;
  let bestScore = Infinity;
  let bestLength = Infinity;
  for (const result of results) {
    const normalized = normalize(result.title);
    const tokens = normalized.split(" ");
    let start = -1;
    for (let i = 0; i + phraseTokens.length <= tokens.length; i++) {
      if (tokens.slice(i, i + phraseTokens.length).join(" ") === phrase) {
        start = i;
        break;
      }
    }
    if (start < 0) continue;
    const tail = tokens.slice(start + phraseTokens.length);
    let score;
    if (tail.length === 0) score = 0;
    else {
      const first = tail[0];
      const versionLike =
        /^v\d/.test(first) ||
        /^\d{2,}/.test(first) ||
        first === "build" ||
        /^dlcs?\b/.test(first);
      if (versionLike) score = 0;
      else if (/^\d$/.test(first)) score = 1;
      else score = 2;
    }
    if (score < bestScore || (score === bestScore && normalized.length < bestLength)) {
      best = result;
      bestScore = score;
      bestLength = normalized.length;
    }
  }
  return best;
}

const catalog = JSON.parse(readFileSync(catalogPath, "utf8"));
const games = (catalog.games ?? []).slice(0, limit || undefined);
const magnets = existingPath
  ? JSON.parse(readFileSync(existingPath, "utf8")).magnets ?? {}
  : {};
const postCache = new Map();

let matched = 0;
let kept = 0;
const misses = [];
// Writes the map so far. Called periodically so a long run over the slow reader
// proxy leaves a usable file even if it is interrupted; --existing resumes it.
const flush = () => {
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, JSON.stringify({ fetched: games.length, matched, kept, magnets }, null, 1) + "\n");
};
console.log(
  `fetching magnets for ${games.length} games${existingPath ? ` (seeding ${Object.keys(magnets).length} from ${existingPath}${refetch ? ", refetching all" : ", keeping existing"})` : ""}${direct ? " via the origin" : " via the reader proxy"}`,
);

for (let index = 0; index < games.length; index++) {
  const game = games[index];
  if (index > 0 && index % 25 === 0) {
    flush();
    console.log(`${index}/${games.length}: ${kept} kept, ${matched} fetched`);
  }
  if (magnets[game.id] !== undefined && !refetch) {
    kept++;
    continue;
  }
  const term = searchTerm(game.title);
  if (!term) {
    misses.push(`${game.id} ${game.title}: no searchable name`);
    continue;
  }
  const searchPage = await getText(`${BASE}/?s=${term}`);
  await sleep(delayMs);
  if (searchPage === null) {
    misses.push(`${game.id} ${game.title}: the search page did not load`);
    continue;
  }
  const best = bestResult(searchResults(searchPage), game.title);
  if (!best) {
    misses.push(`${game.id} ${game.title}: no matching post`);
    continue;
  }
  let magnet = postCache.get(best.url);
  if (magnet === undefined) {
    const postPage = await getText(best.url);
    await sleep(delayMs);
    magnet = postPage === null ? null : firstMagnet(postPage);
    postCache.set(best.url, magnet);
  }
  if (!magnet) {
    misses.push(`${game.id} ${game.title}: the post has no magnet (${best.url})`);
    continue;
  }
  magnets[game.id] = magnet;
  matched++;
}

flush();
console.log(`\n${matched} fetched + ${kept} kept = ${matched + kept} of ${games.length}; wrote ${out}`);
for (const miss of misses) console.log(`MISS ${miss}`);
