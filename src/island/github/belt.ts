/**
 * The belt of a pull request (#308): a stop for Atlantis and for each robot
 * at work on it, its image in a ring of its state's color. A click opens
 * what it left: the checks by name, its comments, or the plan and what to do
 * about it (#163). Small beside a closed row, whole in the open one. The
 * facts come from Rust; a robot's words are read on your click, and drawn
 * as plain text.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type Plan, type PullRequest, type Robot, type RobotComment } from "../../shared/ipc";
import { applyButton, askButtons, askedNow, asking, asPlanned, type AtlantisActions, atlantisOnly } from "../atlantis/act";
import { counts, logLink, nowLine, timer } from "../atlantis/atlantis";
import { explainButton, explanation } from "../atlantis/explain";
import { alerts, appliedLine, planRows, resumo } from "../atlantis/plans";
import { focusOnDraw, keepFocus } from "../history/history";
import { atlantisIcon } from "../notch";
import { checkChips } from "../notices/boxes";
import { face } from "./faces";
import { waited } from "./reviews";
import { ATLANTIS, openStop, type Stop, stopsOf } from "./stops";

export interface BeltActions extends AtlantisActions {
  /** The account a robot's comments are read as: one this pull request shows for. */
  reader: (url: string) => string | null;
}

/**
 * By pull request: the stop you opened, or none once you closed it; and
 * whether the resolved comments and the whole plan show.
 * shortcut: never pruned (an address and a word per pull request opened); prune with the summaries if it ever shows.
 */
const picked = new Map<string, string | null>();
const whole = new Set<string>();

/** A robot's comments, by pull request and robot: read again once it writes or one is resolved. */
interface Read {
  version: string;
  comments: RobotComment[] | null;
  failed: string | null;
}
const reads = new Map<string, Read>();

const stopsNow = (pull: PullRequest): Stop[] => stopsOf(pull, pull.plan !== null && askedNow(pull.url, pull.plan) !== null);

export function pickStop(url: string, id: string): void {
  picked.set(url, id);
}

/** A stop in sight in the open row. */
export const stopShown = (pull: PullRequest, id: string): boolean => openStop(stopsNow(pull), picked.get(pull.url))?.id === id;

/** How many go now. */
export const goingNow = (pull: PullRequest): number => stopsNow(pull).filter((stop) => stop.state === "run").length;

const nameOf = (stop: Stop): string => (stop.robot ? (stop.robot.id === "github-actions" ? t("belt.checks") : stop.robot.name) : "Atlantis");

function sign(stop: Stop): HTMLElement {
  const ring = el("span", `robot robot--${stop.state}`);
  // GitHub writes a robot's login so: a person may have the same one.
  ring.append(stop.robot ? face(`${stop.robot.id}[bot]`, "robot-face", nameOf(stop)) : atlantisIcon());
  return ring;
}

/** What it says of itself in two or three words, and since when it runs. */
function saying(pull: PullRequest, stop: Stop): { say: string; since?: string; hot?: boolean } {
  const { robot, plan } = stop;
  if (robot) {
    const failed = (robot.runs ?? []).filter((run) => run.state === "failing");
    switch (robot.state) {
      case "running":
        return { say: robot.total > 1 ? t("belt.of", robot.done, robot.total) : t("belt.running"), since: robot.since };
      case "failed":
        return { say: failed.length > 1 ? t("belt.failedMany", failed.length) : t("belt.failedOne", failed[0]?.name ?? "") };
      case "open":
        return { say: t("belt.comments", robot.open) };
      case "said":
        return { say: t("belt.said") };
      case "done":
        return { say: robot.total > 1 ? t("belt.of", robot.done, robot.total) : t("belt.passed") };
    }
  }
  if (!plan) return { say: "" };
  const asked = askedNow(pull.url, plan);
  if (asked) return { say: t(asked === "plan" ? "line.planning" : "line.applying") };
  switch (plan.stage) {
    case "planning":
    case "applying":
      return { say: t(plan.stage === "planning" ? "line.planning" : "line.applying"), since: plan.live?.since ?? plan.at };
    case "planned":
      return { say: counts(plan), hot: plan.destroy + plan.replace > 0 };
    case "plan_failed":
      return { say: t("belt.planFailed") };
    case "apply_failed":
      return { say: t(plan.refused ? "belt.refused" : "belt.applyFailed") };
    case "locked":
      return { say: plan.locked_by ? t("line.lockedBy", plan.locked_by) : t("line.locked") };
    case "applied":
      return { say: t("line.applied") };
  }
}

