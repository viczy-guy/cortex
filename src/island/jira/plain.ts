import type { JiraLine } from "../../shared/ipc";

/** What it wrote, to paste elsewhere: a list keeps its dashes, a link its address. No imports at run time: `scripts/check-jira.mjs` runs it. */
export function plain(lines: JiraLine[]): string {
  return lines
    .map((line) => (line.item ? "- " : "") + line.pieces.map((p) => (p.url && p.url !== p.text ? `${p.text} (${p.url})` : p.text)).join(""))
    .join("\n");
}
