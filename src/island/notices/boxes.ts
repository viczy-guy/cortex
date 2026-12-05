/**
 * A box per kind of notice (#255): the same top line on every one (who ·
 * what happened · where · how long ago) and a body of its kind, so its shape
 * tells what it is before it is read. Review requests stack in one deck
 * (#179). The facts come from Rust; only the drawing is made here.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import type { Checks, GithubNotice, PullRequest, Receipt, SessionView } from "../../shared/ipc";
import { agentIcon, atlantisIcon, mergeIcon, prIcon } from "../notch";
import { atlantisBelow, atlantisKit, atlantisLine, mergeLine } from "../atlantis/act";
import { appliedLine, envTags, planChips, planCounts, sentence } from "../atlantis/plans";
import { rowOpen, toggleRow, verdictButtons, verdictPanel } from "../github/approve";
import { readyToMerge } from "../github/cares";
import { replyButton, replyPanel } from "../github/reply";
import { face } from "../github/faces";
import { isReview, longestFirst, waited } from "../github/reviews";
import { pullWhere, type ViewNotice } from "./notices";

export interface BoxActions {
  /** A box's button: that notice goes, and GitHub's open (the click on its line, before #255). */
  act: (notice: ViewNotice) => void;
  clearAll: () => void;
  /** An Atlantis box's button: its pull request's card (#173). */
  plan: (notice: ViewNotice) => void;
  /** A pull request GitHub sent, by its address: its size, its checks and who approved it. */
  pull: (url: string, review: boolean) => PullRequest | undefined;
  /** One of the shown accounts' own open pull requests, by its address: only one of those can be ready to merge (#163). */
  mine: (url: string) => PullRequest | undefined;
  /** The account a review request asks, to approve as (#91); none, no buttons. */
  reviewer: (url: string) => string | undefined;
  /** The account a comment or a mention came to, to reply as (#261); none, no Reply…. */
  replier: (notice: GithubNotice) => string | undefined;
  /** A page on GitHub, the notice staying. */
  open: (url: string) => void;
  /** Draw the island again: something in a box opened or closed (#163). */
  redraw: () => void;
  /** The account a comment to Atlantis goes as (#163); none, no Run plan nor Apply…. */
  writer: (url: string) => string | null;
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
  // The whole phrase where it is cut, and the name its buttons carry.
  line.title = where ? `${say} · ${where}` : say;
  return line;
}

/** A box's buttons, each named with its top line: several boxes have one alike, a screen reader still tells which. Its words only, not an arrow it shows. */
function buttons(top: { title: string }, ...nodes: HTMLElement[]): HTMLElement {
  for (const node of nodes) if (node instanceof HTMLButtonElement) node.setAttribute("aria-label", `${node.firstChild?.textContent ?? ""} · ${top.title}`);
  const row = el("div", "box-buttons");
  row.append(...nodes);
  return row;
}

const agoMs = (ms: number): string => waited(new Date(ms).toISOString());

/**
 * An agent's: what was asked and what changed, the question it waits on, or
 * the step it failed at. Ferlo cannot bring its terminal forward, so its
 * button only lets the notice go.
 */
function agentBox(notice: ViewNotice, session: SessionView, actions: BoxActions): HTMLElement[] {
  const agent = session.key.agent;
  const done = session.state === "finished" ? session.receipt : null;
  const top = head(agentIcon(agent), notice.say, notice.detail, agoMs(done?.at_ms ?? session.last_event_ms));
  const parts = [top];
  if (done) parts.push(receipt(session.prompt, done));
  else if (session.state === "waiting_input" && session.notification) parts.push(el("div", "box-ask", session.notification));
  else if (session.state === "error" && session.current) parts.push(errorLine(fromRust(session.current)));
  parts.push(buttons(top, button("btn-neutral", t("away.dismiss"), () => actions.act(notice))));
  return parts;
}

