export const ROW_HEIGHT = 28;
/** Browsers limit how tall an element can be. Firefox allows about 17 million pixels. */
export const MAX_HEIGHT = 8_000_000;

export const trackHeight = (total: number) => Math.min(total * ROW_HEIGHT, MAX_HEIGHT);

export const isScaled = (total: number) => total * ROW_HEIGHT > MAX_HEIGHT;

/** The furthest the first visible row can go, in rows and in pixels. */
function limits(viewport: number, total: number) {
  return {
    row: Math.max(0, total - viewport / ROW_HEIGHT),
    top: Math.max(0, trackHeight(total) - viewport),
  };
}

/** The first visible row, with a fraction, for a scroll position. */
export function rowAt(scrollTop: number, viewport: number, total: number): number {
  const { row, top } = limits(viewport, total);
  return top ? (Math.min(Math.max(scrollTop, 0), top) / top) * row : 0;
}

/** The scroll position that puts `first` at the top. */
export function scrollFor(first: number, viewport: number, total: number): number {
  const { row, top } = limits(viewport, total);
  return row ? (Math.min(Math.max(first, 0), row) / row) * top : 0;
}
