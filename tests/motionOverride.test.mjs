import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { translate } from "../src/i18n.ts";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const settingsSource = readFileSync(new URL("../src/Settings.tsx", import.meta.url), "utf8");
const cssSource = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

test("the persisted Always animate preference applies and rolls back the root override", () => {
  assert.match(appSource, /setAlwaysAnimate\(shelf\.alwaysAnimate\)/);
  assert.match(appSource, /dataset\.motion\s*=\s*"always"/);
  assert.match(appSource, /delete document\.documentElement\.dataset\.motion/);
  assert.match(appSource, /saveAlwaysAnimate\(always\)/);
  assert.match(appSource, /onAlwaysAnimate=\{applyAlwaysAnimate\}/);
});

test("Always animate is an accessible eleventh setting and navigation reaches Done", () => {
  assert.match(settingsSource, /id="always-animate"/);
  assert.match(settingsSource, /role="switch"/);
  assert.match(settingsSource, /aria-checked=\{alwaysAnimate\}/);
  assert.match(settingsSource, /onAlwaysAnimate\(!alwaysAnimate\)/);
  assert.match(settingsSource, /row === 9/);
  assert.match(settingsSource, /11\s*</);
  assert.match(settingsSource, /row === 10[\s\S]*?keep-display-awake/);
  assert.match(settingsSource, /row === 11[\s\S]*?setting-done/);
  assert.match(appSource, /moveSettingsFocus\(event\.key === "ArrowUp" \? -1 : 1\)/);
  assert.match(appSource, /moveSettingsFocus\(1\)/);
  assert.match(appSource, /rowRef\.current === 9\) document\.getElementById\("always-animate"\)\?\.click\(\)/);
  assert.match(appSource, /rowRef\.current === 10\) document\.getElementById\("keep-display-awake"\)\?\.click\(\)/);
});

test("motion override copy and setting count are localized", () => {
  assert.equal(translate("en", "alwaysAnimate"), "Always animate");
  assert.match(translate("en", "alwaysAnimateDescription"), /card transitions.*rearrangement/i);
  assert.equal(translate("vi", "alwaysAnimate"), "Luôn chạy hoạt ảnh");
  assert.match(translate("vi", "alwaysAnimateDescription"), /chuyển thẻ.*sắp xếp/i);
  assert.equal(translate("en", "settingCount"), "Eleven settings");
  assert.equal(translate("vi", "settingCount"), "Mười một cài đặt");
});

test("reduced-motion overrides restore only card and rearrangement motion", () => {
  const reducedMotionRules = cssSource.slice(
    cssSource.indexOf("@media (prefers-reduced-motion: reduce)"),
    cssSource.indexOf(".shell.is-settings .hero"),
  );
  assert.match(reducedMotionRules, /html\[data-motion="always"\] \.card\s*\{[^}]*transition:\s*transform/s);
  assert.match(reducedMotionRules, /html\[data-motion="always"\] \.track\.is-settled\s*\{[^}]*transition:\s*transform/s);
  assert.match(reducedMotionRules, /html\[data-motion="always"\] \.card\.is-shuffle-in-next[\s\S]*?card-shuffle-in-next/);
  assert.match(reducedMotionRules, /html\[data-motion="always"\] \.card\.reorder-lifted\.is-raising\s*\{[^}]*reorder-raise/);
  assert.match(reducedMotionRules, /html\[data-motion="always"\] \.card\.reorder-lifted\.is-dropping\s*\{[^}]*reorder-drop/);
  assert.doesNotMatch(reducedMotionRules, /html\[data-motion="always"\] \.hero-copy/);
});
