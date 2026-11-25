import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import path from "node:path";

const VERSION_PATTERN = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

export async function checkProjectVersions(root, tag) {
  const match = VERSION_PATTERN.exec(tag);
  if (!match) {
    throw new Error(
      `Invalid release tag "${tag}". Expected vMAJOR.MINOR.PATCH.`,
    );
  }
  const tagVersion = `${match[1]}.${match[2]}.${match[3]}`;
  const packageJson = JSON.parse(
    await readFile(path.join(root, "package.json"), "utf8"),
  );
  const cargo = await readFile(
    path.join(root, "src-tauri", "Cargo.toml"),
    "utf8",
  );
  const tauri = JSON.parse(
    await readFile(path.join(root, "src-tauri", "tauri.conf.json"), "utf8"),
  );
  const cargoLines = cargo.split(/\r?\n/);
  const packageStart = cargoLines.findIndex(
    (line) => line.trim() === "[package]",
  );
  const packageEnd = cargoLines.findIndex(
    (line, index) => index > packageStart && /^\s*\[/.test(line),
  );
  const cargoPackage = cargoLines
    .slice(packageStart + 1, packageEnd < 0 ? cargoLines.length : packageEnd)
    .join("\n");
  const cargoVersion = /^\s*version\s*=\s*"([^"]+)"/m.exec(
    cargoPackage ?? "",
  )?.[1];
  const versions = [
    ["package.json", packageJson.version],
    ["src-tauri/Cargo.toml", cargoVersion],
    ["src-tauri/tauri.conf.json", tauri.version],
  ];

  for (const [file, version] of versions) {
    if (version !== tagVersion) {
      throw new Error(
        `${file} declares version "${version ?? "missing"}", but tag ${tag} requires ${tagVersion}.`,
      );
    }
  }
  return tagVersion;
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href
) {
  try {
    const tag = process.argv[2];
    if (!tag)
      throw new Error(
        "Usage: node scripts/check-version.mjs vMAJOR.MINOR.PATCH",
      );
    console.log(
      `Release tag ${tag} matches all project versions (${await checkProjectVersions(process.cwd(), tag)}).`,
    );
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
