export const GAME_MANAGEMENT_CHOICES = ["cancel", "remove", "uninstall"] as const;

export type GameManagementChoice = (typeof GAME_MANAGEMENT_CHOICES)[number];

export function stepGameManagementChoice(
  choice: GameManagementChoice,
  delta: number,
  uninstallAvailable: boolean,
): GameManagementChoice {
  const choices = uninstallAvailable ? GAME_MANAGEMENT_CHOICES : GAME_MANAGEMENT_CHOICES.slice(0, 2);
  const current = choices.indexOf(choice);
  const index = current < 0 ? 0 : current;
  const next = (index + delta + choices.length) % choices.length;
  return choices[next];
}
