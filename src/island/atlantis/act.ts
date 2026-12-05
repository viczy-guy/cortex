/**
 * Atlantis from a pull request's box (#163): its line beside the checks,
 * More (the Resumo, Explain, Full plan) and what they open under it, and
 * "Ready to merge · Open on GitHub" once one of yours is approved, green
 * and applied: the merge stays on GitHub. Run plan and Apply… ask Atlantis
 * by a comment Rust words, as the account shown, for the plan shown (ADR
 * 0007); Apply… asks first, in the box itself. Atlantis decides the rest.
 * The facts come from `cortex_core::atlantis`; only the words, what is open
 * and what was asked are kept here.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type Plan } from "../../shared/ipc";
import { atlantisIcon } from "../notch";
import { explainButton, explanation } from "./explain";
import { doneWords, kindName, printed, resumo, sentence } from "./plans";

export interface AtlantisActions {
  /** A page on GitHub: the pull request, the plan's comment. */
  open: (url: string) => void;
  redraw: () => void;
  /** The account a comment to Atlantis goes as: the shown one whose open pull request it is, its own first; none, no Run plan nor Apply…. */
  writer: (url: string) => string | null;
}

/**
 * By pull request: its More and its Resumo, open or not, wherever it shows.
 * shortcut: never pruned (an address and two flags per pull request opened); prune with the summaries if it ever shows.
 */
const opened = new Map<string, { more: boolean; resumo: boolean }>();
const openOf = (url: string): { more: boolean; resumo: boolean } => opened.get(url) ?? { more: false, resumo: false };

/** A comment to Atlantis, by pull request: on its way, sent (until Atlantis takes it), or what failed. */
interface Asked {
  login: string;
  ask: "plan" | "apply";
  /** Its words, as Rust words them, and its project (Atlantis's id), or all. */
  command: string;
  project: string | null;
  /** When the run asked about began, and its plan: once a later run shows, Atlantis took it, and the line says the rest. */
  at: string;
  plannedAt: string;
  phase: "sending" | "sent" | "failed";
  since: number;
  error: string | null;
}

/** shortcut: one per pull request asked, gone once its run moves or another is asked; never pruned otherwise. */
const asked = new Map<string, Asked>();
/** Apply… open, by pull request: for all of it (`project` null) or one project (Atlantis's id), on that plan, as that account. */
const confirming = new Map<string, { project: string | null; plannedAt: string; login: string }>();
/** Atlantis says nothing this long after a comment: the box says so. */
const SILENT_MS = 3 * 60_000;

/** An apply Atlantis refused keeps its plan: drawn as planned, its refusal said apart. */
export const asPlanned = (plan: Plan): Plan => (plan.stage === "apply_failed" && plan.refused ? { ...plan, stage: "planned" } : plan);

/** A plan past planning, whose Resumo, explanation and comment can be seen. */
const planned = (plan: Plan): boolean => plan.stage === "planned" || plan.stage === "applying" || plan.stage === "applied";

/**
 * What was asked on `url`, until Atlantis took it: a later run (GitHub's
 * times compare as text), or its project applied. The same pull request,
 * read earlier by another account, moves nothing.
 */
function stepOf(url: string, plan: Plan): Asked | null {
  const step = asked.get(url);
  if (!step || step.phase === "sending") return step ?? null;
  const moved = plan.at > step.at || (step.project !== null && plan.planned_at === step.plannedAt && plan.targets.some((x) => x.id === step.project && x.applied));
  if (!moved) return step;
  asked.delete(url);
  return null;
}

const silent = (step: Asked): boolean => step.phase === "sent" && Date.now() - step.since > SILENT_MS;
/** On its way, or sent and not taken yet: the line says what runs. */
const busy = (step: Asked | null): step is Asked => step !== null && (step.phase === "sending" || (step.phase === "sent" && !silent(step)));

/** The nodes named `key`, in order: the same pull request may show in two lists. */
const keyed = (key: string): HTMLElement[] => [...document.querySelectorAll<HTMLElement>("[data-keys]")].filter((n) => n.dataset.keys === key);

