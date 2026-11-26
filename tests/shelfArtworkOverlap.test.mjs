import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const css = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");

function declarationsFor(selector) {
  const escapedSelector = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(`${escapedSelector}\\s*\\{([^}]*)\\}`).exec(css)?.[1] ?? "";
}

test("shelf clips carousel cards horizontally but allows vertical overlap", () => {
  const shelf = declarationsFor(".shelf");
  assert.match(shelf, /overflow-x:\s*clip/);
  assert.match(shelf, /overflow-y:\s*visible/);
});

test("hero copy paints above artwork that extends into its area", () => {
  assert.match(declarationsFor(".hero"), /z-index:\s*2/);
});

test("cards keep their own rounded artwork clipping", () => {
  assert.match(declarationsFor(".card"), /overflow:\s*hidden/);
});
