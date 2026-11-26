import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const cssSource = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

test("carousel recenters when the insertion gap changes", () => {
  assert.match(
    appSource,
    /const place = \(\) => \{[\s\S]*?\n  \}, \[index, games, loaded, screen, reorderState\]\);/,
  );
});

test("rearrangement dims non-card UI while keeping the shelf above the dimmer", () => {
  assert.match(appSource, /reorderState && <div className="reorder-dim" aria-hidden="true" \/>/);
  assert.match(appSource, /className=\{reorderState \? "shelf is-rearranging" : "shelf"\}/);
  assert.match(cssSource, /\.reorder-dim\s*\{[^}]*z-index:\s*2/s);
  assert.match(cssSource, /\.shelf\.is-rearranging\s*\{[^}]*z-index:\s*3/s);
});

test("hero activation is ignored while rearrangement is active", () => {
  assert.match(
    appSource,
    /onClick=\{\(\) => \{\s*if \(!settingsOpen && !reorderRef\.current\) activateRef\.current\(\);/,
  );
});

test("rearranged shelf permits vertical lift and the lifted card stays full-size", () => {
  assert.match(cssSource, /\.shelf\.is-rearranging\s*\{[^}]*overflow-x:\s*clip;[^}]*overflow-y:\s*visible/s);
  assert.match(
    cssSource,
    /\.card\.reorder-lifted\s*\{[^}]*top:\s*-32px;[^}]*transform:\s*translateX\(-50%\);/s,
  );
  assert.doesNotMatch(cssSource, /\.card\.reorder-lifted\s*\{[^}]*scale\(/s);
});

test("held card transform is preserved in Physical and Famicom themes", () => {
  assert.match(cssSource, /html\[data-theme="skeu"\] \.card\.reorder-lifted\s*\{[^}]*transform:\s*translateX\(-50%\)/s);
  assert.match(cssSource, /html\[data-theme="famicom"\] \.card\.reorder-lifted\s*\{[^}]*transform:\s*translateX\(-50%\)/s);
});

test("reduced-motion lift keeps the card full-size and preserves themed selectors", () => {
  const reducedMotionThemeRules = cssSource.slice(
    cssSource.lastIndexOf("@media (prefers-reduced-motion: reduce)"),
  );
  assert.match(
    reducedMotionThemeRules,
    /html\[data-theme="skeu"\] \.card\.reorder-lifted,[\s\S]*?html\[data-theme="famicom"\] \.card\.reorder-lifted\s*\{[^}]*translateX\(-50%\)/,
  );
});

test("keyboard input remains gated while an order save is pending", () => {
  assert.match(appSource, /if \(reorderRef\.current\) \{\s*if \(reorderSavingRef\.current\) return;[\s\S]*?shiftReorder/);
});
