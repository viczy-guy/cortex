/**
 * What a click on the mascot does (#254), from the clicks before it: one or
 * two make it happy, three quick ones dizzy, and going on (six in four
 * seconds) angry; asleep, it is startled. Pure, so `scripts/check-mascots.mjs`
 * plays it.
 */

export type Reaction = "happy" | "dizzy" | "angry" | "startle";

export const DIZZY_CLICKS = 3;
export const DIZZY_WINDOW_MS = 1500;
export const ANGRY_CLICKS = 6;
export const ANGRY_WINDOW_MS = 4000;

export interface ClickState {
  asleep: boolean;
  /** Dizzy now: a click does nothing more until it passes. */
  dizzy: boolean;
  /** Sulking after angry: clicks are ignored. */
  sulking: boolean;
}

/** The reaction to a click at `now`, or `null` when it is ignored, and the clicks to keep. */
export function onClick(clicks: readonly number[], now: number, state: ClickState): { reaction: Reaction | null; clicks: number[] } {
  if (state.asleep) return { reaction: "startle", clicks: [] };
  if (state.sulking) return { reaction: null, clicks: [] };
  const kept = [...clicks.filter((at) => now - at < ANGRY_WINDOW_MS), now];
  if (kept.length >= ANGRY_CLICKS) return { reaction: "angry", clicks: [] };
  if (state.dizzy) return { reaction: null, clicks: kept };
  const quick = kept.filter((at) => now - at < DIZZY_WINDOW_MS).length;
  return { reaction: quick >= DIZZY_CLICKS ? "dizzy" : "happy", clicks: kept };
}
