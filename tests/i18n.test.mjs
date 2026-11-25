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
