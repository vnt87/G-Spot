import assert from "node:assert/strict";
import test from "node:test";
import { padInputActive } from "../src/pointerMode.ts";

const pad = (overrides: { buttons?: boolean[]; axes?: number[]; connected?: boolean } = {}) =>
  ({
    connected: overrides.connected ?? true,
    buttons: (overrides.buttons ?? []).map((pressed) => ({ pressed })),
    axes: overrides.axes ?? [0, 0, 0, 0],
  }) as unknown as Gamepad;

test("a pressed button counts as pad input", () => {
  assert.equal(padInputActive([pad({ buttons: [false, true] })]), true);
});

test("a stick past the threshold counts as pad input", () => {
  assert.equal(padInputActive([pad({ axes: [0, 0, 0.5, 0] })]), true);
  assert.equal(padInputActive([pad({ axes: [0, 0, 0.49, 0] })]), false);
});

test("a disconnected or missing pad is not input", () => {
  assert.equal(padInputActive([pad({ connected: false, buttons: [true] }), null]), false);
  assert.equal(padInputActive([]), false);
});
