import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const cssSource = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

test("source logo shares the hero status row and is not overlaid on game cards", () => {
  const heroStatusRow = appSource.indexOf('className="hero-status-row"');
  const heroStatus = appSource.indexOf('<p className="status">{statusLabel}</p>', heroStatusRow);
  const heroSourceMark = appSource.indexOf('className="hero-source-mark"', heroStatusRow);
  const shelfMarkup = appSource.indexOf('<div className={reorderState ? "shelf is-rearranging" : "shelf"}');
  const heroStatusRowEnd = appSource.indexOf("</div>", heroSourceMark);
  const cardSourceBadge = appSource.indexOf('className="card-source-badge"', shelfMarkup);

  assert.ok(heroStatusRow >= 0, "hero status row should exist");
  assert.ok(heroStatus > heroStatusRow, "status text should be inside the status row");
  assert.ok(heroSourceMark > heroStatus, "source logo should share the status row");
  assert.ok(heroStatusRowEnd > heroSourceMark && heroStatusRowEnd < shelfMarkup, "status row should close after its source mark");
  assert.match(
    appSource,
    /steamSourceIcon from "\.\/assets\/source-icons\/steam\.svg"/,
    "Steam should use a compact vector mark rather than the square badge",
  );
  assert.match(
    cssSource,
    /\.hero-source-mark\s*\{[^}]*height:\s*1\.25em;[^}]*font-size:\s*clamp\(18px,\s*1\.35vw,\s*24px\)/s,
    "source marks should use the status text size and a full-line height",
  );
  assert.match(
    cssSource,
    /\.hero-source-mark img\s*\{[^}]*height:\s*1\.25em;[^}]*filter:[^}]*\}/s,
    "source mark artwork should fill the status line and keep its tint",
  );
  assert.match(
    cssSource,
    /\.hero-status-row\s*\{[^}]*margin-top:\s*0\.85em/s,
    "the spacing above the status line should belong to the row, not its text child",
  );
  assert.match(
    cssSource,
    /\.hero-status-row \.status\s*\{[^}]*margin:\s*0/s,
    "status text and its source mark should align on the same centered line",
  );
  assert.equal(cardSourceBadge, -1, "source logo should not be placed over a card");
});
