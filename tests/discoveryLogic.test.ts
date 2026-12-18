import assert from "node:assert/strict";
import test from "node:test";
import {
  canSwitchMode,
  filterByGenres,
  nextByRect,
  toggleGenre,
  isModeShortcut,
  nextCoverIndex,
  otherMode,
  rowMeetsRecommended,
  wrapIndex,
} from "../src/discoveryLogic.ts";
import { translate } from "../src/i18n.ts";

const idle = { supported: true, screen: "shelf" as const, dialogOpen: false, reordering: false };

test("the index wraps in both directions and survives an empty shelf", () => {
  assert.equal(wrapIndex(0, -1, 5), 4);
  assert.equal(wrapIndex(4, 1, 5), 0);
  assert.equal(wrapIndex(2, 1, 5), 3);
  assert.equal(wrapIndex(3, 1, 0), 0);
});

test("only Ctrl+Shift+D switches mode", () => {
  const base = { key: "D", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false };
  assert.equal(isModeShortcut(base), true);
  assert.equal(isModeShortcut({ ...base, key: "d" }), true);
  assert.equal(isModeShortcut({ ...base, shiftKey: false }), false);
  assert.equal(isModeShortcut({ ...base, ctrlKey: false }), false);
  assert.equal(isModeShortcut({ ...base, altKey: true }), false);
  assert.equal(isModeShortcut({ ...base, key: "s" }), false);
});

test("modes toggle", () => {
  assert.equal(otherMode("local"), "discovery");
  assert.equal(otherMode("discovery"), "local");
});

test("mode switching is blocked off the plain shelf", () => {
  assert.equal(canSwitchMode(idle), true);
  assert.equal(canSwitchMode({ ...idle, supported: false }), false);
  assert.equal(canSwitchMode({ ...idle, screen: "settings" }), false);
  assert.equal(canSwitchMode({ ...idle, dialogOpen: true }), false);
  assert.equal(canSwitchMode({ ...idle, reordering: true }), false);
});

test("covers load nearest to the focus first and skip finished ones", () => {
  const ids = ["a", "b", "c", "d", "e", "f"];
  const done = new Set<string>();
  assert.equal(nextCoverIndex(ids, 3, (id) => done.has(id)), 3);
  done.add("d");
  assert.ok([2, 4].includes(nextCoverIndex(ids, 3, (id) => done.has(id)) as number));
  for (const id of ids) done.add(id);
  assert.equal(nextCoverIndex(ids, 3, (id) => done.has(id)), null);
  assert.equal(nextCoverIndex([], 0, () => false), null);
});

test("covers load across the wrap point, not only forwards", () => {
  const ids = ["a", "b", "c", "d", "e", "f"];
  const done = new Set(["a", "b", "c", "d"]);
  assert.equal(nextCoverIndex(ids, 0, (id) => done.has(id)), 5, "f is one step before a");
});

test("a row meets recommended when none is listed or it is met", () => {
  const row = { kind: "cpu" as const, minimum: 2, recommended: null, detected: 2, recommendedMet: true, estimated: false };
  assert.equal(rowMeetsRecommended(row), true);
  assert.equal(rowMeetsRecommended({ ...row, recommended: 4, recommendedMet: false }), false);
  assert.equal(rowMeetsRecommended({ ...row, recommended: 4, recommendedMet: true }), true);
});

