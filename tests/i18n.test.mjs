import assert from "node:assert/strict";
import test from "node:test";
import { translate } from "../src/i18n.ts";

test("English GOG uninstall copy warns that game prompts may remain and choices are unchanged", () => {
  const copy = translate("en", "gogUninstallDetail");

  assert.match(copy, /prompts may still appear/i);
  assert.match(copy, /saved-games choice unchanged/i);
});

test("Vietnamese GOG uninstall copy warns that game prompts may remain and choices are unchanged", () => {
  const copy = translate("vi", "gogUninstallDetail");

  assert.match(copy, /hộp thoại.*vẫn có thể xuất hiện/i);
  assert.match(copy, /không thay đổi.*lựa chọn.*dữ liệu lưu/i);
});

test("git sync copy exists in English and Vietnamese and fills its placeholders", () => {
  for (const language of ["en", "vi"]) {
    for (const key of ["gitSyncTitle", "gitSyncDescription", "gitPull", "gitPush", "gitAbort", "gitRunning", "gitStatusNoFolder", "gitStatusChecking", "gitOutputLabel"]) {
      assert.ok(translate(language, key).length > 0, `${language} ${key}`);
    }
    assert.match(translate(language, "gitStatusReady", { branch: "main" }), /main/);
    assert.match(translate(language, "gitStatusUnavailable", { reason: "no git" }), /no git/);
    const counts = translate(language, "gitStatusCounts", { branch: "main", ahead: 2, behind: 3 });
    assert.match(counts, /main/);
    assert.match(counts, /2/);
    assert.match(counts, /3/);
  }
});