/** Where a plan goes that asks for care: production. */
const production = (stop: Stop): string | null => (stop.plan?.production ? stop.plan.env : null);

/** A closed row's: only the images, each opening the row on its stop. */
export function miniBelt(pull: PullRequest, name: string, go: () => void): HTMLElement | null {
  const stops = stopsNow(pull);
  if (stops.length === 0) return null;
  const node = el("span", "belt-mini");
  for (const stop of stops) {
    const one = keepFocus(button("belt-mini-stop", "", () => {
      picked.set(pull.url, stop.id);
      go();
    }), `belt ${pull.url} ${stop.id}`);
    one.className = "belt-mini-stop";
    one.title = `${nameOf(stop)}: ${saying(pull, stop).say}`;
    one.setAttribute("aria-label", `${one.title} · ${name}`);
    one.append(sign(stop));
    node.append(one);
  }
  return node;
}

/** The open row's: every stop with its words, and what the open one left. */
export function belt(pull: PullRequest, name: string, actions: BeltActions): HTMLElement[] {
  const stops = stopsNow(pull);
  if (stops.length === 0) return [];
  const open = openStop(stops, picked.get(pull.url));
  const line = el("div", "belt");
  for (const stop of stops) {
    const on = stop === open;
    const one = keepFocus(button("belt-stop", "", () => {
      picked.set(pull.url, on ? null : stop.id);
      actions.redraw();
    }), `belt ${pull.url} ${stop.id}`);
    one.className = `belt-stop${on ? " on" : ""}`;
    one.setAttribute("aria-expanded", String(on));
    const title = el("b", undefined, nameOf(stop));
    const env = production(stop);
    if (env) title.append(" ", el("em", "belt-prod", env));
    const { say, since, hot } = saying(pull, stop);
    const small = el("small", stop.state === "bad" || hot ? "belt-hot" : stop.state === "left" ? "belt-left" : undefined, since ? `${say} · ` : say);
    if (since) small.append(timer(since));
    const words = el("span", "belt-words");
    words.append(title, small);
    one.append(sign(stop), words);
    line.append(one);
  }
  return [line, ...(open ? [panel(pull, open, name, actions)] : [])];
}

function panel(pull: PullRequest, stop: Stop, name: string, actions: BeltActions): HTMLElement {
  const box = el("section", "belt-panel");
  box.setAttribute("aria-label", `${nameOf(stop)} · ${name}`);
  const head = el("div", "belt-head");
  const close = keepFocus(button("belt-x", "×", () => {
    // The keys, if they were here, go back to its stop.
    if (document.activeElement === close) focusOnDraw(`belt ${pull.url} ${stop.id}`);
    picked.set(pull.url, null);
    actions.redraw();
  }), `belt close ${pull.url}`);
  close.className = "belt-x";
  close.setAttribute("aria-label", `${t("common.close")} · ${nameOf(stop)}`);
  const env = production(stop);
  const when = el("span", "belt-when");
  head.append(sign(stop), el("b", undefined, nameOf(stop)), ...(env ? [el("em", "belt-prod", env)] : []), when, close);
  box.append(head);
  if (stop.robot) {
    when.textContent = stop.robot.said_at ? t("belt.saidAgo", waited(stop.robot.said_at)) : "";
    box.append(...robotLeft(pull, stop.robot, name, actions));
  } else if (stop.plan) {
    when.textContent = stop.state === "ok" ? t(stop.plan.stage === "applied" ? "belt.appliedAgo" : "belt.planAgo", waited(stop.plan.at)) : "";
    box.append(...planLeft(pull, stop.plan, name, actions));
  }
  return box;
}

