// Fetches GOG's public catalog and each game's system requirements into a raw
// JSON file. Run by a maintainer when publishing a catalog; the app never runs it.
//
//   node tools/catalog/gog-fetch.mjs --out tools/catalog/out/raw.json \
//     --orders trending,bestselling,reviewsRating,releaseDate --per-order 300 \
//     --existing tools/catalog/out/raw400.json
//
// Options (all optional):
//   --orders      comma list of GOG sort orders, each taken as `desc:<name>`
//   --per-order   how many accepted games to take from each order (default 100)
//   --existing    an earlier raw file; its games are reused, not fetched again
//   --since       only games released in this year or later (default: any)
//   --min-reviews only games with at least this many reviews (default: 0)
//   --delay       milliseconds between requests (default 400)
//
// Facts only (ids, titles, requirement text, a cover URL). Nothing is rehosted.
// Requests are throttled and sent one at a time. GOG's endpoints are undocumented
// and may change; every page that does not parse is skipped and reported.
// Demos, soundtracks and games that are not released yet are never taken.

import { mkdirSync, writeFileSync, existsSync, readFileSync } from "node:fs";
import { dirname } from "node:path";

const args = Object.fromEntries(
  process.argv.slice(2).reduce((pairs, arg, i, all) => {
    if (arg.startsWith("--")) pairs.push([arg.slice(2), all[i + 1]]);
    return pairs;
  }, []),
);
const orders = (args.orders ?? "trending").split(",");
const perOrder = Number(args["per-order"] ?? args.limit ?? 100);
const out = args.out ?? "tools/catalog/out/raw.json";
const delayMs = Number(args.delay ?? 400);
const since = args.since ? Number(args.since) : 0;
const minReviews = Number(args["min-reviews"] ?? 0);
const UA = "gspot-catalog-builder/1";
const MAX_PAGES = 80;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function getText(url) {
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const response = await fetch(url, { headers: { "user-agent": UA } });
      if (response.ok) return await response.text();
      if (response.status === 404) return null;
    } catch {
      /* retry */
    }
    await sleep(1500 * (attempt + 1));
  }
  return null;
}

/** The JSON array that follows `"key":` in `text`, found by bracket matching. */
function arrayAfter(text, key) {
  const at = text.indexOf(`"${key}":[`);
  if (at < 0) return null;
  const start = text.indexOf("[", at);
  let depth = 0;
  let inString = false;
  for (let i = start; i < text.length; i++) {
    const c = text[i];
    if (inString) {
      if (c === "\\") i++;
      else if (c === '"') inString = false;
    } else if (c === '"') inString = true;
    else if (c === "[") depth++;
    else if (c === "]" && --depth === 0) {
      try {
        return JSON.parse(text.slice(start, i + 1));
      } catch {
        return null;
      }
    }
  }
  return null;
}

function flatten(requirements) {
  const row = {};
  for (const item of requirements ?? []) row[item.id] = String(item.description ?? "").trim();
  return row;
}

function windowsRequirements(page) {
  const systems = arrayAfter(page, "supportedOperatingSystems");
  const windows = systems?.find((s) => s.operatingSystem?.name === "windows");
  if (!windows) return null;
  const find = (type) => windows.systemRequirements?.find((r) => r.type === type);
  const minimum = flatten(find("minimum")?.requirements);
  const recommended = find("recommended") ? flatten(find("recommended").requirements) : null;
  return Object.keys(minimum).length ? { minimum, recommended } : null;
}

const today = new Date().toISOString().slice(0, 10).replaceAll("-", ".");

/** Whether a catalog product is a real, released game worth fetching. */
function acceptable(product) {
  if (/\b(demo|soundtrack|prologue|playtest)\b/i.test(product.title ?? "")) return false;
  const released = product.releaseDate ?? "";
  if (!released || released > today) return false;
  if (since && Number(released.slice(0, 4)) < since) return false;
  if ((product.reviewsCount ?? 0) < minReviews) return false;
  return true;
}