/** A button, named `key`, whose click redraws: the keyboard's focus, and only it, goes to the `to` drawn in its place, that draw only (ADR 0006). */
function keyButton(className: string, label: string, key: string, to: string, act: () => void): HTMLButtonElement {
  const node = button(className, label, () => {
    const nth = document.activeElement === node ? keyed(key).indexOf(node) : -1;
    act();
    if (nth >= 0) keyed(to)[nth]?.focus();
  });
  node.dataset.keys = key;
  return node;
}

/** A button that opens something below it, and says whether it is open; its arrow is only seen. */
function toggle(url: string, which: "more" | "resumo", label: string, className: string, redraw: () => void, ...more: HTMLElement[]): HTMLButtonElement {
  const now = openOf(url)[which];
  const key = `${which} ${url}`;
  const node = keyButton(className, label, key, key, () => {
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
 * error", "applied · 2 created, 1 changed". Run plan and Apply… (3.10), as
 * the account shown; More opens the Resumo, Explain and Full plan in it.
 * None without Atlantis. `name`: the pull request, for its buttons
 * ("infra-live #812").
 */
export function atlantisLine(url: string, raw: Plan | null, name: string, actions: AtlantisActions): HTMLElement | null {
  if (!raw) return null;
  const plan = asPlanned(raw);
  const line = el("div", "atl-line");
  // Each piece its own item: the line's gap is the space between them.
  const say = (text: string, className?: string): HTMLElement => el("span", className, text);
  line.append(atlantisIcon(), say(t("line.atlantis")));
  const step = stepOf(url, raw);
  // Asked from here: what runs, until Atlantis's own word comes.
  if (busy(step)) {
    line.append(el("span", "atl-mini"), say(t(step.ask === "plan" ? "line.planning" : "line.applying")));
    return line;
  }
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
    case "apply_failed": {
      // A plan's error is in its comment; an apply's in the apply's, on the pull request (`comment_url` is the plan's).
      const where = plan.stage === "plan_failed" ? (plan.comment_url ?? url) : url;
      line.append(say(t(plan.stage === "plan_failed" ? "line.plan" : "line.apply")), say("✗", "atl-line-hot"), say("·"), ...named([button("btn-text", t("box.seeError"), () => actions.open(where))], name));
      break;
    }
    case "locked":
      line.append(say(plan.locked_by ? t("line.lockedBy", plan.locked_by) : t("line.locked")));
      break;
    case "applied":
      line.append(say(`${t("line.applied")} · ${doneWords(plan)}`));
      break;
  }
  line.append(...named(askButtons(url, raw, actions, "btn-text"), name));
  const more = planned(plan) ? moreButtons(url, plan, actions, "btn-text", true) : [];
  // More only when it holds something.
  if (more.length > 0) line.append(...named([toggle(url, "more", t("line.more"), "btn-text", actions.redraw), ...(openOf(url).more ? more : [])], name));
  return line;
}

/** Run plan, and Apply… while its plan can take it (Rust says), as the account shown; none while one was asked. */
function askButtons(url: string, raw: Plan, actions: AtlantisActions, className: string): HTMLElement[] {
  const login = actions.writer(url);
  if (!login || busy(stepOf(url, raw))) return [];
  const out: HTMLElement[] = [];
  if (raw.can_plan) {
    const again = raw.stage !== "planned" && !raw.refused;
    out.push(button(className, t(again ? "atl.ask.planAgain" : "atl.ask.plan"), () => void send(url, raw, login, "plan", null, "atlantis plan", actions.redraw)));
  }
  if (raw.can_apply) {
    out.push(
      keyButton(className, t("atl.ask.apply"), `apply ${url}`, `cancel ${url}`, () => {
        openApply(url, { project: null, plannedAt: raw.planned_at, login });
        actions.redraw();
      }),
    );
  }
  return out;
}

/** Apply… opens for this plan and account, a failure before it gone. */
function openApply(url: string, what: { project: string | null; plannedAt: string; login: string }): void {
  if (asked.get(url)?.phase === "failed") asked.delete(url);
  confirming.set(url, what);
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

/**
 * Under the line: what was asked of Atlantis and its refusal, the Resumo
 * and the explanation it opened, and Apply…'s question.
 */
export function atlantisBelow(url: string, raw: Plan | null, name: string, actions: AtlantisActions): HTMLElement[] {
  if (!raw) return [];
  const { top, question } = asking(url, raw, name, actions);
  return [...top, ...openedBelow(url, raw, name, actions), ...(question ? [question] : [])];
}

/** What the line opened: the Resumo (with "apply only this one"), the explanation. */
function openedBelow(url: string, raw: Plan, name: string, actions: AtlantisActions): HTMLElement[] {
  const plan = asPlanned(raw);
  if (!planned(plan)) return [];
  const out: HTMLElement[] = [];
  const list = openOf(url).resumo ? resumo(plan, url, (project) => onlyOne(url, raw, project, name, actions)) : null;
  if (list) out.push(list);
  const explained = explanation(url, plan);
  if (explained) out.push(explained);
  return out;
}

/**
 * What was asked (on its way: "Running the plan… · commented `atlantis
 * plan` on the PR as @you"; unanswered; failed), Atlantis's refusal, and
 * Apply…'s question once opened.
 */
export function asking(url: string, raw: Plan, name: string, actions: AtlantisActions): { top: HTMLElement[]; question: HTMLElement | null } {
  const top: HTMLElement[] = [];
  const step = stepOf(url, raw);
  if (step?.phase === "sent") top.push(stepLine(url, step, actions));
  // Apply…'s question, open, says its own failure.
  if (step?.phase === "failed" && !(step.ask === "apply" && confirming.has(url))) top.push(el("p", "box-error", t("review.failed", fromRust(step.error ?? ""))));
  if (raw.stage === "apply_failed" && raw.refused && !busy(step)) {
    const why = raw.refused === "other" ? (raw.error ?? "") : t(WHY[raw.refused]);
    const line = el("p", "atl-refused", `✗ ${t("atl.ask.refused", why)} · `);
    line.append(...named([button("btn-text box-inline", t("plan.openPr"), () => actions.open(url))], name));
    top.push(line);
  }
  return { top, question: question(url, raw, name, actions) };
}

const WHY = {
  approval: "atl.ask.why.approval",
  mergeable: "atl.ask.why.mergeable",
  diverged: "atl.ask.why.diverged",
  policies: "atl.ask.why.policies",
  locked: "atl.ask.why.locked",
} as const;

/** A comment sent: what runs, as whom; or that Atlantis has not answered, with the pull request a click away. */
function stepLine(url: string, step: Asked, actions: AtlantisActions): HTMLElement {
  const quiet = silent(step);
  const line = el("p", "atl-asked");
  line.append(
    `${t(quiet ? "atl.ask.silent" : step.ask === "plan" ? "atl.ask.planning" : "atl.ask.applying")} · ${t("atl.ask.commented")} `,
    el("code", undefined, step.command),
    ` ${t("atl.ask.as", step.login)}`,
  );
  if (quiet) line.append(" · ", button("btn-text box-inline", t("plan.openPr"), () => actions.open(url)));
  return line;
}

/**
 * Apply…'s question (3.10), in the box: the comment, the pull request and
 * the account; the projects, when several; the numbers and where; what is
 * destroyed, by name. Its button says the weight: "Apply", "Apply in
 * production", or, in red, "Apply and destroy 2".
 */
function question(url: string, raw: Plan, name: string, actions: AtlantisActions): HTMLElement | null {
  const open = confirming.get(url);
  if (!open) return null;
  const only = open.project;
  const login = actions.writer(url);
  const target = only === null ? undefined : raw.targets.find((x) => x.id === only && !x.applied);
  // Another plan, another account, that project applied, or nothing to apply: the question asked of that one goes.
  if (login !== open.login || raw.planned_at !== open.plannedAt || !raw.can_apply || (only !== null && !target)) {
    confirming.delete(url);
    return null;
  }
  const step = asked.get(url);
  const sending = step?.phase === "sending";
  const failed = step?.phase === "failed" && step.ask === "apply" && step.project === only ? step.error : null;
  const command = target?.command ?? "atlantis apply";
  const panel = el("div", "box-confirm atl-confirm");
  const what = el("p", "atl-ask-what");
  what.append(`${t("atl.ask.comments")} `, el("code", undefined, command), ` ${t("atl.ask.on", name, login)}`);
  panel.append(what);
  const left = raw.targets.filter((x) => !x.applied);
  const rest = !target && left.length < raw.targets.length;
  if (!target && raw.targets.length > 1) {
    const which = left.map((x) => x.label).join(", ");
    panel.append(el("p", "box-as", rest ? t("atl.ask.rest", which) : t("atl.ask.all", left.length, which)));
  }
  // One project, what is left of them (Rust lists every one or none), or the whole plan.
  const counted = target ? [target] : rest ? left : null;
  const sum = (k: "add" | "change" | "destroy"): number => (counted ?? []).reduce((n, x) => n + x[k], 0);
  const n = counted ? { add: sum("add"), change: sum("change"), destroy: sum("destroy") } : printed(raw);
  const shown = counted?.find((x) => x.production) ?? counted?.[0];
  const env = counted ? (shown?.env ?? null) : raw.env;
  const production = counted ? Boolean(shown?.production) : raw.production;
  const numbers = el("p", "atl-line");
  numbers.append(el("span", undefined, `${t("line.add", n.add)} · ${t("line.change", n.change)} ·`), el("span", n.destroy > 0 ? "atl-line-hot" : undefined, t("line.destroy", n.destroy)));
  if (env) numbers.append(el("span", production ? "plan-env plan-env--prod" : "plan-env", env));
  panel.append(numbers);
  if (n.destroy > 0) panel.append(el("p", "box-warn box-warn--hot", t("atl.ask.destroys", gone(raw, counted?.map((x) => x.label) ?? null, n.destroy))));
  if (failed) panel.append(el("p", "box-error", t("review.failed", fromRust(failed))));
  const cancel = keyButton("btn-text", t("common.cancel"), `cancel ${url}`, `apply ${url}`, () => {
    confirming.delete(url);
    if (asked.get(url)?.phase === "failed") asked.delete(url);
    actions.redraw();
  });
  const label = sending ? t("review.sending") : n.destroy > 0 ? t("atl.ask.goDestroy", n.destroy) : production && env ? t("atl.ask.goIn", env) : t("atl.ask.go");
  const go = button(n.destroy > 0 ? "btn-deny" : "btn-allow", label, () => void send(url, raw, login, "apply", only, command, actions.redraw));
  cancel.disabled = sending;
  go.disabled = sending;
  // A screen reader's list of buttons says what each sends, where and as whom.
  const said = `${t("atl.ask.comments")} ${command} ${t("atl.ask.on", name, login)}`;
  for (const node of [cancel, go]) node.setAttribute("aria-label", `${node.textContent ?? ""} · ${said}`);
  const row = el("div", "box-buttons");
  row.append(cancel, go);
  panel.append(row);
  return panel;
}

/** What goes, by name: the destroys and replacements of the plan, or of the projects named (`labels`); the rest counted. */
function gone(plan: Plan, labels: string[] | null, total: number): string {
  const groups = plan.groups.filter((g) => (g.op === "destroy" || g.op === "replace") && (labels === null || (g.project !== null && labels.includes(g.project)))).slice(0, 5);
  if (groups.length === 0) return t("plan.resources", total);
  const names = groups.map((g) => (g.count > 1 ? `${kindName(g.kind, g.count)} ×${g.count}` : g.address)).join(", ");
  const rest = total - groups.reduce((sum, g) => sum + g.count, 0);
  return rest > 0 ? `${names} ${t("plan.more", rest)}` : names;
}

/** By a project's heading in the Resumo: "apply only this one", or that it was; none with one project, or no account to ask as. */
function onlyOne(url: string, raw: Plan, project: string, name: string, actions: AtlantisActions): HTMLElement | null {
  const target = raw.targets.find((x) => x.label === project);
  const login = actions.writer(url);
  if (!target || !login) return null;
  if (target.applied) return el("span", "plan-only-done", t("atl.ask.onlyDone"));
  if (!raw.can_apply || busy(stepOf(url, raw))) return null;
  const node = keyButton("btn-text plan-only", t("atl.ask.only"), `only ${url} ${target.id}`, `cancel ${url}`, () => {
    openApply(url, { project: target.id, plannedAt: raw.planned_at, login });
    actions.redraw();
  });
  node.setAttribute("aria-label", `${t("atl.ask.only")} · ${project} · ${name}`);
  return node;
}

/** Asks Atlantis, as `login`, on the plan shown: Rust words it and checks it is still that plan (ADR 0007). */
async function send(url: string, plan: Plan, login: string, ask: "plan" | "apply", project: string | null, command: string, redraw: () => void): Promise<void> {
  if (asked.get(url)?.phase === "sending") return;
  const step: Asked = { login, ask, command, project, at: plan.at, plannedAt: plan.planned_at, phase: "sending", since: Date.now(), error: null };
  asked.set(url, step);
  if (ask === "plan") confirming.delete(url);
  redraw();
  try {
    await api.githubAtlantis(login, url, plan.planned_at, ask, project);
    Object.assign(step, { phase: "sent", since: Date.now() });
    confirming.delete(url);
    // Nothing else may redraw by then (the same answer from GitHub): the line says Atlantis is silent on time.
    setTimeout(redraw, SILENT_MS + 1_000);
  } catch (error) {
    Object.assign(step, { phase: "failed", error: String(error) });
  }
  redraw();
}

/**
 * An Atlantis notice's box (3.10): what was asked and its refusal; the
 * Resumo, its sentence on the button, and what was opened; Apply…'s
 * question; then its buttons, Open PR (`go`: the notice goes; none beside
 * "Ready to merge", which opens it too), More (Explain, Full plan), or
 * Full plan when it failed: its comment not read yet, See the error
 * (`card`: its card in the Atlantis tab, with its projects' logs); and Run
 * plan, Apply…. `name`: the pull request, for a screen reader.
 */
export function atlantisKit(url: string, raw: Plan, name: string, go: (() => void) | null, card: () => void, actions: AtlantisActions): { above: HTMLElement[]; buttons: HTMLElement[]; below: HTMLElement[] } {
  const plan = asPlanned(raw);
  const { top, question: panel } = asking(url, raw, name, actions);
  const above: HTMLElement[] = [...top];
  const buttons: HTMLElement[] = go ? [button("btn-neutral", t("plan.openPr"), go)] : [];
  const below: HTMLElement[] = [];
  if (planned(plan)) {
    if (plan.groups.length > 0) {
      const says = sentence(plan);
      const sum = toggle(url, "resumo", t("line.resumo"), "btn-text box-sum", actions.redraw, el("span", "box-sum-says", says));
      sum.setAttribute("aria-label", `${t("line.resumo")} · ${says} · ${name}`);
      above.push(sum);
    }
    above.push(...openedBelow(url, raw, name, actions));
    const more = moreButtons(url, plan, actions, "btn-neutral", false);
    if (more.length > 0) buttons.push(toggle(url, "more", t("line.more"), "btn-neutral", actions.redraw));
    if (more.length > 0 && openOf(url).more) below.push(...more);
  } else {
    const comment = plan.comment_url;
    buttons.push(comment ? button("btn-neutral", t("plan.full"), () => actions.open(comment)) : button("btn-neutral", t("box.seeError"), card));
  }
  const asks = atlantisAsks(url, raw, name, actions);
  if (asks) buttons.push(asks);
  if (panel) above.push(panel);
  return { above, buttons, below };
}

/** "✓ Ready to merge · Open on GitHub" (#163): the merge stays on GitHub. `name`: the pull request, for a screen reader. */
export function mergeLine(name: string, go: () => void): HTMLElement {
  const line = el("p", "box-done", `${t("merge.ready")} · `);
  const open = button("btn-text box-inline", t("merge.open"), go);
  open.setAttribute("aria-label", t("merge.openNamed", name));
  line.append(open);
  return line;
}

/** Run plan and Apply…, as the account shown, together at the end of a row of buttons; none while one was asked. */
export function atlantisAsks(url: string, raw: Plan, name: string, actions: AtlantisActions): HTMLElement | null {
  const asks = askButtons(url, raw, actions, "btn-neutral");
  if (asks.length === 0) return null;
  const group = el("span", "atl-asks");
  group.append(...named(asks, name));
  return group;
}

/** For the Atlantis tab's card: "apply only this one" by a project of its Resumo. */
export const atlantisOnly =
  (url: string, raw: Plan, name: string, actions: AtlantisActions) =>
  (project: string): HTMLElement | null =>
    onlyOne(url, raw, project, name, actions);
