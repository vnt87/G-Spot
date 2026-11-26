import assert from "node:assert/strict";
import test from "node:test";
import {
  associateNativeController,
  batteryStatusForLevel,
  nativeTelemetryIsTrustworthyFor,
  loadControllerSystemDetails,
  type BrowserControllerIdentity,
  type NativeControllerDetails,
} from "../src/controllerDetails.ts";

function browser(index: number, id: string): BrowserControllerIdentity {
  return { index, id };
}

function native(
  vendorId: number,
  productId: number,
  displayName = "Example controller",
): NativeControllerDetails {
  return {
    displayName,
    vendorId,
    productId,
    isWireless: null,
    batteryPercent: null,
    charging: null,
  };
}

test("native controller details match exact browser vendor and product IDs", () => {
  const controller = browser(2, "Controller (Vendor: 2dc8 Product: 3106)");
  const match = native(0x2dc8, 0x3106, "8BitDo Ultimate C");

  assert.equal(associateNativeController(controller, [controller], [match]), match);
});

test("native details associate by one-to-one fallback when IDs are absent", () => {
  const controller = browser(0, "Xbox 360 Controller (XInput STANDARD GAMEPAD)");
  const match = native(0x2dc8, 0x3106, "8BitDo Ultimate C");

  assert.equal(associateNativeController(controller, [controller], [match]), match);
});

test("native details are not attached when multiple devices cannot be matched", () => {
  const first = browser(0, "Xbox 360 Controller (XInput STANDARD GAMEPAD)");
  const second = browser(1, "Xbox 360 Controller (XInput STANDARD GAMEPAD)");

  assert.equal(
    associateNativeController(first, [first, second], [native(0x2dc8, 0x3106)]),
    null,
  );
});

test("duplicate native vendor and product IDs are treated as ambiguous", () => {
  const controller = browser(0, "Controller (Vendor: 2dc8 Product: 3106)");

  assert.equal(
    associateNativeController(controller, [controller], [
      native(0x2dc8, 0x3106, "First"),
      native(0x2dc8, 0x3106, "Second"),
    ]),
    null,
  );
});

test("missing native details do not fabricate an association", () => {
  const controller = browser(0, "Xbox 360 Controller (XInput STANDARD GAMEPAD)");

  assert.equal(associateNativeController(controller, [controller], []), null);
});

test("8BitDo XInput battery and transport telemetry are not treated as trustworthy", () => {
  const controller = browser(0, "Xbox 360 Controller (XInput STANDARD GAMEPAD)");
  const adapterDetails = native(0x2dc8, 0x3106);

  assert.equal(nativeTelemetryIsTrustworthyFor(controller, adapterDetails), false);
});

test("native telemetry remains available for a directly identified controller", () => {
  const controller = browser(0, "Controller (Vendor: 2dc8 Product: 3106)");
  const details = native(0x2dc8, 0x3106);

  assert.equal(nativeTelemetryIsTrustworthyFor(controller, details), true);
});

test("battery status uses red, yellow, and green thresholds", () => {
  assert.equal(batteryStatusForLevel(0), "low");
  assert.equal(batteryStatusForLevel(20), "low");
  assert.equal(batteryStatusForLevel(21), "medium");
  assert.equal(batteryStatusForLevel(49), "medium");
  assert.equal(batteryStatusForLevel(50), "good");
  assert.equal(batteryStatusForLevel(100), "good");
});

test("battery status is unavailable for missing or invalid levels", () => {
  assert.equal(batteryStatusForLevel(null), null);
  assert.equal(batteryStatusForLevel(-1), null);
  assert.equal(batteryStatusForLevel(101), null);
  assert.equal(batteryStatusForLevel(Number.NaN), null);
});

test("browser preview returns no native details without invoking Tauri", async () => {
  let invoked = false;
  const details = await loadControllerSystemDetails(false, async () => {
    invoked = true;
    return [];
  });

  assert.deepEqual(details, []);
  assert.equal(invoked, false);
});
