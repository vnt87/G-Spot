import { test } from "node:test";
import { strict as assert } from "node:assert";
import {
  actionForRow,
  buildRows,
  browseForPath,
  inputForKey,
  isFileBrowserOpen,
  moveRow,
  pageDelta,
  registerFileBrowser,
  setFileBrowserOpen,
  type BrowserRow,
  type Listing,
} from "../src/browserLogic.ts";

const listing: Listing = {
  path: "C:\\Games",
  parent: "C:\\",
  truncated: false,
  entries: [
    { name: "Dispatch", path: "C:\\Games\\Dispatch", isDir: true },
    { name: "run.exe", path: "C:\\Games\\run.exe", isDir: false },
  ],
};

test("a folder view starts with an up row, then the entries in order", () => {
  const rows = buildRows({ kind: "folder", listing }, "Up one level");
  assert.deepEqual(
    rows.map((row) => [row.kind, row.label]),
    [
      ["up", "Up one level"],
      ["dir", "Dispatch"],
      ["file", "run.exe"],
    ],
  );
  assert.equal(rows[0].path, "C:\\");
});

test("the places view lists each place and has no up row", () => {
  const rows = buildRows(
    { kind: "places", places: [{ name: "C:", path: "C:\\", kind: "drive" }] },
    "Up one level",
  );
  assert.deepEqual(rows.map((row) => row.kind), ["place"]);
});

test("the highlight stops at both ends and pages by eight", () => {
  assert.equal(moveRow(0, -1, 5), 0);
  assert.equal(moveRow(4, 1, 5), 4);
  assert.equal(moveRow(2, 1, 5), 3);
  assert.equal(moveRow(0, 0, 0), 0);
  assert.equal(moveRow(2, pageDelta(1), 20), 10);
  assert.equal(moveRow(2, pageDelta(-1), 20), 0);
});

test("opening a row loads folders, goes up, or picks files only in file mode", () => {
  const row = (kind: BrowserRow["kind"], path: string | null): BrowserRow => ({ key: "k", label: "l", kind, path });
  assert.deepEqual(actionForRow(row("dir", "C:\\a"), "folder"), { type: "load", path: "C:\\a" });
  assert.deepEqual(actionForRow(row("place", "C:\\"), "file"), { type: "load", path: "C:\\" });
  assert.deepEqual(actionForRow(row("up", "C:\\"), "folder"), { type: "load", path: "C:\\" });
  assert.deepEqual(actionForRow(row("up", null), "folder"), { type: "places" });
  assert.deepEqual(actionForRow(row("file", "C:\\a.exe"), "file"), { type: "pick", path: "C:\\a.exe" });
  assert.equal(actionForRow(row("file", "C:\\a.exe"), "folder"), null);
  assert.equal(actionForRow(undefined, "file"), null);
});

test("keys map to the same inputs the gamepad sends", () => {
  assert.equal(inputForKey("ArrowDown"), "down");
  assert.equal(inputForKey("Enter"), "open");
  assert.equal(inputForKey("ArrowRight"), "open");
  assert.equal(inputForKey("ArrowLeft"), "parent");
  assert.equal(inputForKey("Backspace"), "parent");
  assert.equal(inputForKey(" "), "choose");
  assert.equal(inputForKey("p"), "places");
  assert.equal(inputForKey("Escape"), "cancel");
  assert.equal(inputForKey("x"), null);
});

test("the registry opens the browser when registered and falls back to the system dialog", async () => {
  registerFileBrowser(null);
  assert.equal(await browseForPath({ mode: "folder", title: "t" }), null);
  assert.equal(
    await browseForPath({ mode: "folder", title: "t", native: async () => "C:\\native" }),
    "C:\\native",
  );
  registerFileBrowser(async () => "C:\\in-app");
  assert.equal(
    await browseForPath({ mode: "folder", title: "t", native: async () => "C:\\native" }),
    "C:\\in-app",
  );
  registerFileBrowser(null);
});

test("the open flag counts mounts so other dialogs can stay quiet", () => {
  assert.equal(isFileBrowserOpen(), false);
  setFileBrowserOpen(true);
  assert.equal(isFileBrowserOpen(), true);
  setFileBrowserOpen(false);
  assert.equal(isFileBrowserOpen(), false);
  setFileBrowserOpen(false);
  assert.equal(isFileBrowserOpen(), false);
});
