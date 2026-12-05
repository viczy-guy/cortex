/**
 * When a click, or a key (#256), answers an approval card (#242). The next card takes the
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

/**
 * What a key answers (#256): ↵ allows and esc denies the card in view, only
 * when a click that counted went to that very card (`armed`), and only for
 * a plain press: not held down, composing, with a modifier, or on a control,
 * whose key it is.
 */
export function keyAnswer(armed: string | null, inView: string | null, key: string, plain: boolean): "allow" | "deny" | null {
  if (!plain || armed === null || armed !== inView) return null;
  return key === "Enter" ? "allow" : key === "Escape" ? "deny" : null;
}
