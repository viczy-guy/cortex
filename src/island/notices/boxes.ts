/**
 * A box per kind of notice (#255): the same top line on every one (who ·
 * what happened · where · how long ago) and a body of its kind, so its shape
 * tells what it is before it is read. Review requests stack in one deck
 * (#179). The facts come from Rust; only the drawing is made here.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import type { Checks, GithubNotice, PullRequest, SessionView } from "../../shared/ipc";
import { agentIcon, agentName, atlantisIcon, prIcon } from "../notch";
import { appliedLine, envTags, planChips, planCounts, sentence } from "../atlantis/plans";
import { isReview, waited } from "../github/reviews";
import type { ViewNotice } from "./notices";

export interface BoxActions {
  /** A box's button: that notice goes, and GitHub's open (the click on its line, before #255). */
  act: (notice: ViewNotice) => void;
  clearAll: () => void;
  /** An Atlantis box's button: its pull request's card (#173). */
  plan: (notice: ViewNotice) => void;
  /** A pull request GitHub sent, by its address: its size, its checks and who approved it. */
  pull: (url: string) => PullRequest | undefined;
}

/**
 * The boxes, the most urgent first; review requests in one deck where the
 * first of them would be. With two or more, "Clear all" on top, in text.
 * The ones whose phrase was on screen as the island opened are lit.
 */
export function noticeBoxes(notices: ViewNotice[], actions: BoxActions, lit: ReadonlySet<string> = new Set()): HTMLElement {
  const list = el("div", "notice-boxes");
  if (notices.length > 1) list.append(button("btn-text btn-clear", t("rows.clearAll"), actions.clearAll));
  const reviews = notices.filter(isReview);
  for (const notice of notices) {
    if (reviews.length > 1 && isReview(notice)) {
      if (notice === reviews[0]) list.append(deck(reviews, actions, lit));
      continue;
    }
    const box = el("article", `box tone-${notice.tone}${lit.has(notice.key) ? " box--lit" : ""}`);
    box.dataset.key = notice.key;
    box.append(...(notice.session ? agentBox(notice, notice.session, actions) : notice.github ? githubBox(notice, notice.github, actions) : plainBox(notice, actions)));
    list.append(box);
  }
  return list;
}

/** The top line: who · what happened · where · how long ago (left out when unknown). */
function head(sign: Element, say: string, where: string, ago: string): HTMLElement {
  const line = el("div", "box-head");
  line.append(sign, el("b", undefined, say));
  if (where) line.append(el("span", "box-where", where));
  if (ago) line.append(el("time", "box-ago", ago));
  return line;
}

function buttons(...nodes: HTMLElement[]): HTMLElement {
  const row = el("div", "box-buttons");
  row.append(...nodes);
  return row;
}

const agoMs = (ms: number): string => waited(new Date(ms).toISOString());

const AGENT_SAYS: Partial<Record<SessionView["state"], "box.finished" | "box.waits" | "box.failed">> = {
  finished: "box.finished",
  waiting_input: "box.waits",
  error: "box.failed",
};

/**
 * An agent's: what was asked and what changed, the question it waits on, or
 * the step it failed at. Ferlo cannot bring its terminal forward, so its
 * button only lets the notice go.
 */
function agentBox(notice: ViewNotice, session: SessionView, actions: BoxActions): HTMLElement[] {
  const agent = session.key.agent;
  const says = AGENT_SAYS[session.state];
  const folder = session.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? "";
  const parts = [head(agentIcon(agent), says ? t(says, agentName(agent)) : notice.say, folder, agoMs(session.last_event_ms))];
  const last = session.ticker.at(-1)?.label;
  if (session.state === "finished") parts.push(receipt(session));
  else if (session.state === "waiting_input" && last) parts.push(el("div", "box-ask", last));
  else if (session.state === "error" && last) parts.push(errorLine(fromRust(last)));
  parts.push(buttons(button("btn-neutral", t("away.dismiss"), () => actions.act(notice))));
  return parts;
}