/** What was asked, in quotes, and what it took: "4 min · 3 files · +40 −12". */
function receipt(prompt: string | null, done: Receipt): HTMLElement {
  const node = el("div", "box-receipt");
  if (prompt) node.append(el("q", undefined, prompt));
  const stats = el("div", "box-stats", t("box.took", Math.floor(done.took_ms / 60_000)));
  if (done.files > 0) stats.append(` · ${t("box.files", done.files)} · `, ...size(done.added, done.removed));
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
  const pull = actions.pull(github.url, github.kind === "review");
  const open = (label: "box.open" | "box.seeError"): HTMLElement => button("btn-neutral", t(label), () => actions.act(notice));
  switch (github.kind) {
    case "review": {
      // Only who asked asks; GitHub may not say who (a team's request).
      const say = pull?.requested_by ? t("box.review", pull.requested_by) : notice.say;
      const top = head(prIcon(), say, pull ? pullWhere(pull) : notice.detail, waited(pull?.requested_at));
      return [top, ...reviewBody(notice, github, pull, actions, top)];
    }
    case "approved": {
      const by = pull?.approved_by ?? [];
      const say = by[0] ? t("box.approved", by[0], github.number) : t("box.approvedPr", github.number);
      // Your words (#135), whole: in a box there is room for a second line.
      const words = el("div");
      words.append(el("p", "box-words", notice.say));
      if (by.length > 0) {
        const line = el("div", "box-by");
        const faces = el("span", "box-faces");
        faces.append(...by.map((login) => face(login, "box-face box-face--small")));
        line.append(faces, t("box.approvedBy", by.join(", ")));
        words.append(line);
      }
      const cel = el("div", "box-cel");
      cel.append(el("span", "box-disc", "✓"), words);
      const top = head(prIcon(), say, notice.detail, waited(pull?.approved_at));
      // Green and applied too: only the merge is left, on GitHub (#163).
      const mine = actions.mine(github.url);
      if (mine && readyToMerge(mine)) return [top, cel, mergeLine(pullWhere(mine), () => actions.act(notice))];
      return [top, cel, buttons(top, open("box.open"))];
    }
    case "failed": {
      const top = head(prIcon(), notice.say, pull ? pullWhere(pull) : notice.detail, "");
      const parts = [top];
      if (pull?.check_runs) parts.push(checkChips(pull.check_runs));
      return [...parts, buttons(top, open("box.seeError"))];
    }
    case "action": {
      const top = head(prIcon(), notice.say, notice.detail, "");
      return [top, buttons(top, open("box.seeError"))];
    }
    // What GitHub's notifications mark, and changes asked (#260): who, and their words.
    case "mention":
    case "comment":
    case "changes_requested":
    case "assigned": {
      const top = head(prIcon(), notice.say, notice.detail, waited(github.at));
      const parts = [top];
      if (github.file && github.line) {
        const where = el("div", "box-loc", t("box.onLine", github.line));
        where.append(el("code", undefined, github.file));
        parts.push(where);
      }
      if (github.quote) parts.push(bubble(github.by, github.quote));
      // Reply… (#261): its field, or what came of it, in place of the buttons.
      const login = github.reply ? (notice.replier ?? actions.replier(github)) : undefined;
      const panel = login ? replyPanel(github, login, actions.open, () => actions.act(notice)) : null;
      if (panel) return [...parts, panel];
      return [...parts, buttons(top, open("box.open"), ...(login ? [replyButton(github, login)] : []))];
    }
    // A pull request you approved, merged: what went in, and whether Atlantis applied it.
    case "merged":
    case "merged_unapplied": {
      const merged = actions.pull(github.url, false);
      const top = head(prIcon(), notice.say, notice.detail, waited(github.at));
      if (github.by) top.append(face(github.by, "box-face box-face--small"));
      const what = el("div");
      what.append(el("p", "box-words", merged?.title ?? github.title));
      const into = el("div", "box-by", merged?.base ? t("box.mergedInto", merged.base) : t("box.merged"));
      if (merged) into.append(" · ", ...size(merged.additions, merged.deletions));
      what.append(into);
      if (github.kind === "merged" && notice.plan?.stage === "applied") what.append(appliedLine(notice.plan));
      const disc = el("span", "box-disc box-disc--merge");
      disc.append(mergeIcon());
      const cel = el("div", "box-cel");
      cel.append(disc, what);
      const parts = [top, cel];
      if (github.kind === "merged_unapplied") parts.push(el("p", "box-warn", t("box.unapplied")));
      return [...parts, buttons(top, open("box.open"))];
    }
    default:
      return atlantisBox(notice, github.kind, actions);
  }
}

