/// Light or dark text for a card, chosen by the accent's luminance.
export function inkFor(hex: string): string {
  const value = Number.parseInt(hex.slice(1), 16);
  if (!Number.isFinite(value)) return "#fffaf3";
  const red = (value >> 16) & 255;
  const green = (value >> 8) & 255;
  const blue = value & 255;
  const luminance = (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
  return luminance > 0.62 ? "#1a140f" : "#fffaf3";
}

/// The monogram shown on a card that has no cover art.
export function markFor(title: string): string {
  return Array.from(title)[0] ?? "•";
}
