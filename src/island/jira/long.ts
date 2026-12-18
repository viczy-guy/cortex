/**
 * Whether a change is more than the closed island's card shows at once: it
 * is then read whole in its section before Allow (#309). No imports:
 * `scripts/check-jira.mjs` runs it in Node.
 */

interface Shown {
  title: string;
  text: string | null;
  rows: { name: string; before: string | null; after: string }[];
}

/** The closed card's width, in letters, and the lines it has room for. */
const WIDE = 55;
const LINES = 14;

const linesOf = (text: string): number => text.split("\n").reduce((n, line) => n + Math.max(1, Math.ceil(line.length / WIDE)), 0);

export function tooLong(changes: Shown[]): boolean {
  const lines = changes.flatMap((c) => [linesOf(c.title) + 1, c.text === null ? 0 : linesOf(c.text), ...c.rows.map((r) => linesOf(`${r.name} ${r.before ?? ""} ${r.after}`))]);
  return lines.reduce((all, n) => all + n, 0) > LINES;
}
