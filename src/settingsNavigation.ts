const KEEP_DISPLAY_AWAKE_ROW = 10;
const HOME_BUTTON_ROW = 20;
const UPDATE_ROW = 21;
const PAD_MOUSE_ROW = 22;
const DOWNLOADS_ROW = 23;

export const SETTINGS_TABS = [
  { id: "general", rows: [0, 1, 4, 9, 10, 20, 22, 21, 23] },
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

/** Save sync rows that only do something while Save sync is on. */
export const DEPENDENT_SAVE_SYNC_ROWS: readonly number[] = [16, 17, 18, 19];

/**
 * Moves to the neighbouring row. Rows in `skipRows` (dimmed ones) are stepped
 * over, so a gamepad never stops on a control that does nothing.
 */
export function moveSettingsRow(
  tab: SettingsTab,
  row: number,
  delta: number,
  keepDisplayAwakeSupported = true,
  homeButtonAvailable = true,
  skipRows: readonly number[] = [],
  updateAvailable = true,
  padMouseSupported = true,
  downloadsSupported = true,
): number {
  const rows: readonly number[] = SETTINGS_TABS.find((item) => item.id === tab)!
    .rows.filter(
      (item) =>
        (item !== KEEP_DISPLAY_AWAKE_ROW || keepDisplayAwakeSupported) &&
        (item !== HOME_BUTTON_ROW || homeButtonAvailable) &&
        (item !== UPDATE_ROW || updateAvailable) &&
        (item !== PAD_MOUSE_ROW || padMouseSupported) &&
        (item !== DOWNLOADS_ROW || downloadsSupported),
    );
  let index = Math.max(0, rows.indexOf(row));
  const direction = Math.sign(delta);
  for (let remaining = Math.abs(delta); remaining > 0; remaining -= 1) {
    let next = index + direction;
    while (next >= 0 && next < rows.length && skipRows.includes(rows[next])) next += direction;
    if (next < 0 || next >= rows.length) break;
    index = next;
  }
  return rows[index];
}
