import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { translate } from "../src/i18n.ts";
import { stepGameManagementChoice } from "../src/gameManagement.ts";

const appSource = readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8");
const shelfSource = readFileSync(new URL("../src/shelf.ts", import.meta.url), "utf8");
const rustSource = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");

test("game management choices cycle through only the available actions", () => {
  assert.equal(stepGameManagementChoice("cancel", 1, true), "remove");
  assert.equal(stepGameManagementChoice("remove", 1, true), "uninstall");
  assert.equal(stepGameManagementChoice("uninstall", 1, true), "cancel");
  assert.equal(stepGameManagementChoice("cancel", -1, true), "uninstall");
  assert.equal(stepGameManagementChoice("uninstall", -1, true), "remove");
  assert.equal(stepGameManagementChoice("remove", 1, false), "cancel");
  assert.equal(stepGameManagementChoice("cancel", 1, false), "remove");
});

test("manual removal copy is distinct and localized", () => {
  assert.equal(translate("en", "manageGameTitle", { title: "Orbit" }), "Manage Orbit");
  assert.equal(translate("en", "removeFromGSpot"), "Remove from G-Spot");
  assert.match(translate("en", "removeFromShelfDescription"), /does not uninstall the game/i);
  assert.equal(translate("vi", "manageGameTitle", { title: "Orbit" }), "Quản lý Orbit");
  assert.equal(translate("vi", "removeFromGSpot"), "Xóa khỏi G-Spot");
  assert.match(translate("vi", "removeFromShelfDescription"), /không bị gỡ cài đặt/i);
});

test("the management dialog keeps manual removal available without an uninstaller", () => {
  assert.match(appSource, /confirmRemoveFromShelf/);
  assert.match(appSource, /removeConfirmOpen/);
  const removeButton = /<button[\s\S]*?ref=\{removeFromShelfRef\}[\s\S]*?<\/button>/.exec(appSource)?.[0] ?? "";
  assert.match(removeButton, /disabled=\{uninstallBusy\}/);
  assert.match(appSource, /<p>\{t\("removeFromShelfDescription"\)\}<\/p>/);
  assert.match(appSource, /disabled=\{!uninstallPlan \|\| Boolean\(uninstallError\) \|\| uninstallBusy\}/);
  assert.match(appSource, /setRemoveConfirmOpen\(true\)/);
  assert.match(appSource, /removeBusy/);
});

test("keyboard and gamepad both navigate and confirm all three management choices", () => {
  assert.match(appSource, /stepGameManagementChoice\(\s*uninstallChoiceRef\.current,\s*event\.key === "ArrowLeft" \? -1 : 1,/);
  assert.match(appSource, /stepGameManagementChoice\(\s*uninstallChoiceRef\.current,\s*left \? -1 : 1,/);
  assert.match(appSource, /uninstallChoiceRef\.current === "remove"\)\s*void confirmRemoveFromShelf\(\)/);
});

test("manual removal IPC is separate from uninstall and never invokes an uninstaller", () => {
  assert.match(shelfSource, /invoke<Shelf>\("remove_game", \{ gameId: id \}\)/);
  const removeCommand = /fn remove_game\([\s\S]*?\n}\n/.exec(rustSource)?.[0] ?? "";
  assert.notEqual(removeCommand, "");
  assert.doesNotMatch(removeCommand, /uninstall_plan_for|shell_run|uninstall_game/);
});

test("launcher scans refresh the reconciled shelf before composing a save", () => {
  const scanFlow = /const discovered = await scanInstalledGames\(\);([\s\S]*?)const additions = discovered\.filter/.exec(appSource)?.[1] ?? "";
  assert.match(scanFlow, /await loadShelf\(\)/);
  assert.match(scanFlow, /applyShelf\(freshShelf\.games/);
});
