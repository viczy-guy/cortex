/**
 * "Explain" under an Atlantis plan (#162, ADR 0006, 11): your click asks
 * Claude Code, with no tools, what the plan changes, what is risky and
 * whether it can be undone. Kept by plan: a new plan run, a new question.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type Explanation, type Plan } from "../shared/ipc";

type Explained = { state: "asking" } | { state: "done"; value: Explanation } | { state: "failed"; error: string };

const explained = new Map<string, Explained>();
const keyOf = (url: string, plan: Plan): string => `${url}\n${plan.planned_at}`;

/** A plan that changes something, once planned: there is something to explain. */
function canExplain(plan: Plan): boolean {
  const planned = plan.stage === "planned" || plan.stage === "applying" || plan.stage === "applied";
  return planned && plan.add + plan.change + plan.replace + plan.destroy > 0;
}

/** "Explain" (or "Explaining…" while Claude Code reads it); none once explained. */
export function explainButton(url: string, plan: Plan, redraw: () => void): HTMLButtonElement | null {
  if (!canExplain(plan)) return null;
  const key = keyOf(url, plan);
  const now = explained.get(key);
  if (now?.state === "done") return null;
  const asking = now?.state === "asking";
  const ask = button("btn-neutral", t(asking ? "explain.asking" : now?.state === "failed" ? "explain.again" : "explain.ask"), () => {
    if (explained.get(key)?.state === "asking") return;
    explained.set(key, { state: "asking" });
    redraw();
    api.explainPlan(url)
      .then((value) => explained.set(key, { state: "done", value }))
      .catch((error: unknown) => explained.set(key, { state: "failed", error: String(error) }))
      .finally(redraw);
  });
  ask.disabled = asking;
  return ask;
}

/** The three answers, or why there are none; nothing before you ask. */
export function explanation(url: string, plan: Plan): HTMLElement | null {
  if (!canExplain(plan)) return null;
  const now = explained.get(keyOf(url, plan));
  if (!now || now.state === "asking") return null;
  if (now.state === "failed") return el("div", "req-error", errorText(now.error));
  const node = el("div", "explain");
  const parts = [
    ["explain.changes", now.value.changes],
    ["explain.risks", now.value.risks],
    ["explain.undo", now.value.undo],
  ] as const;
  for (const [title, text] of parts) {
    const part = el("div", "explain-part");
    part.append(el("b", undefined, t(title)), el("p", undefined, text));
    node.append(part);
  }
  node.append(el("small", "explain-note", t("explain.note")));
  return node;
}

/** Words for what Ferlo itself reports; anything else is the CLI's own. */
function errorText(error: string): string {
  switch (error) {
    case "gone":
      return t("explain.err.gone");
    case "missing-agent":
      return t("explain.err.missing");
    case "timeout":
      return t("explain.err.timeout");
    case "closing":
      return t("ask.err.closing");
    case "busy":
      return t("explain.asking");
    case "no answer":
      return t("explain.err.none");
    default:
      return error.trim() || t("explain.err.none");
  }
}
