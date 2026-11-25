import assert from "node:assert/strict";
import test from "node:test";
import {
  faceButtonColor,
  faceButtonPosition,
  gamepadButtonLabel,
  gamepadButtonName,
} from "../src/controllerLabels.ts";

test("PlayStation standard face indices use classic colored-era symbols and names", () => {
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => gamepadButtonLabel(index, "playstation")),
    ["×", "○", "□", "△"],
  );
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => gamepadButtonName(index, "playstation")),
    ["Cross", "Circle", "Square", "Triangle"],
  );
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => faceButtonColor(index, "playstation")),
    ["#1687ff", "#f04455", "#ef4bb7", "#48bd68"],
  );
});

test("Xbox and Nintendo schemes map standard face positions without remapping input", () => {
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => gamepadButtonLabel(index, "xbox")),
    ["A", "B", "X", "Y"],
  );
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => gamepadButtonLabel(index, "nintendo")),
    ["B", "A", "Y", "X"],
  );
});

test("shoulder and trigger labels follow each controller scheme", () => {
  assert.deepEqual(
    [4, 5, 6, 7].map((index) => gamepadButtonLabel(index, "playstation")),
    ["L1", "R1", "L2", "R2"],
  );
  assert.deepEqual(
    [4, 5, 6, 7].map((index) => gamepadButtonLabel(index, "xbox")),
    ["LB", "RB", "LT", "RT"],
  );
  assert.deepEqual(
    [4, 5, 6, 7].map((index) => gamepadButtonLabel(index, "nintendo")),
    ["L", "R", "ZL", "ZR"],
  );
});

test("system buttons use familiar scheme-specific labels", () => {
  assert.deepEqual(
    [8, 9].map((index) => gamepadButtonLabel(index, "playstation")),
    ["Select", "Start"],
  );
  assert.deepEqual(
    [8, 9].map((index) => gamepadButtonLabel(index, "xbox")),
    ["View", "Menu"],
  );
  assert.deepEqual(
    [8, 9].map((index) => gamepadButtonLabel(index, "nintendo")),
    ["−", "+"],
  );
});

test("face-button art follows physical standard positions", () => {
  assert.deepEqual(
    [0, 1, 2, 3].map((index) => faceButtonPosition(index)),
    ["bottom", "right", "left", "top"],
  );
});
