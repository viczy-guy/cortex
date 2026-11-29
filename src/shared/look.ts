/**
 * The look picked in Personalization (#194), as the tokens every window
 * draws with. The island stays black and each notice keeps its color: only
 * the brand's color, the mascot at rest and the Sticker's body and bandana
 * change.
 */

import type { IslandPrefs, LookColor } from "./ipc";
import { type Mascot, MASCOTS } from "./mascots";

/** The mascots drawn in the brand's color (#193): they rest in it. The older ones rest in white. */
const IN_BRAND: ReadonlySet<string> = new Set(MASCOTS.slice(0, MASCOTS.indexOf("eyes")));

/** A picked main color paints every mascot at rest; the app's own, only the ones drawn with it. */
export const restsInBrand = (prefs: IslandPrefs, mascot: Mascot): boolean => prefs.main_picked || IN_BRAND.has(mascot);

/**
 * The ready-made colors of each row, after the app's own (`own_colors`, from
 * Rust); any other comes from the system's picker. Data for the user to pick
 * from, not colors the app draws itself with.
 */
export const PALETTES: Record<LookColor, readonly string[]> = {
  main: ["#60a5fa", "#a78bfa", "#f9a8d4", "#fb923c", "#fde047", "#86efac", "#f5f6fa"],
  body: ["#ffffff", "#1e293b", "#3b1d4a", "#134e4a"],
  bandana: ["#f5f6fa", "#fde047", "#a78bfa"],
};

export function applyLook(prefs: IslandPrefs): void {
  // On the element that carries the theme (`[data-theme]`), whose tokens these replace.
  const style = document.body.style;
  // Without a pick, the tokens of `tokens.css` stand.
  if (prefs.main_picked) style.setProperty("--brand", prefs.color_main);
  else style.removeProperty("--brand");
  // Read by the mascot alone (island.css, splash.css): `--mascot` stays what else is drawn with.
  if (restsInBrand(prefs, prefs.mascot)) style.setProperty("--mascot-rest", "var(--brand)");
  else style.removeProperty("--mascot-rest");
  // The brand's shades: the app's own as drawn, a picked color mixed toward black.
  for (const [token, share] of [["--brand-hill", 88], ["--brand-ground", 60], ["--brand-road", 45]] as const) {
    if (prefs.main_picked) style.setProperty(token, `color-mix(in srgb, ${prefs.color_main} ${share}%, var(--notch))`);
    else style.removeProperty(token);
  }
  style.setProperty("--mascot-body", prefs.body_shown);
  style.setProperty("--mascot-bandana", prefs.color_bandana);
}
