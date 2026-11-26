import assert from "node:assert/strict";
import test from "node:test";
import { translate } from "../src/i18n.ts";
import {
  resetGamepadHolds,
  shouldToggleBgm,
  updateGamepadHolds,
  updateLongPress,
} from "../src/audioShortcuts.ts";

test("the controller BGM shortcut hint is localized", () => {
  assert.equal(translate("en", "holdLbForMute"), "Hold LB · 1s");
  assert.equal(translate("vi", "holdLbForMute"), "Giữ LB · 1 giây");
});

test("M toggles BGM unless the event is repeated or targets an editor", () => {
  assert.equal(shouldToggleBgm({ key: "m", repeat: false, target: { tagName: "BODY" } }), true);
  assert.equal(shouldToggleBgm({ key: "M", repeat: false, target: { tagName: "BODY" } }), true);
  assert.equal(shouldToggleBgm({ key: "m", repeat: true, target: { tagName: "BODY" } }), false);
  assert.equal(shouldToggleBgm({ key: "m", repeat: false, target: { tagName: "INPUT" } }), false);
  assert.equal(shouldToggleBgm({ key: "m", repeat: false, target: { tagName: "TEXTAREA" } }), false);
  assert.equal(shouldToggleBgm({ key: "m", repeat: false, target: { tagName: "SELECT" } }), false);
  assert.equal(shouldToggleBgm({ key: "m", repeat: false, target: { isContentEditable: true } }), false);
});

test("LB must remain pressed for the full hold duration", () => {
  const started = updateLongPress(null, true, 100);
  const early = updateLongPress(started.state, false, 700);

  assert.equal(started.activate, false);
  assert.equal(early.activate, false);
  assert.equal(early.state, null);
});

test("LB activates once after one second and does not repeat while held", () => {
  const started = updateLongPress(null, true, 100);
  const activated = updateLongPress(started.state, true, 1100);
  const stillHeld = updateLongPress(activated.state, true, 2100);

  assert.equal(activated.activate, true);
  assert.equal(stillHeld.activate, false);
  assert.equal(stillHeld.state?.activated, true);
});

test("a fresh LB press can activate after release", () => {
  const started = updateLongPress(null, true, 0);
  const released = updateLongPress(started.state, false, 1100);
  const pressedAgain = updateLongPress(released.state, true, 1200);
  const activatedAgain = updateLongPress(pressedAgain.state, true, 2200);

  assert.equal(activatedAgain.activate, true);
});

test("a continuous controller hold cannot activate twice across polling restarts", () => {
  const holds = new Map();
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 0), false);
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 1000), true);
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 2000), false);
});

test("controllers must each hold LB for the full duration", () => {
  const holds = new Map();
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 0), false);
  assert.equal(
    updateGamepadHolds(
      holds,
      [
        { index: 0, leftBumper: true },
        { index: 1, leftBumper: true },
      ],
      700,
    ),
    false,
  );
  assert.equal(updateGamepadHolds(holds, [{ index: 1, leftBumper: true }], 1000), false);
  assert.equal(updateGamepadHolds(holds, [{ index: 1, leftBumper: true }], 1700), true);
});

test("resetting holds on visibility changes prevents hidden time from counting", () => {
  const holds = new Map();
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 100), false);
  resetGamepadHolds(holds);
  assert.equal(holds.size, 0);
  assert.equal(updateGamepadHolds(holds, [{ index: 0, leftBumper: true }], 5000), false);
});
