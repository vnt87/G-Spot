import { test } from "node:test";
import { strict as assert } from "node:assert";
import { SETTINGS_TABS, moveSettingsRow, moveSettingsTab } from "../src/settingsNavigation.ts";

test("settings categories cover every existing setting exactly once", () => {
  assert.deepEqual(SETTINGS_TABS.flatMap((tab) => [...tab.rows]).sort((a, b) => a - b), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
});

test("row navigation stays within the selected category", () => {
  assert.equal(moveSettingsRow("display", 0, 1), 4);
  assert.equal(moveSettingsRow("display", 0, -1), 0);
  assert.equal(moveSettingsRow("audio", 7, 1), 7);
});

test("shoulder navigation wraps across categories", () => {
  assert.equal(moveSettingsTab("display", -1), "general");
  assert.equal(moveSettingsTab("general", 1), "display");
});
