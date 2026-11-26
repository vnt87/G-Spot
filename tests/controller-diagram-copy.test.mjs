import assert from "node:assert/strict";
import test from "node:test";
import { translate } from "../src/i18n.ts";

test("the manual describes stick placement and speaks PlayStation symbols in Vietnamese", () => {
  assert.match(translate("en", "sticksPaired"), /both sticks/i);
  assert.match(translate("vi", "sticksOffset"), /cần trái/i);
  assert.match(translate("vi", "psDiagramFaces"), /tam giác/i);
});

test("controller diagram has accessible English and Vietnamese descriptions", () => {
  assert.match(translate("en", "controllerDiagram", { buttons: "Cross, Circle" }), /Controller layout: Cross, Circle/);
  assert.match(translate("vi", "controllerDiagram", { buttons: "Cross, Circle" }), /Sơ đồ tay cầm: Cross, Circle/);
});

test("controller scheme settings and gamepad prompts are localized and use chosen labels", () => {
  assert.equal(translate("en", "settingCount"), "Eleven settings");
  assert.equal(translate("vi", "settingCount"), "Mười một cài đặt");
  assert.match(translate("en", "controllerLabelScheme"), /Controller labels/);
  assert.match(translate("vi", "controllerLabelScheme"), /Nhãn nút tay cầm/);
  assert.match(
    translate("en", "chooseConfirmCancelGamepad", { confirm: "×", cancel: "○" }),
    /×: confirm · ○: cancel/,
  );
  assert.match(
    translate("vi", "chooseConfirmCancelGamepad", { confirm: "×", cancel: "○" }),
    /×: xác nhận · ○: hủy/,
  );
});
