import { readdir, readFile, writeFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import path from "node:path";

// Tauri updater platform keys. Every release must provide exactly one updater
// artifact per key. Windows uses the NSIS installer; MSI installs are notify-only.
const PLATFORMS = [
  { key: "windows-x86_64", pattern: /-windows-x86_64-.+-setup\.exe$/ },
  { key: "linux-x86_64", pattern: /-linux-x86_64-.+\.AppImage\.tar\.gz$/ },
  { key: "darwin-x86_64", pattern: /-macos-x86_64-.+\.app\.tar\.gz$/ },
  { key: "darwin-aarch64", pattern: /-macos-aarch64-.+\.app\.tar\.gz$/ },
];

const UPDATER_ARTIFACT = /(-setup\.exe|\.AppImage\.tar\.gz|\.app\.tar\.gz)$/;

export function platformKeyFor(fileName) {
  const matches = PLATFORMS.filter(({ pattern }) => pattern.test(fileName));
  if (matches.length > 1) {
    throw new Error(`${fileName} matches more than one updater platform.`);
  }
  return matches[0]?.key ?? null;
}

export function releaseAssetUrl(repo, tag, fileName) {
  return `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(fileName)}`;
}

// Reads each updater artifact in a staged release directory with its .sig contents.
export async function readUpdaterEntries(dir) {
  const names = (await readdir(dir)).sort();
  const entries = [];
  for (const name of names) {
    if (!UPDATER_ARTIFACT.test(name)) continue;
    let signature;
    try {
      signature = (await readFile(path.join(dir, `${name}.sig`), "utf8")).trim();
    } catch {
      throw new Error(`Updater artifact ${name} has no ${name}.sig signature.`);
    }
    if (!signature) throw new Error(`${name}.sig is empty.`);
    entries.push({ name, signature });
  }
  return entries;
}

export function buildUpdateManifest({ tag, repo, notes, pubDate, entries }) {
  const tagMatch = /^v((0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*))$/.exec(tag);
  if (!tagMatch) throw new Error(`Invalid release tag "${tag}".`);
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) throw new Error(`Invalid repository "${repo}".`);

  const platforms = {};
  const sources = {};
  for (const { name, signature } of entries) {
    const key = platformKeyFor(name);
    if (!key) throw new Error(`Updater artifact ${name} does not match a supported platform.`);
    if (platforms[key]) {
      throw new Error(`Platform ${key} has more than one updater artifact (${sources[key]}, ${name}).`);
    }
    sources[key] = name;
    platforms[key] = { signature, url: releaseAssetUrl(repo, tag, name) };
  }
  for (const { key } of PLATFORMS) {
    if (!platforms[key]) throw new Error(`No updater artifact for ${key}.`);
  }

  return { version: tagMatch[1], notes, pub_date: pubDate, platforms };
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href
) {
  try {
    const [tag, dir, repo, notesFile, outFile] = process.argv.slice(2);
    if (!tag || !dir || !repo || !notesFile || !outFile) {
      throw new Error(
        "Usage: node scripts/make-update-manifest.mjs vMAJOR.MINOR.PATCH <release-dir> <owner/repo> <notes-file> <out-file>",
      );
    }
    const notes = (await readFile(notesFile, "utf8")).trim();
    const manifest = buildUpdateManifest({
      tag,
      repo,
      notes,
      pubDate: new Date().toISOString(),
      entries: await readUpdaterEntries(dir),
    });
    await writeFile(outFile, `${JSON.stringify(manifest, null, 2)}\n`);
    console.log(
      `Wrote ${outFile} for ${tag} with ${Object.keys(manifest.platforms).length} platforms.`,
    );
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