/** Someone's words in a balloon, by their photo (#90). */
function bubble(by: string | undefined, words: string): HTMLElement {
  const node = el("div", "box-said");
  if (by) {
    node.append(face(by, "box-face"));
  }
  const balloon = el("div", "box-quote");
  balloon.append(el("q", undefined, words));
  node.append(balloon);
  return node;
}

/** A review request's ticket, then its buttons, or its question once Approve… or Request changes… was clicked (#91). */
function reviewBody(notice: ViewNotice, github: GithubNotice, pull: PullRequest | undefined, actions: BoxActions, top: { title: string }): HTMLElement[] {
  const login = actions.reviewer(github.url);
  const panel = pull && login ? verdictPanel(pull, login) : null;
  // What its Atlantis line opened (#163): what was asked, the Resumo, the explanation, Apply…'s question.
  const below = atlantisBelow(github.url, pull?.plan ?? notice.plan ?? null, pull ? pullWhere(pull) : notice.detail, actions);
  if (panel) return [ticket(github, pull, notice, actions), ...below, panel];
  // Its Atlantis plan has its card (#173), as the chips on its line had.
  const plan = notice.plan ? [button("btn-neutral", t("box.seePlan"), () => actions.plan(notice))] : [];
  const open = button("btn-neutral", t("box.open"), () => actions.act(notice));
  return [ticket(github, pull, notice, actions), ...below, buttons(top, ...plan, open, ...(pull && login ? verdictButtons(pull, login) : []))];
}

