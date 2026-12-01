export function pointerSelection(currentIndex: number, clickedIndex: number): number | null {
  return clickedIndex === currentIndex ? null : clickedIndex;
}
