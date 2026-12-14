/**
 * The island's window and where its top-left corner goes (#301), apart from
 * the island. No imports but types: `scripts/check-fit.mjs` runs it in Node.
 */

import type { IslandPosition } from "../../shared/ipc";

type Size = { width: number; height: number };

/**
 * Whether, in a bottom corner, the window's top-left corner moves when its
 * size changes: it grows up there, and left in the bottom-right corner. On
 * Windows the page is drawn at the new size frames late, from that corner,
 * so the island hanging from the bottom would show out of its place. The
 * top and the sides stay as they were: held by the grip there, the window
 * changes on every move.
 */
export function cornerMoves(position: IslandPosition, from: Size, to: Size): boolean {
  const tall = from.height !== to.height;
  if (position === "bottom-left") return tall;
  return position === "bottom-right" && (tall || from.width !== to.width);
}