/** What was asked, in quotes, and what it took: "4 min · 3 files · +40 −12". */
function receipt(session: SessionView): HTMLElement {
  const node = el("div", "box-receipt");
  if (session.prompt) node.append(el("q", undefined, session.prompt));
  const took = Math.max(0, session.last_event_ms - (session.prompt_at_ms ?? session.started_at_ms));
  const stats = el("div", "box-stats", t("box.took", Math.floor(took / 60_000)));
  if (session.changes.length > 0) {
    const added = session.changes.reduce((n, change) => n + change.added, 0);
    const removed = session.changes.reduce((n, change) => n + change.removed, 0);
    stats.append(` · ${t("box.files", session.changes.length)} · `, ...size(added, removed));
  }
  node.append(stats);
  return node;
}

const size = (added: number, removed: number): HTMLElement[] => [el("span", "box-add", `+${added}`), el("span", "box-del", ` −${removed}`)];

/** A line in code letters, after a red ✗: an agent's last step, a plan's error. */
function errorLine(text: string): HTMLElement {
  const line = el("div", "box-err", `✗ ${text}`);
  line.title = text;
  return line;
}

/** GitHub's and Atlantis's: the pull request's ticket, the approval, the checks, the plan's numbers. */
function githubBox(notice: ViewNotice, github: GithubNotice, actions: BoxActions): HTMLElement[] {
  const pull = actions.pull(github.url);
  const open = (label: "box.open" | "box.seeError"): HTMLElement => buttons(button("btn-neutral", t(label), () => actions.act(notice)));
  switch (github.kind) {
    case "review": {
      const who = pull?.requested_by ?? pull?.author;
      const say = pull && who ? t("box.review", who) : notice.say;
      return [head(prIcon(), say, pull ? where(pull) : notice.detail, waited(pull?.requested_at)), ticket(github, pull, notice), open("box.open")];
    }
    case "approved": {
      const by = pull?.approved_by ?? [];
      const say = by[0] ? t("box.approved", by[0], github.number) : t("box.approvedPr", github.number);
      // Your words (#135), whole: in a box there is room for a second line.
      const words = el("div");
      words.append(el("p", "box-words", notice.say));
      if (by.length > 0) words.append(el("div", "box-by", t("box.approvedBy", by.join(", "))));
      const cel = el("div", "box-cel");
      cel.append(el("span", "box-disc", "✓"), words);
      return [head(prIcon(), say, notice.detail, waited(pull?.approved_at)), cel, open("box.open")];
    }
    case "failed": {
      const parts = [head(prIcon(), t("box.prFailed", github.number), notice.detail, "")];
      if (pull?.check_runs) parts.push(checkChips(pull.check_runs));
      return [...parts, open("box.seeError")];
    }
    case "action":
      return [head(prIcon(), notice.say, notice.detail, ""), open("box.seeError")];
    default:
      return atlantisBox(notice, github.kind, actions);
  }
}

/** "infra-live #812": where a pull request is. */
const where = (pull: PullRequest): string => `${pull.repo.split("/").at(-1) ?? pull.repo} #${pull.number}`;

/** A review request: who asks, the title, its checks and its size, as a ticket. */
function ticket(github: GithubNotice, pull: PullRequest | undefined, notice: ViewNotice): HTMLElement {
  const node = el("div", "box-ticket");
  const who = pull?.requested_by ?? pull?.author;
  const stub = el("span", "box-stub");
  if (who) {
    // shortcut: the initial stands for the person's photo until #90 brings it.
    const face = el("span", "box-face", who.slice(0, 1));
    face.title = who;
    stub.append(face);
  } else stub.append(prIcon());
  const body = el("div", "box-ticket-body");
  body.append(el("b", "box-title", pull?.title ?? github.title));
  const meta = el("div", "box-meta");
  if (pull && pull.checks !== "none") meta.append(el("span", `box-state box-state--${pull.checks}`, t(CHECKS[pull.checks])));
  if (pull && pull.files > 0) {
    const sized = el("span", "box-size");
    sized.append(...size(pull.additions, pull.deletions), ` · ${t("box.files", pull.files)}`);
    meta.append(sized);
  }
  if (notice.plan) meta.append(planChips(notice.plan));
  if (meta.childNodes.length > 0) body.append(meta);
  node.append(stub, body);
  return node;
}

const CHECKS: Record<Exclude<Checks, "none">, "prs.passing" | "prs.pending" | "prs.failing"> = {
  passing: "prs.passing",
  pending: "prs.pending",
  failing: "prs.failing",
};

