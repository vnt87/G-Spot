import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import path from "node:path";

export function extractReleaseNotes(changelog, tag) {
  const version = tag.startsWith("v") ? tag.slice(1) : tag;
  const lines = changelog.split(/\r?\n/);
  const heading = `## [${version}]`;
  const start = lines.findIndex((line) => line.startsWith(heading));
  if (start < 0) throw new Error(`CHANGELOG.md has no ${heading} entry.`);
  let end = lines.findIndex(
    (line, index) => index > start && /^## \[/.test(line),
  );
  if (end < 0) end = lines.length;
  const notes = lines
    .slice(start + 1, end)
    .join("\n")
    .trim();
  if (!notes) throw new Error(`CHANGELOG.md entry ${heading} is empty.`);
  return notes;
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href
) {
  try {
    const tag = process.argv[2];
    if (!tag)
      throw new Error(
        "Usage: node scripts/release-notes.mjs vMAJOR.MINOR.PATCH",
      );
    const changelog = await readFile(path.resolve("CHANGELOG.md"), "utf8");
    console.log(extractReleaseNotes(changelog, tag));
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