const foot = (name: string, nodes: HTMLElement[]): HTMLElement[] => {
  if (nodes.length === 0) return [];
  for (const node of nodes) if (!node.hasAttribute("aria-label")) node.setAttribute("aria-label", `${node.firstChild?.textContent ?? ""} · ${name}`);
  const row = el("div", "box-buttons");
  row.append(...nodes);
  return [row];
};

/** A robot's: its checks by name, when they say more than the stop, and its comments. The row's own button opens GitHub. */
function robotLeft(pull: PullRequest, robot: Robot, name: string, actions: BeltActions): HTMLElement[] {
  const out: HTMLElement[] = [];
  const runs = robot.runs ?? [];
  if (robot.state === "failed" || runs.length > 1) out.push(checkChips(runs));
  if (robot.total > runs.length) out.push(el("p", "belt-note", t("belt.moreChecks", robot.total - runs.length)));
  if (robot.said_at) out.push(...comments(pull, robot, name, actions));
  else if (robot.state === "running" && robot.id !== "github-actions") out.push(el("p", "belt-note", t("belt.reading")));
  else if (robot.state === "done" && robot.id !== "github-actions") out.push(el("p", "belt-note", t("belt.nothing")));
  return out;
}

/** Read once for each thing it writes or that is resolved, as the account that sees the pull request. */
function read(pull: PullRequest, robot: Robot, actions: BeltActions): Read | null {
  const key = `${pull.url}\n${robot.id}`;
  const version = `${robot.said_at} ${robot.open} ${robot.resolved}`;
  const known = reads.get(key);
  if (known?.version === version) return known;
  const login = actions.reader(pull.url);
  if (!login) return known ?? null;
  // What was read stays in sight while the rest comes.
  const now: Read = { version, comments: known?.comments ?? null, failed: null };
  reads.set(key, now);
  void api.githubRobotComments(login, pull.url, robot.id).then((comments) => {
    now.comments = comments;
  }, (error: unknown) => {
    now.failed = String(error);
  }).finally(() => {
    if (reads.get(key) === now) actions.redraw();
  });
  return now;
}

function comments(pull: PullRequest, robot: Robot, name: string, actions: BeltActions): HTMLElement[] {
  const now = read(pull, robot, actions);
  if (now?.failed) {
    const line = el("p", "box-error", `${t("belt.failedRead", fromRust(now.failed))} `);
    line.append(button("btn-text box-inline", t("ana.again"), () => {
      reads.delete(`${pull.url}\n${robot.id}`);
      actions.redraw();
    }));
    return [line];
  }
  if (!now?.comments) return [el("p", "belt-note", t("belt.loading"))];
  const open = now.comments.filter((comment) => !comment.resolved);
  const done = now.comments.filter((comment) => comment.resolved);
  const key = `${pull.url}\n${robot.id}`;
  const out = open.map((comment) => commentBox(comment, name, actions));
  if (done.length > 0) {
    const all = whole.has(key);
    const more = keepFocus(button("btn-text belt-more", `${t("belt.resolved", done.length)} ${all ? "▴" : "▾"}`, () => {
      if (all) whole.delete(key);
      else whole.add(key);
      actions.redraw();
    }), `belt resolved ${key}`);
    more.setAttribute("aria-expanded", String(all));
    out.push(more, ...(all ? done.map((comment) => commentBox(comment, name, actions)) : []));
  }
  return out.length > 0 ? out : [el("p", "belt-note", t("belt.nothing"))];
}

const SEVERE = { high: "red", medium: "amber", low: "green" } as const;

