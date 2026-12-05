/**
 * Atlantis from a pull request's box (#163): its line beside the checks,
 * More (the Resumo, Explain, Full plan) and what they open under it, and
 * "Ready to merge · Open on GitHub" once one of yours is approved, green
 * and applied: the merge stays on GitHub. The facts come from
 * `cortex_core::atlantis`; only the words and what is open are kept here.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { Plan } from "../../shared/ipc";
import { atlantisIcon } from "../notch";
import { explainButton, explanation } from "./explain";
import { doneWords, printed, resumo, sentence } from "./plans";

export interface AtlantisActions {
  /** A page on GitHub: the pull request, the plan's comment. */
  open: (url: string) => void;
  redraw: () => void;
}

/** By pull request: its More and its Resumo, open or not, wherever it shows. */
const opened = new Map<string, { more: boolean; resumo: boolean }>();
const openOf = (url: string): { more: boolean; resumo: boolean } => opened.get(url) ?? { more: false, resumo: false };

/** A plan past planning, whose Resumo, explanation and comment can be seen. */
const planned = (plan: Plan): boolean => plan.stage === "planned" || plan.stage === "applying" || plan.stage === "applied";

/** A button that opens something below it, and says whether it is open; its arrow is only seen. */
function toggle(url: string, which: "more" | "resumo", label: string, className: string, redraw: () => void, ...more: HTMLElement[]): HTMLButtonElement {
  const now = openOf(url)[which];
  const node = button(className, label, () => {
    opened.set(url, { ...openOf(url), [which]: !openOf(url)[which] });
    redraw();
  });
  const arrow = el("span", "atl-arrow", now ? "▴" : "▾");
  arrow.setAttribute("aria-hidden", "true");
  node.append(arrow, ...more);
  node.setAttribute("aria-expanded", String(now));
  return node;
}

/** A screen reader's list of buttons names the pull request too. */
function named(nodes: HTMLElement[], name: string): HTMLElement[] {
  for (const node of nodes) node.setAttribute("aria-label", `${node.firstChild?.textContent ?? ""} · ${name}`);
  return nodes;
}

/**
 * The line (3.8): "Atlantis: plan ✓ PROD · +2 to add · ~1 to change · −0 to
 * destroy", what goes in red; "planning…" with the ring, "plan ✗ · See the
 * error", "applied · 2 created, 1 changed". More opens the Resumo, Explain
 * and Full plan in it. None without Atlantis. `name`: the pull request, for
 * its buttons ("infra-live #812").
 */
export function atlantisLine(url: string, plan: Plan | null, name: string, actions: AtlantisActions): HTMLElement | null {
  if (!plan) return null;
  const line = el("div", "atl-line");
  // Each piece its own item: the line's gap is the space between them.
  const say = (text: string, className?: string): HTMLElement => el("span", className, text);
  line.append(atlantisIcon(), say(t("line.atlantis")));
  switch (plan.stage) {
    case "planning":
    case "applying":
      line.append(el("span", "atl-mini"), say(t(plan.stage === "planning" ? "line.planning" : "line.applying")));
      break;
    case "planned": {
      const n = printed(plan);
      line.append(say(t("line.planned")));
      if (plan.production && plan.env) line.append(say(plan.env, "plan-env plan-env--prod"));
      line.append(say(`· ${t("line.add", n.add)} · ${t("line.change", n.change)} ·`), say(t("line.destroy", n.destroy), n.destroy > 0 ? "atl-line-hot" : undefined));
      break;
    }
    case "plan_failed":
    case "apply_failed":
      line.append(say(t(plan.stage === "plan_failed" ? "line.plan" : "line.apply")), say("✗", "atl-line-hot"), say("·"), ...named([button("btn-text", t("box.seeError"), () => actions.open(plan.comment_url ?? url))], name));
      break;
    case "locked":
      line.append(say(plan.locked_by ? t("line.lockedBy", plan.locked_by) : t("line.locked")));
      break;
    case "applied":
      line.append(say(`${t("line.applied")} · ${doneWords(plan)}`));
      break;
  }
  if (!planned(plan)) return line;
  line.append(...named([toggle(url, "more", t("line.more"), "btn-text", actions.redraw), ...(openOf(url).more ? moreButtons(url, plan, actions, "btn-text", true) : [])], name));
  return line;
}

/** What More holds: the Resumo (in the line), Explain, Full plan. */
function moreButtons(url: string, plan: Plan, actions: AtlantisActions, className: string, withResumo: boolean): HTMLElement[] {
  const out: HTMLElement[] = [];
  if (withResumo && plan.groups.length > 0) out.push(toggle(url, "resumo", t("line.resumo"), className, actions.redraw));
  const explain = explainButton(url, plan, actions.redraw, className);
  if (explain) out.push(explain);
  const comment = plan.comment_url;
  if (comment) out.push(button(className, t("plan.full"), () => actions.open(comment)));
  return out;
}

/** What the line opened, under it: the Resumo, the explanation. */
export function atlantisBelow(url: string, plan: Plan | null): HTMLElement[] {
  if (!plan || !planned(plan)) return [];
  const out: HTMLElement[] = [];
  const list = openOf(url).resumo ? resumo(plan) : null;
  if (list) out.push(list);
  const explained = explanation(url, plan);
  if (explained) out.push(explained);
  return out;
}

/**
 * An Atlantis notice's box (3.10): the Resumo, its sentence on the button,
 * and what was opened; then its buttons, Open PR (`go`: the notice goes;
 * none beside "Ready to merge", which opens it too) and More (Explain, Full
 * plan), or Full plan when it failed.
 */
export function atlantisKit(url: string, plan: Plan, go: (() => void) | null, actions: AtlantisActions): { above: HTMLElement[]; buttons: HTMLElement[]; below: HTMLElement[] } {
  const above: HTMLElement[] = [];
  const buttons: HTMLElement[] = go ? [button("btn-neutral", t("plan.openPr"), go)] : [];
  const below: HTMLElement[] = [];
  if (planned(plan)) {
    if (plan.groups.length > 0) {
      const says = sentence(plan);
      const sum = toggle(url, "resumo", t("line.resumo"), "btn-text box-sum", actions.redraw, el("span", "box-sum-says", says));
      sum.setAttribute("aria-label", `${t("line.resumo")} · ${says}`);
      above.push(sum, ...atlantisBelow(url, plan));
    } else {
      const explained = explanation(url, plan);
      if (explained) above.push(explained);
    }
    buttons.push(toggle(url, "more", t("line.more"), "btn-neutral", actions.redraw));
    if (openOf(url).more) below.push(...moreButtons(url, plan, actions, "btn-neutral", false));
  } else if (plan.comment_url) {
    const comment = plan.comment_url;
    buttons.push(button("btn-neutral", t("plan.full"), () => actions.open(comment)));
  }
  return { above, buttons, below };
}

/** "✓ Ready to merge · Open on GitHub" (#163): the merge stays on GitHub. */
export function mergeLine(go: () => void): HTMLElement {
  const line = el("p", "box-done", `${t("merge.ready")} · `);
  line.append(button("btn-text box-inline", t("merge.open"), go));
  return line;
}
