import assert from "node:assert/strict";
import test from "node:test";
import { extractReleaseNotes } from "./release-notes.mjs";

test("extracts only the matching version's notes", () => {
  const changelog = [
    "# Changelog",
    "## [Unreleased]",
    "- Work in progress.",
    "## [1.2.3] - 2026-11-25",
    "- First release.",
    "## [1.2.2]",
    "- Previous release.",
  ].join("\n");
  assert.equal(extractReleaseNotes(changelog, "v1.2.3"), "- First release.");
});

test("rejects a missing or empty version entry", () => {
  assert.throws(
    () => extractReleaseNotes("# Changelog\n## [1.2.2]\n- old", "v1.2.3"),
    /no ## \[1\.2\.3\]/,
  );
  assert.throws(
    () => extractReleaseNotes("## [1.2.3]\n\n## [1.2.2]", "v1.2.3"),
    /is empty/,
  );
});
