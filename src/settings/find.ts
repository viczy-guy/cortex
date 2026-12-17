/**
 * The search of the island's Settings (#311): the lines of every page that
 * have the words written. No imports but types: `scripts/check-settings.mjs`
 * runs it in Node.
 */

export interface Line {
  title: string;
  /** What is written under it. */
  about: string;
  /** Its page, its section and the words that find them. */
  around: string;
}

/** Lower case and no accents: "Ação" is found by "acao"; and "som" finds "sons" ("n" before the "s"). */
const plain = (text: string): string[] =>
  text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((word) => word.replace(/m$/, "n"));

/** A plural finds its singular too. */
const wanted = (query: string): string[] => plain(query).map((word) => (word.length > 3 ? word.replace(/s$/, "") : word));

const has = (text: string[], word: string): boolean => text.some((one) => one.startsWith(word));

/**
 * The lines that have every word, the ones that have them in their name
 * first. A word only `around` is not enough: the whole page would come.
 */
export function find<T extends Line>(lines: readonly T[], query: string, most: number): T[] {
  const words = wanted(query);
  if (words.length === 0) return [];
  const found: [number, T][] = [];
  for (const line of lines) {
    const [title, about, around] = [plain(line.title), plain(line.about), plain(line.around)];
    if (!words.every((word) => has(title, word) || has(about, word) || has(around, word))) continue;
    const named = words.filter((word) => has(title, word)).length;
    if (named === 0 && !words.some((word) => has(about, word))) continue;
    found.push([named, line]);
  }
  return found.sort(([a], [b]) => b - a).slice(0, most).map(([, line]) => line);
}
