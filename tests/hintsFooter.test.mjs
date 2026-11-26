import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { translate } from "../src/i18n.ts";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const cssSource = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

const footerSource = appSource.slice(
  appSource.indexOf('<footer className="hints"'),
  appSource.indexOf("</footer>", appSource.indexOf('<footer className="hints"')),
);

test("shelf footer omits the obvious horizontal movement and fullscreen hints", () => {
  assert.doesNotMatch(
    footerSource,
    /<kbd>\{controllerConnected \? "D-pad \/ stick" : "← →"\}<\/kbd>\s*<span>\{t\("move"\)\}<\/span>/,
  );
  assert.doesNotMatch(footerSource, /<kbd>F11<\/kbd>/);
});

test("shelf footer labels use the requested concise wording in both languages", () => {
  assert.equal(translate("en", "cover"), "Cover");
  assert.equal(translate("vi", "cover"), "Bìa");
  assert.equal(translate("en", "rearrange"), "Move");
  assert.equal(translate("vi", "rearrange"), "Di chuyển");
  assert.equal(translate("en", "muteBgmHint"), "Mute BGM");
  assert.equal(translate("en", "unmuteBgmHint"), "Unmute BGM");
  assert.equal(translate("vi", "muteBgmHint"), "Tắt BGM");
  assert.equal(translate("vi", "unmuteBgmHint"), "Bật BGM");
});

test("footer hints stay on one row and scale with available width", () => {
  const hints = [...cssSource.matchAll(/\.hints\s*\{([^}]*)\}/g)]
    .map((match) => match[1])
    .find((declarations) => /display:\s*flex/.test(declarations)) ?? "";
  assert.match(hints, /flex-wrap:\s*nowrap/);
  assert.match(hints, /font-size:\s*clamp\(/);
});
