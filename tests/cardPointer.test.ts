import assert from "node:assert/strict";
import test from "node:test";
import { pointerSelection } from "../src/cardPointer.ts";

test("pointer clicking the selected card does not request activation or another selection", () => {
  assert.equal(pointerSelection(2, 2), null);
});

test("pointer clicking another card requests selection of that card", () => {
  assert.equal(pointerSelection(2, 5), 5);
});
