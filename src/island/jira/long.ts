/**
 * Whether a change is more than the closed island's card shows at once: it
 * is then read whole in its section before Allow (#309). No imports:
 * `scripts/check-jira.mjs` runs it in Node.
 */

interface Shown {
  title: string;
  text: string | null;
  rows: { before: string | null; after: string }[];
}

export function tooLong(changes: Shown[]): boolean {
  const texts = changes.flatMap((c) => [c.title, c.text ?? "", ...c.rows.flatMap((r) => [r.before ?? "", r.after])]);
  const breaks = texts.reduce((n, text) => n + text.split("\n").length - 1, 0);
  return changes.length > 3 || texts.join("").length > 500 || breaks > 8 || changes.some((c) => c.rows.length > 4);
}