const MARKS: Record<Checks, string> = { passing: "✓", failing: "✗", pending: "…", none: "" };

/** An own pull request's checks by name: "build ✗ · lint ✓ · tests ✓". */
function checkChips(runs: NonNullable<PullRequest["check_runs"]>): HTMLElement {
  const chips = el("div", "box-checks");
  for (const run of runs) chips.append(el("span", `box-check box-check--${run.state}`, `${run.name} ${MARKS[run.state]}`));
  return chips;
}

/** An Atlantis run's: the plan's three numbers and where, what an apply did, or the error. */
function atlantisBox(notice: ViewNotice, kind: GithubNotice["kind"], actions: BoxActions): HTMLElement[] {
  const plan = notice.plan;
  const planned = kind === "plan_ready" || kind === "plan_destroys" || kind === "plan_failed";
  const parts = [head(atlantisIcon(), notice.say, notice.detail, plan && planned ? waited(plan.planned_at) : "")];
  if (plan && (kind === "plan_ready" || kind === "plan_destroys")) {
    const numbers = el("div", "box-plan");
    numbers.append(planCounts(plan), envTags(plan));
    parts.push(numbers);
  } else if (plan && kind === "applied") parts.push(appliedLine(plan));
  else if (plan && (kind === "plan_failed" || kind === "apply_failed")) parts.push(errorLine(sentence(plan)));
  const label = kind === "plan_failed" || kind === "apply_failed" ? "box.seeError" : kind === "applied" ? "box.see" : "box.seePlan";
  parts.push(buttons(button("btn-neutral", t(label), () => actions.plan(notice))));
  return parts;
}

/** A conversation's (#225): its agent, the phrase and where; the button opens it. */
function plainBox(notice: ViewNotice, actions: BoxActions): HTMLElement[] {
  return [
    head(notice.agent ? agentIcon(notice.agent) : el("span", `notice-dot tone-${notice.tone}`), notice.say, notice.detail, ""),
    buttons(button("btn-neutral", t(notice.tone === "red" ? "box.seeError" : "box.see"), () => actions.act(notice))),
  ];
}

/**
 * Several review requests: one deck, its cards' edges showing under it, a
 * line per pull request, the one waiting longest first. A line opens its
 * pull request.
 */
function deck(reviews: ViewNotice[], actions: BoxActions, lit: ReadonlySet<string>): HTMLElement {
  const pulls = new Map<string, PullRequest>();
  for (const notice of reviews) {
    const pull = notice.url ? actions.pull(notice.url) : undefined;
    if (pull) pulls.set(pull.url, pull);
  }
  const asked = (notice: ViewNotice): string => pulls.get(notice.url ?? "")?.requested_at ?? "";
  // Unknown times go last; ISO times sort as text.
  const order = [...reviews].sort((a, b) => Number(!asked(a)) - Number(!asked(b)) || asked(a).localeCompare(asked(b)));
  const node = el("article", `box box-deck tone-blue${reviews.some((n) => lit.has(n.key)) ? " box--lit" : ""}`);
  const rows = el("div", "box-deck-rows");
  for (const notice of order) {
    const pull = pulls.get(notice.url ?? "");
    const row = el("button", "box-deck-row");
    row.type = "button";
    row.title = t("rows.open", `#${notice.github?.number ?? ""} ${pull?.title ?? notice.github?.title ?? ""}`);
    row.append(
      el("span", "box-deck-num", `#${notice.github?.number ?? ""}`),
      el("span", "box-deck-title", pull?.title ?? notice.github?.title ?? ""),
      el("span", "box-deck-who", pull?.requested_by ?? pull?.author ?? ""),
      el("span", "box-deck-ago", waited(pull?.requested_at)),
    );
    row.addEventListener("click", (event) => {
      event.stopPropagation();
      actions.act(notice);
    });
    rows.append(row);
  }
  const newest = order.map(asked).filter(Boolean).at(-1);
  const [first] = order;
  node.append(head(prIcon(), t("box.reviews", reviews.length), "", waited(newest)), rows);
  if (first) node.append(buttons(button("btn-text", `${t("box.reviewFirst")} ›`, () => actions.act(first))));
  return node;
}
