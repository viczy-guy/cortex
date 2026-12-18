/**
 * "Explain" under an Atlantis plan (#162, ADR 0006, 11): your click asks
 * Claude Code, with no tools, what the plan changes, what is risky and
 * whether it can be undone. Kept by plan: a new plan run, a new question.
 */

import { button, el } from "../../shared/dom";
import { language, t } from "../../shared/i18n";
import { api, type Explanation, type Plan } from "../../shared/ipc";

type Explained = { state: "asking" } | { state: "done"; value: Explanation } | { state: "failed"; error: string };

const explained = new Map<string, Explained>();
/** As `cortex_core::explain::explain_key`: the plan run, its comment once read, the language. */
const keyOf = (url: string, plan: Plan): string => `${url}\n${plan.planned_at}\n${plan.comment_url ?? ""}\n${language()}`;
/** While one runs, a second ask (after a reload) waits for it this long between tries. */
const BUSY_RETRY_MS = 3000;

/** A plan that changes something, once planned: as `cortex_core::explain::can_explain`. */
function canExplain(plan: Plan): boolean {
  const planned = plan.stage === "planned" || plan.stage === "applying" || plan.stage === "applied";
  return planned && (plan.add > 0 || plan.change > 0 || plan.replace > 0 || plan.destroy > 0);
}

/** Ask Rust; one already running (asked before a reload) is waited for, not shown as a failure. */
function ask(url: string, plannedAt: string, key: string, redraw: () => void): void {
  api.explainPlan(url, plannedAt)
    .then((value) => {
      explained.set(key, { state: "done", value });
      redraw();
    })
    .catch((error: unknown) => {
      if (error === "busy") {
        window.setTimeout(() => ask(url, plannedAt, key, redraw), BUSY_RETRY_MS);
        return;
      }
      explained.set(key, { state: "failed", error: String(error) });
      redraw();
    });
}

/** "Explain" (or "Explaining…" while Claude Code reads it), in the look asked; none once explained. */
export function explainButton(url: string, plan: Plan, redraw: () => void, className = "btn-neutral"): HTMLButtonElement | null {
  if (!canExplain(plan)) return null;
  const key = keyOf(url, plan);
  const now = explained.get(key);
  if (now?.state === "done") return null;
  const asking = now?.state === "asking";
  const node = button(className, t(asking ? "explain.asking" : now?.state === "failed" ? "explain.again" : "explain.ask"), () => {
    if (explained.get(key)?.state === "asking") return;
    explained.set(key, { state: "asking" });
    redraw();
    ask(url, plan.planned_at, key, redraw);
  });
  node.disabled = asking;
  return node;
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
export function errorText(error: string): string {
  switch (error) {
    case "gone":
      return t("explain.err.gone");
    case "missing-agent":
      return t("explain.err.missing");
    case "timeout":
      return t("explain.err.timeout");
    case "closing":
      return t("ask.err.closing");
    case "no answer":
    case "failed":
      return t("explain.err.none");
    default:
      return error.trim() || t("explain.err.none");
  }
}
