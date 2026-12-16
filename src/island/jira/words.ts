/** What the Jira bot's steps and changes are called (#309). */

import { t } from "../../shared/i18n";
import type { JiraChange, JiraItem, JiraStep } from "../../shared/ipc";

/** The fields with a word of their own; another one shows as Jira names it. */
const FIELDS = ["assignee", "description", "duedate", "issuetype", "labels", "parent", "priority", "summary"] as const;
const isField = (name: string): name is (typeof FIELDS)[number] => (FIELDS as readonly string[]).includes(name);
export const fieldName = (name: string): string => (isField(name) ? t(`jira.field.${name}`) : name);

/** What a step does, or did, and about what. */
function stepText(tense: "doing" | "did", { did, what }: JiraStep): string {
  return did === "projects" || did === "page" ? t(`jira.${tense}.${did}`) : t(`jira.${tense}.${did}`, what);
}

function stepWords(step: JiraStep): string {
  if (step.ok === true) return stepText("did", step);
  return step.ok === null ? `${stepText("doing", step)}…` : `${stepText("doing", step)}: ${t("jira.stepFailed")}`;
}

/** The steps as lines, the same one in a row said once with how many. */
export function stepLines(steps: JiraStep[]): { text: string; ok: boolean | null }[] {
  const lines: { text: string; ok: boolean | null; times: number }[] = [];
  for (const step of steps) {
    const text = stepWords(step);
    const last = lines.at(-1);
    if (last?.text === text) last.times += 1;
    else lines.push({ text, ok: step.ok, times: 1 });
  }
  return lines.map(({ text, ok, times }) => ({ text: times > 1 ? `${text} · ${times}×` : text, ok }));
}

/** "Comment on PROJ-12": what the card asks. */
export const changeTitle = (change: JiraChange): string => t(`jira.change.${change.kind}`, change.key);

/** How a change went: made, not made, or on its way; once it all ended without an answer, nobody knows. */
export function madeLine(change: JiraChange, state: JiraItem["state"]): { text: string; ok: boolean | null } {
  const [row] = change.rows;
  if (change.made) return { ok: true, text: change.kind === "move" && row ? `${change.key}: ${row.before ? `${row.before} → ` : "→ "}${row.after}` : t(`jira.made.${change.kind}`, change.key) };
  if (change.made === null) return state === "changing" ? { ok: null, text: `${changeTitle(change)}…` } : { ok: false, text: t("jira.unknown", changeTitle(change)) };
  return { ok: false, text: t("jira.notMade", changeTitle(change)) };
}

/** Why it did not answer, worded for you; anything else is Claude Code's own. */
export function errorWords(code: string): string {
  switch (code) {
    case "not-connected": return t("jira.err.connector");
    case "signed-out": return t("jira.err.signedOut");
    case "timeout": return t("jira.err.timeout");
    case "busy": return t("jira.err.busy");
    case "invalid": return t("jira.err.invalid");
    case "missing-agent": return t("ask.err.missing", "Claude Code");
    case "closing": return t("ask.err.closing");
    case "": return t("jira.err.silent");
    default: return code;
  }
}
