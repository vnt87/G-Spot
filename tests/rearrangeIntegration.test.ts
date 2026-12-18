import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const cssSource = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

test("carousel recenters when the insertion gap changes", () => {
  assert.match(
    appSource,
    /const place = \(\) => \{[\s\S]*?\n  \}, \[index, games, loaded, screen, reorderState, mode\]\);/,
  );
});

test("rearrangement dims non-card UI while keeping the shelf above the dimmer", () => {
  assert.match(appSource, /reorderState && <div className="reorder-dim" aria-hidden="true" \/>/);
  assert.match(appSource, /className=\{reorderState \? "shelf is-rearranging" : "shelf"\}/);
  assert.match(cssSource, /\.reorder-dim\s*\{[^}]*z-index:\s*2/s);
  assert.match(cssSource, /\.shelf\.is-rearranging\s*\{[^}]*z-index:\s*3/s);
});

test("clicking the hero area cannot activate the selected game", () => {
  const hero = appSource.match(/<section\s+className="hero"[\s\S]*?>/);
  assert.ok(hero);
  assert.doesNotMatch(hero[0], /\bonClick=/);
});

test("rearranged shelf permits vertical lift and the lifted card stays full-size", () => {
  assert.match(cssSource, /\.shelf\.is-rearranging\s*\{[^}]*overflow-x:\s*clip;[^}]*overflow-y:\s*visible/s);
  assert.match(
    cssSource,
    /\.card\.reorder-lifted\s*\{[^}]*top:\s*var\(--reorder-top\);[^}]*transform:\s*translateX\(-50%\);/s,
  );
  assert.doesNotMatch(cssSource, /\.card\.reorder-lifted\s*\{[^}]*scale\(/s);
  assert.match(appSource, /getBoundingClientRect\(\)\.top\s*-\s*shelf\.getBoundingClientRect\(\)\.top/);
  assert.match(appSource, /heroTitleRef/);
});

test("rearrangement raises and drops the card before clearing its state", () => {
  assert.match(appSource, /type ReorderPhase\s*=\s*"raising"\s*\|\s*"held"\s*\|\s*"dropping"/);
  assert.match(
    appSource,
    /reorderPhase === "raising" &&\s*\(event\.animationName === "reorder-raise" \|\|\s*event\.animationName === "reorder-fade-in"\)/,
  );
  assert.match(appSource, /onAnimationEnd=\{\(event\) => \{[\s\S]*?reorderPhase === "dropping"[\s\S]*?complete\?\.\(\)/);
  assert.match(appSource, /dropReorder\(\(\) => \{\s*setReorder\(null\);/);
  assert.match(cssSource, /\.card\.reorder-lifted\.is-raising\s*\{[^}]*animation:\s*reorder-raise/);
  assert.match(cssSource, /\.card\.reorder-lifted\.is-dropping\s*\{[^}]*animation:\s*reorder-drop/);
  assert.match(cssSource, /@keyframes reorder-raise/);
  assert.match(cssSource, /@keyframes reorder-drop/);
});

test("reorder animations use opacity-only motion for reduced-motion preferences", () => {
  const reducedMotionRules = cssSource.slice(cssSource.lastIndexOf("@media (prefers-reduced-motion: reduce)"));
  assert.match(reducedMotionRules, /\.card\.reorder-lifted\.is-raising\s*\{[^}]*animation:\s*reorder-fade-in/);
  assert.match(reducedMotionRules, /\.card\.reorder-lifted\.is-dropping\s*\{[^}]*animation:\s*reorder-fade-out/);
});

test("keyboard input remains gated while an order save is pending", () => {
  assert.match(appSource, /if \(reorderRef\.current\) \{\s*if \(reorderSavingRef\.current\) return;[\s\S]*?shiftReorder/);
});
