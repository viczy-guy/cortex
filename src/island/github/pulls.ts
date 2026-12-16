/**
 * PRs (#305): a row per pull request, what asks for your review first, then
 * yours, then the ones that ended. A click opens one in place, with what
 * stands about it and its buttons: Approve… and Request changes… (#91) on a
 * review, Reply… on a comment (#261). The facts come from GitHub through Rust.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { GithubNotice, PullRequest } from "../../shared/ipc";
import { type AtlantisActions, atlantisBelow, atlantisLine, mergeLine } from "../atlantis/act";
import { keepFocus } from "../history/history";
import type { Tone } from "../notch";
import { approvers, type BoxActions, buttons, checkChips, facts, noticeBox } from "../notices/boxes";
import type { ViewNotice } from "../notices/notices";
import { analysisBox, analysisOffer, riskChip } from "./analysis";
import { verdictButtons, verdictPanel } from "./approve";
import { readyToMerge } from "./cares";
import type { SummarizedAccount } from "./github";
import { type ReviewRow, waited } from "./reviews";

export interface PullActions extends BoxActions, AtlantisActions {
  /** The account a review request asks, to approve as (#91); none, no buttons. */
  reviewer: (url: string) => string | undefined;
  /** The one open in place, by its address. */
  shown: string | null;
  toggle: (url: string) => void;
  /** What stands about one, the most urgent first. */
  notices: (url: string) => ViewNotice[];
  /** Marks all of it done; none, nothing of it waits for you. */
  done: (url: string) => (() => void) | null;
  /** A click led to it: it lights up once. */
  lit: (url: string) => boolean;
}

/** What people said of it, and changes asked: each in its own box. The rest its row already says. */
const SAID: ReadonlySet<GithubNotice["kind"]> = new Set(["mention", "comment", "assigned", "changes_requested"]);

interface Row {
  pull: PullRequest;
  tone: Tone;
  fresh?: boolean;
  /** On the right: how long it waits, or its state. */
  end: HTMLElement;
  /** Under the title, after the repository. */
  who?: string;
  /** And after them: the risk Claude saw (#305). */
  chip?: HTMLElement | null;
  /** Opened in place: what it shows, before what was said of it. */
  body: () => HTMLElement[];
  /** Its buttons, or the question one of them opened. */
  foot: (top: { title: string }) => HTMLElement;
  after?: HTMLElement[];
}

function pullRow(row: Row, actions: PullActions): HTMLElement {
  const { pull } = row;
  const name = `${pull.repo}#${pull.number}`;
  const open = actions.shown === pull.url;
  const group = el("article", `pr-group tone-${row.tone}${row.fresh ? " rev-row--new" : ""}${actions.lit(pull.url) ? " lit" : ""}`);
  group.dataset.url = pull.url;
  const head = keepFocus(button("rev-row", "", () => actions.toggle(pull.url)), `pr ${pull.url}`);
  head.className = "rev-row";
  head.title = `${name} ${pull.title}`;
  head.setAttribute("aria-expanded", String(open));
  const sub = el("span", "rev-sub");
  if (row.fresh) sub.append(el("span", "rev-new", t("reviews.newTag")));
  sub.append(el("span", "rev-where", row.who ? `${pull.repo} · ${row.who}` : pull.repo));
  if (row.chip) sub.append(row.chip);
  head.append(el("span", "rev-num", `#${pull.number}`), el("span", "rev-title", pull.title), row.end, sub);
  const line = atlantisLine(pull.url, pull.plan, name, actions);
  group.append(head, ...(line ? [line, ...atlantisBelow(pull.url, pull.plan, name, actions)] : []), ...(row.after ?? []));
  if (open) {
    const said = actions.notices(pull.url).filter((n) => n.github && SAID.has(n.github.kind));
    group.append(...row.body(), ...said.map((n) => noticeBox(n, actions)), row.foot({ title: `${name} ${pull.title}` }));
  }
  return group;
}

