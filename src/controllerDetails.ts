export type BrowserControllerIdentity = {
  index: number;
  id: string;
};

export type NativeControllerDetails = {
  displayName: string;
  vendorId: number;
  productId: number;
  isWireless: boolean | null;
  batteryPercent: number | null;
  charging: boolean | null;
};

export type BatteryStatus = "low" | "medium" | "good";

export async function loadControllerSystemDetails(
  desktop: boolean,
  invoke: () => Promise<NativeControllerDetails[]>,
): Promise<NativeControllerDetails[]> {
  if (!desktop) return [];
  return invoke();
}

export function nativeTelemetryIsTrustworthyFor(
  controller: BrowserControllerIdentity,
  native: NativeControllerDetails,
): boolean {
  const isXInputAlias = /xinput|xbox 360 controller/i.test(controller.id);
  const isEightBitDoUltimateC = native.vendorId === 0x2dc8 && native.productId === 0x3106;

  return !(isXInputAlias && isEightBitDoUltimateC);
}

type HardwareIds = {
  vendorId: number;
  productId: number;
};

function hardwareIdsFromBrowserId(id: string): HardwareIds | null {
  const vendor = id.match(/(?:vendor\s*:\s*|vid[_\s:]?)(?:0x)?([0-9a-f]{4})/i);
  const product = id.match(/(?:product\s*:\s*|pid[_\s:]?)(?:0x)?([0-9a-f]{4})/i);
  if (!vendor || !product) return null;

  return {
    vendorId: Number.parseInt(vendor[1], 16),
    productId: Number.parseInt(product[1], 16),
  };
}

export function associateNativeController(
  controller: BrowserControllerIdentity,
  browserControllers: readonly BrowserControllerIdentity[],
  nativeControllers: readonly NativeControllerDetails[],
): NativeControllerDetails | null {
  if (!browserControllers.some((candidate) => candidate.index === controller.index)) return null;
  if (nativeControllers.length === 0) return null;

  const hardwareIds = hardwareIdsFromBrowserId(controller.id);
  if (hardwareIds) {
    const matches = nativeControllers.filter(
      (candidate) =>
        candidate.vendorId === hardwareIds.vendorId &&
        candidate.productId === hardwareIds.productId,
    );
    return matches.length === 1 ? matches[0] : null;
  }

  return browserControllers.length === 1 && nativeControllers.length === 1
    ? nativeControllers[0]
    : null;
}

export function batteryStatusForLevel(level: number | null): BatteryStatus | null {
  if (level === null || !Number.isFinite(level) || level < 0 || level > 100) return null;
  if (level <= 20) return "low";
  if (level < 50) return "medium";
  return "good";
}