async function listOrder(order, count, skip) {
  const picked = [];
  for (let page = 1; picked.length < count && page <= MAX_PAGES; page++) {
    const url =
      "https://catalog.gog.com/v1/catalog?limit=48&productType=in:game&page=" +
      `${page}&order=desc:${order}&countryCode=US&locale=en-US&currencyCode=USD` +
      "&systems=in:windows";
    const body = await getText(url);
    const json = body ? JSON.parse(body) : null;
    if (!json?.products?.length) break;
    for (const product of json.products) {
      const id = String(product.id);
      if (picked.length >= count) break;
      if (!acceptable(product) || picked.some((p) => String(p.id) === id)) continue;
      picked.push(product);
    }
    await sleep(delayMs);
  }
  return picked;
}

/// `--backfill true`: add releaseDate, reviewsCount and features to games in --existing that
/// lack them, from catalog listing pages only (no store pages), then write --out.
if (args.backfill) {
  const file = JSON.parse(readFileSync(args.existing, "utf8"));
  const missing = new Map(file.games.filter((g) => g.features === undefined).map((g) => [g.gogId, g]));
  console.error(`backfilling ${missing.size} games`);
  for (const order of ["trending", "bestselling", "reviewsRating", "releaseDate"]) {
    for (let page = 1; missing.size > 0 && page <= MAX_PAGES; page++) {
      const url =
        "https://catalog.gog.com/v1/catalog?limit=48&productType=in:game&page=" +
        `${page}&order=desc:${order}&countryCode=US&locale=en-US&currencyCode=USD&systems=in:windows`;
      const body = await getText(url);
      const json = body ? JSON.parse(body) : null;
      if (!json?.products?.length) break;
      for (const product of json.products) {
        const game = missing.get(String(product.id));
        if (!game) continue;
        game.releaseDate = product.releaseDate ?? "";
        game.reviewsCount = product.reviewsCount ?? 0;
        game.features = (product.features ?? []).map((f) => f.slug);
        missing.delete(String(product.id));
      }
      await sleep(delayMs);
    }
  }
  for (const game of missing.values()) {
    game.releaseDate ??= "";
    game.reviewsCount ??= 0;
    game.features = [];
  }
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, JSON.stringify(file, null, 1) + "\n");
  console.error(`wrote ${file.games.length} games, ${missing.size} without metadata -> ${out}`);
  process.exit(0);
}

const raw = [];
const known = new Set();
if (args.existing && existsSync(args.existing)) {
  for (const game of JSON.parse(readFileSync(args.existing, "utf8")).games) {
    raw.push(game);
    known.add(game.gogId);
  }
  console.error(`reusing ${raw.length} games from ${args.existing}`);
}

const skipped = [];
for (const order of orders) {
  const listed = await listOrder(order, perOrder, known);
  const fresh = listed.filter((p) => !known.has(String(p.id)));
  console.error(`${order}: ${listed.length} accepted, ${fresh.length} new`);
  for (const [i, product] of fresh.entries()) {
    known.add(String(product.id));
    const page = await getText(product.storeLink);
    const parsed = page ? windowsRequirements(page) : null;
    if (!parsed) {
      skipped.push({ slug: product.slug, reason: page ? "no windows requirements" : "no page" });
    } else {
      raw.push({
        gogId: String(product.id),
        slug: product.slug,
        title: product.title,
        developers: product.developers ?? [],
        genres: (product.genres ?? []).map((g) => g.name),
        releaseDate: product.releaseDate ?? "",
        reviewsCount: product.reviewsCount ?? 0,
        features: (product.features ?? []).map((f) => f.slug),
        coverVertical: product.coverVertical ?? "",
        storeLink: product.storeLink,
        ...parsed,
      });
    }
    if ((i + 1) % 25 === 0) console.error(`  ${order} ${i + 1}/${fresh.length}`);
    await sleep(delayMs);
  }
  // Save after every order so an interrupted run keeps its progress.
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, JSON.stringify({ fetched: raw.length, skipped, games: raw }, null, 1) + "\n");
}

console.error(`wrote ${raw.length} games, skipped ${skipped.length} -> ${out}`);
