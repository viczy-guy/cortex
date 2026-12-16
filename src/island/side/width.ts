/**
 * How wide the open island's sidebar is (`SIDE_WIDTH`, `SIDE_BOUNDS` in
 * cortex-core's placement). Plain logic, checked by `scripts/check-side.mjs`.
 */

export const SIDE_MIN = 46;
export const SIDE_NORMAL = 178;
export const SIDE_MAX = 280;
/** Narrower than this its names no longer fit: it goes to its icons alone, and comes back only past `OPEN`, so it never flickers between the two. */
const SNAP = 110;
const OPEN = 118;
/** How far an arrow key moves the line. */
const STEP = 12;

/** The width for where the line is dragged, coming from `from`. */
export function sideWidth(wanted: number, from: number): number {
  const width = Math.round(Math.max(SIDE_MIN, Math.min(SIDE_MAX, wanted)));
  return width < (from === SIDE_MIN ? OPEN : SNAP) ? SIDE_MIN : width;
}

/** The width a key on the focused line gives; `null` for any other key. */
export function sideKey(key: string, width: number): number | null {
  switch (key) {
    case "ArrowRight":
      return width === SIDE_MIN ? OPEN : sideWidth(width + STEP, width);
    case "ArrowLeft":
      return sideWidth(width - STEP, width);
    case "Home":
      return SIDE_MIN;
    case "End":
      return SIDE_MAX;
    default:
      return null;
  }
}
