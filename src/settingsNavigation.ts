const KEEP_DISPLAY_AWAKE_ROW = 10;
const HOME_BUTTON_ROW = 20;

export const SETTINGS_TABS = [
  { id: "general", rows: [0, 1, 4, 9, 10, 20] },
  { id: "audio", rows: [5, 6, 7] },
  { id: "controls", rows: [2] },
  { id: "library", rows: [3, 8, 12] },
  { id: "savesync", rows: [13, 14, 15, 16, 17, 18, 19] },
] as const;

export type SettingsTab = (typeof SETTINGS_TABS)[number]["id"];

export function moveSettingsTab(tab: SettingsTab, delta: number): SettingsTab {
  const index = SETTINGS_TABS.findIndex((item) => item.id === tab);
  return SETTINGS_TABS[(index + delta + SETTINGS_TABS.length) % SETTINGS_TABS.length].id;
}

export function moveSettingsRow(
  tab: SettingsTab,
  row: number,
  delta: number,
  keepDisplayAwakeSupported = true,
  homeButtonAvailable = true,
): number {
  const rows: readonly number[] = SETTINGS_TABS.find((item) => item.id === tab)!
    .rows.filter(
      (item) =>
        (item !== KEEP_DISPLAY_AWAKE_ROW || keepDisplayAwakeSupported) &&
        (item !== HOME_BUTTON_ROW || homeButtonAvailable),
    );
  const index = Math.max(0, rows.indexOf(row));
  return rows[Math.max(0, Math.min(rows.length - 1, index + delta))];
}