test("Discovery copy exists in English and Vietnamese and fills placeholders", () => {
  const keys = [
    "modeLocal", "modeDiscovery", "modeSwitcher", "browse", "discoveryEyebrow",
    "discoveryMeetsRecommended", "discoveryMeetsMinimum", "discoveryEstimate",
    "discoveryLoading", "discoveryUnclassifiedTitle", "discoveryUnsupportedTitle",
    "discoveryGenresButton", "discoveryOpenStore", "discoveryOpenLinks",
    "discoverySearchAppnetica", "discoverySearchFitgirl",
    "discoveryOpenMenuKeyboard", "discoveryOpenMenuGamepad",
    "discoveryHelpTitle", "discoveryHelpBody", "discoveryBarLegend",
    "discoveryTierLegend1", "discoveryTierLegend2", "discoveryTierLegend3",
    "discoveryTierLegend4", "discoveryTierLegend5", "discoveryTierLegend6",
  ] as const;
  for (const language of ["en", "vi"] as const) {
    for (const key of keys) assert.ok(translate(language, key).length > 0, `${language} ${key}`);
    assert.match(translate(language, "discoveryRow", { need: "Tier 2", have: "Tier 4" }), /Tier 2.*Tier 4/);
    assert.match(translate(language, "discoveryNoMatchesBody", { count: 7 }), /7/);
    assert.match(translate(language, "modeShowing", { mode: "X" }), /X/);
    assert.match(translate(language, "discoveryPosition", { position: 2, count: 9 }), /2.*9/);
    assert.match(translate(language, "discoveryBarLabel", { label: "L", have: "Tier 3", need: "Tier 2" }), /Tier 3.*Tier 2/);
    assert.match(
      translate(language, "discoveryOpenMenuGamepad", { confirm: "A", cancel: "B" }),
      /A.*B/,
    );
    assert.match(
      translate(language, "discoverySearchAppneticaLabel", { title: "X" }),
      /X/,
    );
    assert.match(
      translate(language, "discoverySearchFitgirlLabel", { title: "X" }),
      /X/,
    );
  }
  for (let tier = 1; tier <= 6; tier += 1) {
    assert.ok(translate("en", `discoveryTierLegend${tier}` as "discoveryTierLegend1").startsWith(`${tier} `));
    assert.ok(translate("vi", `discoveryTierLegend${tier}` as "discoveryTierLegend1").startsWith(`${tier} `));
  }
});

test("genre filtering keeps everything when nothing is selected and matches any selected genre", () => {
  const games = [
    { id: "a", genres: ["RPG", "Action"] },
    { id: "b", genres: ["Puzzle"] },
    { id: "c", genres: [] as string[] },
  ];
  assert.deepEqual(filterByGenres(games, []).map((g) => g.id), ["a", "b", "c"]);
  assert.deepEqual(filterByGenres(games, ["rpg"]).map((g) => g.id), ["a"]);
  assert.deepEqual(filterByGenres(games, ["Puzzle", "Action"]).map((g) => g.id), ["a", "b"]);
  assert.deepEqual(filterByGenres(games, ["Racing"]), []);
});

test("toggling a genre adds then removes it without touching the original", () => {
  const original = ["RPG"];
  assert.deepEqual(toggleGenre(original, "Action"), ["RPG", "Action"]);
  assert.deepEqual(toggleGenre(original, "RPG"), []);
  assert.deepEqual(original, ["RPG"]);
});

test("focus moves to the nearest element in the pressed direction", () => {
  // Two rows of chips (0,1,2 / 3,4) and a wide button underneath (5).
  const chip = (left: number, top: number) => ({ left, top, width: 100, height: 40 });
  const rects = [chip(0, 0), chip(110, 0), chip(220, 0), chip(0, 50), chip(110, 50), { left: 0, top: 120, width: 330, height: 50 }];
  assert.equal(nextByRect(rects, 0, "right"), 1);
  assert.equal(nextByRect(rects, 2, "right"), null);
  assert.equal(nextByRect(rects, 1, "left"), 0);
  assert.equal(nextByRect(rects, 1, "down"), 4);
  assert.equal(nextByRect(rects, 2, "down"), 4, "the chip below is closest even if offset");
  assert.equal(nextByRect(rects, 4, "up"), 1);
  assert.equal(nextByRect(rects, 4, "down"), 5);
  assert.equal(nextByRect(rects, 5, "up"), 4, "the nearest chip above the wide button");
  assert.equal(nextByRect(rects, 0, "up"), null);
});
