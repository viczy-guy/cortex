/**
 * A box per kind of notice (#255): the same top line on every one (who ·
 * what happened · where · how long ago) and a body of its kind, so its shape
 * tells what it is before it is read. The facts come from Rust; only the
 * drawing is made here.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import type { Checks, GithubNotice, PullRequest, Receipt, SessionView } from "../../shared/ipc";
import { agentIcon, atlantisIcon, mergeIcon, prIcon } from "../notch";
import { mergeLine } from "../atlantis/act";
import { appliedLine } from "../atlantis/plans";
import { readyToMerge } from "../github/cares";
import { replyButton, replyPanel } from "../github/reply";
import { face } from "../github/faces";
import { waited } from "../github/reviews";
import { pullWhere, type ViewNotice } from "./notices";

export interface BoxActions {
  /** A box's button: GitHub's open, and what was only to read goes. */
  act: (notice: ViewNotice) => void;
  /** A pull request GitHub sent, by its address: its size, its checks and who approved it. */
  pull: (url: string, review: boolean) => PullRequest | undefined;
  /** One of the shown accounts' own open pull requests, by its address: only one of those can be ready to merge (#163). */
  mine: (url: string) => PullRequest | undefined;
  /** The account a comment or a mention came to, to reply as (#261); none, no Reply…. */
  replier: (notice: GithubNotice) => string | undefined;
  /** A page on GitHub, the notice staying. */
  open: (url: string) => void;
}

/** A notice's box; `lit`, a click led to it. */
export function noticeBox(notice: ViewNotice, actions: BoxActions, lit = false): HTMLElement {
  const box = el("article", `box tone-${notice.tone}${lit ? " lit" : ""}`);
  box.dataset.key = notice.key;
  box.append(...(notice.session ? agentBox(notice, notice.session, actions) : notice.github ? githubBox(notice, notice.github, actions) : plainBox(notice, actions)));
  return box;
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
export function buttons(top: { title: string }, ...nodes: HTMLElement[]): HTMLElement {
  for (const node of nodes) if (node instanceof HTMLButtonElement && !node.hasAttribute("aria-label")) node.setAttribute("aria-label", `${node.firstChild?.textContent ?? ""} · ${top.title}`);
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
  const top = head(agentIcon(session.key.agent), notice.say, notice.detail, agoMs(session.receipt?.at_ms ?? session.last_event_ms));
  return [top, ...agentDetail(session), buttons(top, button("btn-neutral", t("away.dismiss"), () => actions.act(notice)))];
}

/** What an agent that stopped has to say: what was asked and what it took, its question, or the step it failed at. */
export function agentDetail(session: SessionView): HTMLElement[] {
  if (session.state === "finished" && session.receipt) return [receipt(session.prompt, session.receipt)];
  if (session.state === "waiting_input" && session.notification) return [el("div", "box-ask", session.notification)];
  if (session.state === "error" && session.current) return [errorLine(fromRust(session.current))];
  return [];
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
      // Its place is its row in PRs, with Approve… (#91): this one GitHub did not list.
      return [top, el("p", "box-words", github.title), buttons(top, open("box.open"))];
    }
    case "approved": {
      const by = pull?.approved_by ?? [];
      const say = by[0] ? t("box.approved", by[0], github.number) : t("box.approvedPr", github.number);
      // Your words (#135), whole: in a box there is room for a second line.
      const words = el("div");
      words.append(el("p", "box-words", notice.say));
      if (by.length > 0) words.append(approvers(by));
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
    // Atlantis's have their card (#173): this one Atlantis does not show.
    default: {
      const top = head(atlantisIcon(), notice.say, notice.detail, "");
      return [top, buttons(top, open("box.open"))];
    }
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

/** A pull request's checks, unless its belt tells them (#308), and size, on one line; none when GitHub told neither. */
export function facts(pull: PullRequest): HTMLElement[] {
  const meta = el("div", "box-meta");
  if (pull.checks !== "none" && !pull.robots?.length) meta.append(el("span", `box-state box-state--${pull.checks}`, t(CHECKS[pull.checks])));
  if (pull.files > 0) {
    const sized = el("span", "box-size");
    sized.append(...size(pull.additions, pull.deletions), ` · ${t("box.files", pull.files)}`);
    meta.append(sized);
  }
  return meta.childNodes.length > 0 ? [meta] : [];
}

/** Who approved it, by their photos. */
export function approvers(by: string[]): HTMLElement {
  const line = el("div", "box-by");
  const faces = el("span", "box-faces");
  faces.append(...by.map((login) => face(login, "box-face box-face--small")));
  line.append(faces, t("box.approvedBy", by.join(", ")));
  return line;
}

const CHECKS: Record<Exclude<Checks, "none">, "prs.passing" | "prs.pending" | "prs.failing"> = {
  passing: "prs.passing",
  pending: "prs.pending",
  failing: "prs.failing",
};

const MARKS: Record<Checks, string> = { passing: "✓", failing: "✗", pending: "…", none: "" };

/** An own pull request's checks by name: "build ✗ · lint ✓ · tests ✓". */
export function checkChips(runs: NonNullable<PullRequest["check_runs"]>): HTMLElement {
  const chips = el("div", "box-checks");
  for (const run of runs) chips.append(el("span", `box-check box-check--${run.state}`, `${run.name} ${MARKS[run.state]}`));
  return chips;
}

/** A conversation's (#225): its agent, the phrase and where; the button opens it. */
function plainBox(notice: ViewNotice, actions: BoxActions): HTMLElement[] {
  const top = head(notice.agent ? agentIcon(notice.agent) : el("span", `notice-dot tone-${notice.tone}`), notice.say, notice.detail, "");
  return [top, buttons(top, button("btn-neutral", t(notice.tone === "red" ? "box.seeError" : "box.see"), () => actions.act(notice)))];
}