/** A review request: who asks, the title, its checks and its size, as a ticket; its Atlantis line under them (#163). */
function ticket(github: GithubNotice, pull: PullRequest | undefined, notice: ViewNotice, actions: BoxActions): HTMLElement {
  const node = el("div", "box-ticket");
  const who = pull?.requested_by ?? pull?.author;
  const stub = el("span", "box-stub");
  if (who) {
    stub.append(face(who, "box-face"));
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
  if (meta.childNodes.length > 0) body.append(meta);
  const line = atlantisLine(github.url, pull?.plan ?? notice.plan ?? null, pull ? pullWhere(pull) : notice.detail, actions);
  if (line) body.append(line);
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

/**
 * An Atlantis run's: the plan's three numbers and where, what an apply did,
 * or the error; then the Resumo and what was opened, and its buttons (#163):
 * Open PR, More (Explain, Full plan), or Full plan when it failed.
 */
function atlantisBox(notice: ViewNotice, kind: GithubNotice["kind"], actions: BoxActions): HTMLElement[] {
  const plan = notice.plan;
  // An apply Atlantis refused keeps its plan (#163): its numbers, and why under them.
  const refused = kind === "apply_failed" && Boolean(plan?.refused);
  const planned = kind === "plan_ready" || kind === "plan_destroys" || kind === "plan_failed" || refused;
  const top = head(atlantisIcon(), notice.say, notice.detail, plan && planned ? waited(plan.planned_at) : "");
  const parts = [top];
  if (plan && (kind === "plan_ready" || kind === "plan_destroys" || refused)) {
    const numbers = el("div", "box-plan");
    numbers.append(planCounts(plan), envTags(plan));
    parts.push(numbers);
  } else if (plan && kind === "applied") parts.push(appliedLine(plan));
  else if (plan && (kind === "plan_failed" || kind === "apply_failed")) parts.push(errorLine(sentence(plan)));
  const url = notice.url ?? "";
  // Without its plan or its address, the card in the Atlantis tab, as before.
  const label = kind === "plan_failed" || kind === "apply_failed" ? "box.seeError" : kind === "applied" ? "box.see" : "box.seePlan";
  if (!plan || !url) return [...parts, buttons(top, button("btn-neutral", t(label), () => actions.plan(notice)))];
  // One of yours applied, approved and green: only the merge is left, on GitHub.
  const mine = kind === "applied" ? actions.mine(url) : undefined;
  const ready = mine !== undefined && readyToMerge(mine);
  if (ready) parts.push(mergeLine(pullWhere(mine), () => actions.act(notice)));
  const kit = atlantisKit(url, plan, notice.detail, ready ? null : () => actions.act(notice), () => actions.plan(notice), actions);
  parts.push(...kit.above, buttons(top, ...kit.buttons));
  if (kit.below.length > 0) parts.push(buttons(top, ...kit.below));
  return parts;
}

/** A conversation's (#225): its agent, the phrase and where; the button opens it. */
function plainBox(notice: ViewNotice, actions: BoxActions): HTMLElement[] {
  const top = head(notice.agent ? agentIcon(notice.agent) : el("span", `notice-dot tone-${notice.tone}`), notice.say, notice.detail, "");
  return [top, buttons(top, button("btn-neutral", t(notice.tone === "red" ? "box.seeError" : "box.see"), () => actions.act(notice)))];
}

/**
 * Several review requests: one deck, its cards' edges showing under it, a
 * line per pull request, the one waiting longest first. A line opens its
 * box in place, with Approve… (#91); one with an Atlantis plan shows its
 * numbers, and its box the plan's button (#173).
 */
function deck(reviews: ViewNotice[], actions: BoxActions, lit: ReadonlySet<string>): HTMLElement {
  const pulls = new Map<string, PullRequest>();
  for (const notice of reviews) {
    const pull = notice.url ? actions.pull(notice.url, true) : undefined;
    if (pull) pulls.set(pull.url, pull);
  }
  const asked = (notice: ViewNotice): string | undefined => pulls.get(notice.url ?? "")?.requested_at;
  const order = [...reviews].sort((a, b) => longestFirst(asked(a), asked(b)));
  const node = el("article", `box box-deck tone-blue${reviews.some((n) => lit.has(n.key)) ? " box--lit" : ""}`);
  const rows = el("div", "box-deck-rows");
  const named = (notice: ViewNotice): string => `#${notice.github?.number ?? ""} ${pulls.get(notice.url ?? "")?.title ?? notice.github?.title ?? ""}`;
  for (const notice of order) {
    const pull = pulls.get(notice.url ?? "");
    // The one whose phrase was on screen: the island scrolls to it.
    const row = el("button", `box-deck-row${lit.has(notice.key) ? " box-deck-row--lit" : ""}`);
    row.type = "button";
    const opened = notice.github !== undefined && rowOpen(notice.github.url);
    row.title = t("rows.openHere", named(notice));
    row.setAttribute("aria-expanded", String(opened));
    const title = el("span", "box-deck-title");
    title.append(el("span", "box-deck-text", pull?.title ?? notice.github?.title ?? ""));
    if (notice.plan) title.append(planChips(notice.plan));
    row.append(
      el("span", "box-deck-num", `#${notice.github?.number ?? ""}`),
      title,
      el("span", "box-deck-who", pull?.requested_by ?? pull?.author ?? ""),
      el("span", "box-deck-ago", waited(pull?.requested_at)),
    );
    row.addEventListener("click", (event) => {
      event.stopPropagation();
      if (notice.github) toggleRow(notice.github.url);
    });
    rows.append(row);
    if (opened && notice.github) {
      const inner = el("div", "box-deck-open");
      inner.append(...reviewBody(notice, notice.github, pull, actions, row));
      rows.append(inner);
    }
  }
  const newest = order.map(asked).filter(Boolean).at(-1);
  const [first] = order;
  const top = head(prIcon(), t("box.reviews", reviews.length), "", waited(newest));
  node.append(top, rows);
  if (first) {
    const go = button("btn-text", `${t("box.reviewFirst")} ›`, () => actions.act(first));
    const row = buttons(top, go);
    go.setAttribute("aria-label", `${t("box.reviewFirst")} · ${named(first)}`);
    node.append(row);
  }
  return node;
}
