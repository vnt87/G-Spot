import { test } from "node:test";
import { strict as assert } from "node:assert";
import { DEPENDENT_SAVE_SYNC_ROWS, SETTINGS_TABS, moveSettingsRow, moveSettingsTab } from "../src/settingsNavigation.ts";

test("settings categories cover every existing setting exactly once", () => {
  assert.deepEqual(SETTINGS_TABS.flatMap((tab) => [...tab.rows]).sort((a, b) => a - b), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
});

test("row navigation stays within the selected category", () => {
  assert.equal(moveSettingsRow("general", 0, 1), 1);
  assert.equal(moveSettingsRow("general", 1, 1), 4);
  assert.equal(moveSettingsRow("general", 0, -1), 0);
  assert.equal(moveSettingsRow("audio", 7, 1), 7);
});

test("keep-display-awake row is skipped where the platform cannot inhibit display sleep", () => {
  assert.equal(moveSettingsRow("general", 9, 1), 10);
  assert.equal(moveSettingsRow("general", 9, 1, true), 10);
  assert.equal(moveSettingsRow("general", 9, 1, false, false), 9);
});

test("the Home button row is shown only when Windows reports it, and it is the last General row", () => {
  assert.equal(moveSettingsRow("general", 10, 1, true, true), 20);
  assert.equal(moveSettingsRow("general", 10, 1, true, false), 10);
  assert.equal(moveSettingsRow("general", 20, 1, true, true), 20);
  assert.equal(moveSettingsRow("general", 20, -1, true, true), 10);
});

test("shoulder navigation wraps across categories", () => {
  assert.equal(moveSettingsTab("general", -1), "savesync");
  assert.equal(moveSettingsTab("savesync", 1), "general");
});

test("the git sync row is the last Save sync row and navigation stops there", () => {
  assert.equal(moveSettingsRow("savesync", 18, 1), 19);
  assert.equal(moveSettingsRow("savesync", 19, 1), 19);
  assert.equal(moveSettingsRow("savesync", 19, -1), 18);
});

test("dimmed Save sync rows are stepped over in both directions", () => {
  const off = DEPENDENT_SAVE_SYNC_ROWS;
  assert.equal(moveSettingsRow("savesync", 13, 1, true, true, off), 14);
  assert.equal(moveSettingsRow("savesync", 14, 1, true, true, off), 15);
  assert.equal(moveSettingsRow("savesync", 15, 1, true, true, off), 15);
  assert.equal(moveSettingsRow("savesync", 15, -1, true, true, off), 14);
  assert.equal(moveSettingsRow("savesync", 17, -1, true, true, off), 15);
  assert.equal(moveSettingsRow("savesync", 15, 1, true, true, []), 16);
  assert.equal(moveSettingsRow("savesync", 15, 1, true, true, [16]), 17);
});
