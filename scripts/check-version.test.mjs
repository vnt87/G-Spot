import assert from "node:assert/strict";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { checkProjectVersions } from "./check-version.mjs";

async function fixture() {
  const root = await mkdtemp(path.join(os.tmpdir(), "g-spot-version-"));
  await mkdir(path.join(root, "src-tauri"), { recursive: true });
  await writeFile(
    path.join(root, "package.json"),
    JSON.stringify({ version: "1.2.3" }),
  );
  await writeFile(
    path.join(root, "src-tauri", "Cargo.toml"),
    '[package]\nname = "g-spot"\nversion = "1.2.3"\n\n[dependencies]\n',
  );
  await writeFile(
    path.join(root, "src-tauri", "tauri.conf.json"),
    JSON.stringify({ version: "1.2.3" }),
  );
  return root;
}

test("accepts a matching strict version tag", async () => {
  const root = await fixture();
  try {
    assert.equal(await checkProjectVersions(root, "v1.2.3"), "1.2.3");
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

for (const tag of ["1.2.3", "v1.2", "v01.2.3", "v1.2.3-rc.1"]) {
  test(`rejects invalid tag ${tag}`, async () => {
    const root = await fixture();
    try {
      await assert.rejects(
        checkProjectVersions(root, tag),
        /Invalid release tag/,
      );
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  });
}

for (const [file, update, expected] of [
  [
    "package.json",
    async (root) =>
      writeFile(path.join(root, "package.json"), '{"version":"1.2.4"}'),
    /package\.json/,
  ],
  [
    "src-tauri/Cargo.toml",
    async (root) =>
      writeFile(
        path.join(root, "src-tauri", "Cargo.toml"),
        '[package]\nname = "g-spot"\nversion = "1.2.4"\n\n[dependencies]\n',
      ),
    /src-tauri\/Cargo\.toml/,
  ],
  [
    "src-tauri/tauri.conf.json",
    async (root) =>
      writeFile(
        path.join(root, "src-tauri", "tauri.conf.json"),
        '{"version":"1.2.4"}',
      ),
    /src-tauri\/tauri\.conf\.json/,
  ],
]) {
  test(`reports a version mismatch in ${file}`, async () => {
    const root = await fixture();
    try {
      await update(root);
      await assert.rejects(checkProjectVersions(root, "v1.2.3"), expected);
    } finally {
      await rm(root, { recursive: true, force: true });
    }
  });
}
