import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import {
  buildUpdateManifest,
  platformKeyFor,
  readUpdaterEntries,
} from "./make-update-manifest.mjs";

const TAG = "v0.1.1";
const REPO = "vnt87/G-Spot";
const PUB_DATE = "2026-12-01T00:00:00.000Z";

const ARTIFACTS = [
  ["v0.1.1-windows-x86_64-G-Spot_0.1.1_x64-setup.exe", "sig-windows"],
  ["v0.1.1-linux-x86_64-G-Spot_0.1.1_amd64.AppImage.tar.gz", "sig-linux"],
  ["v0.1.1-macos-x86_64-G-Spot.app.tar.gz", "sig-mac-intel"],
  ["v0.1.1-macos-aarch64-G-Spot.app.tar.gz", "sig-mac-arm"],
];

function fullEntries() {
  return ARTIFACTS.map(([name, signature]) => ({ name, signature }));
}

async function stagedDir(files) {
  const dir = await mkdtemp(path.join(os.tmpdir(), "g-spot-manifest-"));
  for (const [name, content] of files) {
    await writeFile(path.join(dir, name), content);
  }
  return dir;
}

test("maps each staged updater artifact to a Tauri platform key", () => {
  assert.equal(platformKeyFor(ARTIFACTS[0][0]), "windows-x86_64");
  assert.equal(platformKeyFor(ARTIFACTS[1][0]), "linux-x86_64");
  assert.equal(platformKeyFor(ARTIFACTS[2][0]), "darwin-x86_64");
  assert.equal(platformKeyFor(ARTIFACTS[3][0]), "darwin-aarch64");
  assert.equal(platformKeyFor("v0.1.1-windows-x86_64-G-Spot_0.1.1_x64.msi"), null);
});

test("builds a manifest with every platform, notes, and the publish date", () => {
  const manifest = buildUpdateManifest({
    tag: TAG,
    repo: REPO,
    notes: "- Auto-update.",
    pubDate: PUB_DATE,
    entries: fullEntries(),
  });

  assert.deepEqual(Object.keys(manifest), ["version", "notes", "pub_date", "platforms"]);
  assert.equal(manifest.version, "0.1.1");
  assert.equal(manifest.notes, "- Auto-update.");
  assert.equal(manifest.pub_date, PUB_DATE);
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [
    "darwin-aarch64",
    "darwin-x86_64",
    "linux-x86_64",
    "windows-x86_64",
  ]);
  assert.deepEqual(manifest.platforms["windows-x86_64"], {
    signature: "sig-windows",
    url: `https://github.com/${REPO}/releases/download/${TAG}/v0.1.1-windows-x86_64-G-Spot_0.1.1_x64-setup.exe`,
  });
});

test("reads updater artifacts and their signatures, ignoring other release files", async () => {
  const dir = await stagedDir([
    ...ARTIFACTS.flatMap(([name, signature]) => [
      [name, "binary"],
      [`${name}.sig`, `${signature}\n`],
    ]),
    ["v0.1.1-windows-x86_64-G-Spot_0.1.1_x64_en-US.msi.zip", "zip"],
    ["v0.1.1-macos-aarch64-G-Spot.dmg", "dmg"],
    ["v0.1.1-linux-x86_64-G-Spot_0.1.1_amd64.AppImage", "plain AppImage"],
    ["latest.json", "{}"],
    ["SHA256SUMS", "sums"],
  ]);
  try {
    const entries = await readUpdaterEntries(dir);
    assert.deepEqual(
      entries.map(({ name, signature }) => [name, signature]),
      [...ARTIFACTS].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
    );
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test("rejects an updater artifact without a signature", async () => {
  const dir = await stagedDir([
    [ARTIFACTS[0][0], "binary"],
    [`${ARTIFACTS[0][0]}.sig`, "sig"],
    [ARTIFACTS[1][0], "binary"],
  ]);
  try {
    await assert.rejects(
      readUpdaterEntries(dir),
      new RegExp(`${ARTIFACTS[1][0].replace(/\./g, "\\.")} has no`),
    );
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test("rejects an empty signature file", async () => {
  const dir = await stagedDir([
    [ARTIFACTS[0][0], "binary"],
    [`${ARTIFACTS[0][0]}.sig`, "  \n"],
  ]);
  try {
    await assert.rejects(readUpdaterEntries(dir), /is empty/);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test("rejects an updater artifact for an unknown platform", () => {
  const entries = fullEntries();
  entries[3] = { name: "v0.1.1-macos-arm64-G-Spot.app.tar.gz", signature: "sig" };
  assert.throws(
    () => buildUpdateManifest({ tag: TAG, repo: REPO, notes: "n", pubDate: PUB_DATE, entries }),
    /does not match a supported platform/,
  );
});

test("rejects two updater artifacts for the same platform", () => {
  const entries = [
    ...fullEntries(),
    { name: "v0.1.1-windows-x86_64-Other_0.1.1_x64-setup.exe", signature: "sig" },
  ];
  assert.throws(
    () => buildUpdateManifest({ tag: TAG, repo: REPO, notes: "n", pubDate: PUB_DATE, entries }),
    /Platform windows-x86_64 has more than one/,
  );
});

test("rejects a release missing a platform", () => {
  const entries = fullEntries().filter(({ name }) => !name.includes("linux-x86_64"));
  assert.throws(
    () => buildUpdateManifest({ tag: TAG, repo: REPO, notes: "n", pubDate: PUB_DATE, entries }),
    /No updater artifact for linux-x86_64/,
  );
});

test("rejects an invalid tag or repository", () => {
  const base = { notes: "n", pubDate: PUB_DATE, entries: fullEntries() };
  assert.throws(() => buildUpdateManifest({ ...base, tag: "0.1.1", repo: REPO }), /Invalid release tag/);
  assert.throws(() => buildUpdateManifest({ ...base, tag: TAG, repo: "not a repo" }), /Invalid repository/);
});
