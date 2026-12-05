/**
 * When a click answers an approval card (#242). The next card takes the
 * place of the one just answered within milliseconds: the second half of a
 * double click would answer a card nobody read, or make an Always rule
 * from it. No imports: `scripts/check-cards.mjs` runs it in Node.
 */

export const SETTLE_MS = 400;

/** The mousedown a click came from: when, and its click count. */
export interface Press {
  at: number;
  count: number;
}

/**
 * A click answers only when it was pressed once the card had been in sight
 * a moment, and not as the second half of a double click. A key (no press)
 * is timed from the click itself.
 */
export function answers(shownAt: number, press: Press | null, now: number): boolean {
  const at = press?.at ?? now;
  return at - shownAt >= SETTLE_MS && (press?.count ?? 1) <= 1;
}