/** "Done", beside what opens it on GitHub; only while something of it waits for you. */
function ways(url: string, open: "box.open" | "box.seeError", actions: PullActions): HTMLElement[] {
  const done = actions.done(url);
  return [button("btn-neutral", `${t(open)} ↗`, () => actions.open(url)), ...(done ? [button("btn-neutral", t("needs.done"), done)] : [])];
}

/** The reviews asked of you, the new ones first (#179). */
export function reviewRows(rows: ReviewRow[], more: number, actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows");
  if (rows.length === 0) list.append(el("p", "tab-none", t("reviews.empty")));
  else list.append(...analysisOffer());
  for (const { pull, fresh } of rows) {
    const login = actions.reviewer(pull.url);
    list.append(pullRow({
      pull,
      fresh,
      tone: fresh ? "gray" : "blue",
      end: el("span", "rev-age", waited(pull.requested_at)),
      who: pull.requested_by ?? pull.author ?? undefined,
      chip: actions.shown === pull.url ? null : riskChip(pull.url),
      body: () => [...facts(pull), ...analysisBox(pull.url, actions.redraw)],
      foot: (top) => (login ? verdictPanel(pull, login) : null) ?? buttons(top, ...ways(pull.url, "box.open", actions), ...(login ? verdictButtons(pull, login) : [])),
    }, actions));
  }
  if (more > 0) list.append(el("div", "github-more", t("github.more", more)));
  return list;
}

/** A pull request of yours in its state's words and color: what asks the most first. */
function ownState(pr: PullRequest): { tone: Tone; say: string } {
  if (pr.checks === "failing") return { tone: "red", say: t("prs.failing") };
  if (pr.review === "changes_requested") return { tone: "amber", say: t("github.changes") };
  if (pr.review === "approved") return { tone: "blue", say: t("github.approved") };
  if (pr.draft) return { tone: "gray", say: t("github.draft") };
  if (pr.checks === "pending") return { tone: "gray", say: t("prs.pending") };
  return { tone: "gray", say: pr.checks === "passing" ? t("prs.passing") : "" };
}

/** Yours, open (#255): each in its state's color, "Ready to merge" under the ones that are (#163). */
export function ownRows(accounts: SummarizedAccount[], actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows");
  let more = 0;
  for (const { login, summary } of accounts) {
    for (const pull of summary.mine) {
      const { tone, say } = ownState(pull);
      list.append(pullRow({
        pull,
        tone,
        end: el("span", say ? `pr-chip tone-${tone}` : "", say),
        who: accounts.length > 1 ? login : undefined,
        body: () => [
          ...facts(pull),
          ...(pull.checks !== "passing" && pull.check_runs ? [checkChips(pull.check_runs)] : []),
          ...(pull.approved_by?.length ? [approvers(pull.approved_by)] : []),
        ],
        foot: (top) => buttons(top, ...ways(pull.url, pull.checks === "failing" ? "box.seeError" : "box.open", actions)),
        after: readyToMerge(pull) ? [mergeLine(`${pull.repo}#${pull.number}`, () => actions.open(pull.url))] : [],
      }, actions));
    }
    more += Math.max(0, summary.mine_total - summary.mine.length);
  }
  if (list.childElementCount === 0) list.append(el("p", "tab-none", t("github.nothing")));
  if (more > 0) list.append(el("div", "github-more", t("github.more", more)));
  return list;
}

/** The ones that ended lately. */
export function endedRows(pulls: PullRequest[], actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows");
  for (const pull of pulls) {
    list.append(pullRow({
      pull,
      tone: "gray",
      end: el("span", "pr-chip tone-gray", t("prs.merged")),
      who: pull.author ?? undefined,
      body: () => facts(pull),
      foot: (top) => buttons(top, ...ways(pull.url, "box.open", actions)),
    }, actions));
  }
  return list;
}
