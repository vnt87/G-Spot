import type { ControllerScheme } from "./types";

const BUTTON_LABELS: Record<ControllerScheme, readonly string[]> = {
  playstation: ["×", "○", "□", "△", "L1", "R1", "L2", "R2", "Select", "Start"],
  xbox: ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu"],
  nintendo: ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "−", "+"],
};

const FACE_BUTTON_NAMES: readonly string[] = ["Cross", "Circle", "Square", "Triangle"];

const FACE_BUTTON_COLORS: Record<ControllerScheme, readonly string[]> = {
  playstation: ["#1687ff", "#f04455", "#ef4bb7", "#48bd68"],
  xbox: ["#31b96a", "#f04455", "#3983ef", "#f0c33a"],
  nintendo: ["#3983ef", "#f04455", "#f0c33a", "#48bd68"],
};

export function gamepadButtonLabel(index: number, scheme: ControllerScheme): string {
  return BUTTON_LABELS[scheme][index] ?? "?";
}

export function gamepadButtonName(index: number, scheme: ControllerScheme): string {
  if (scheme === "playstation" && index >= 0 && index < FACE_BUTTON_NAMES.length) {
    return FACE_BUTTON_NAMES[index];
  }
  return gamepadButtonLabel(index, scheme);
}

export function faceButtonColor(index: number, scheme: ControllerScheme): string | null {
  return FACE_BUTTON_COLORS[scheme][index] ?? null;
}

export function faceButtonPosition(index: number): "bottom" | "right" | "left" | "top" | null {
  return (["bottom", "right", "left", "top"] as const)[index] ?? null;
}