/** A comment: how severe, its title, the line it is about, its words and the code. */
function commentBox(comment: RobotComment, name: string, actions: BeltActions): HTMLElement {
  const box = el("article", `belt-said${comment.resolved ? " belt-said--done" : ""}`);
  const top = el("div", "belt-said-head");
  if (comment.severity) top.append(el("span", `pr-chip risk tone-${SEVERE[comment.severity]}`, t(`belt.severity.${comment.severity}`)));
  if (comment.title) top.append(el("b", undefined, comment.title));
  const go = button("btn-text box-inline", "GitHub ↗", () => actions.open(comment.url));
  go.setAttribute("aria-label", `${t("belt.openComment")} · ${comment.title ?? name}`);
  top.append(go);
  box.append(top);
  if (comment.file) box.append(el("code", "belt-file", comment.line ? `${comment.file}:${comment.line}` : comment.file));
  if (comment.text) box.append(el("p", undefined, comment.text));
  if (comment.code && !comment.resolved) {
    const code = el("pre", "belt-code");
    comment.code.forEach((line, i, all) => code.append(el("span", i === all.length - 1 ? "on" : undefined, line || " ")));
    box.append(code);
  }
  return box;
}

/**
 * Atlantis's: what the plan creates, changes and destroys, or what runs,
 * failed or is locked; then what may be asked of it, as today (#163).
 */
function planLeft(pull: PullRequest, raw: Plan, name: string, actions: BeltActions): HTMLElement[] {
  const { url } = pull;
  const plan = asPlanned(raw);
  const { top, question } = asking(url, raw, name, actions);
  const asked = askedNow(url, raw) !== null;
  const out: HTMLElement[] = [...top];
  const done = plan.stage === "planned" || plan.stage === "applied";
  // Asked from here: its line says what runs, until Atlantis takes it.
  if (!done && !asked) out.push(nowLine({ pull, own: true, merged: false, order: 0, at: "" }, plan, actions.open));
  if (plan.stage === "applied") out.push(appliedLine(plan));
  const links: HTMLElement[] = [];
  if (done || plan.stage === "applying") {
    if (plan.stage !== "applied") {
      out.push(...planRows(plan));
      for (const alert of alerts(plan)) out.push(el("div", `plan-alert${alert.hot ? " plan-alert--hot" : ""}`, alert.text));
    }
    const explain = explainButton(url, plan, actions.redraw, "btn-text");
    if (explain) links.push(explain);
    const all = whole.has(url);
    const list = resumo(plan, url, atlantisOnly(url, raw, name, actions));
    if (list) {
      const more = keepFocus(button("btn-text", `${t("plan.full")} ${all ? "▴" : "▾"}`, () => {
        if (all) whole.delete(url);
        else whole.add(url);
        actions.redraw();
      }), `belt plan ${url}`);
      more.setAttribute("aria-expanded", String(all));
      links.push(more);
      if (all) out.push(list);
    }
    const explained = explanation(url, plan);
    if (explained) out.push(explained);
  }
  const comment = plan.comment_url;
  if (comment) {
    const go = logLink(comment, false, actions.open);
    go.textContent = "GitHub ↗";
    go.setAttribute("aria-label", `${t("belt.openComment")} · ${name}`);
    links.push(go);
  }
  if (question) return [...out, question];
  return [...out, ...foot(name, [...links, ...askButtons(url, raw, actions, "btn-neutral")])];
}

/** "Apply…" among the open row's own buttons: it opens Atlantis's stop on its question. None with the stop open, which has it. */
export function applyInFoot(pull: PullRequest, actions: BeltActions): HTMLElement[] {
  if (!pull.plan || stopShown(pull, ATLANTIS)) return [];
  const apply = applyButton(pull.url, pull.plan, actions, "btn-allow", () => picked.set(pull.url, ATLANTIS));
  return apply ? [apply] : [];
}
