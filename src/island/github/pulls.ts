/**
 * PRs (#305): a row per pull request, what asks for your review first, then
 * yours, the ones that ended, then whoever only stands in the list or is
 * hidden (#308). A click opens one in place, with what stands about it, the
 * belt of its robots and its buttons: Approve… and Request changes… (#91) on
 * a review, Reply… on a comment (#261). The facts come from GitHub through
 * Rust.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { GithubNotice, PullRequest } from "../../shared/ipc";
import { keepFocus } from "../history/history";
import { mergeIcon, prIcon, type Tone } from "../notch";
import { approvers, type BoxActions, buttons, facts, noticeBox } from "../notices/boxes";
import type { ViewNotice } from "../notices/notices";
import { moment } from "../tasks/when";
import { analysisBox, analysisOffer, riskChip } from "./analysis";
import { verdictButtons, verdictPanel } from "./approve";
import { applyInFoot, belt, type BeltActions, goingNow, miniBelt } from "./belt";
import { readyToMerge } from "./cares";
import { mergedToday } from "./ended";
import { face } from "./faces";
import type { SummarizedAccount } from "./github";
import { whoMenu } from "./people";
import { type ReviewRow, waited } from "./reviews";

export interface PullActions extends BoxActions, BeltActions {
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
  /** Its ring: only what asks for something has one. */
  tone: Tone;
  fresh?: boolean;
  /** At its start: who it comes from, or the sign of what it is. */
  sign: Element;
  /** On the right: how long it waits, or its state. */
  end: HTMLElement;
  /** Under the title, after the repository. */
  who?: string;
  /** Beside the title: the risk Claude saw (#305). */
  chip?: HTMLElement | null;
  /** Opened in place: what it shows, before what was said of it. */
  body: () => HTMLElement[];
  /** Its buttons, or the question one of them opened. */
  foot: (top: { title: string }, more: HTMLElement[]) => HTMLElement;
  /** Another's: its "⋯" says whether they tell you (#308), and holds Done. */
  others?: true;
}

/** Its state, in words of its own color. */
const says = (tone: Tone | "merged", text: string): HTMLElement => el("span", `pr-says tone-${tone}`, text);

/** Whoever opened it: GitHub writes a robot's login so, and keeps its photo under it. */
const authorFace = (pull: PullRequest): Element => (pull.author ? face(pull.author_bot ? `${pull.author}[bot]` : pull.author, "box-face", pull.author_name ?? pull.author) : prIcon());

function pullRow(row: Row, actions: PullActions): HTMLElement {
  const { pull } = row;
  const name = `${pull.repo}#${pull.number}`;
  const open = actions.shown === pull.url;
  const group = el("article", `pr-group tone-${row.tone}${row.fresh ? " rev-row--new" : ""}${actions.lit(pull.url) ? " lit" : ""}`);
  group.dataset.url = pull.url;
  const head = keepFocus(button("pr-head", "", () => actions.toggle(pull.url)), `pr ${pull.url}`);
  head.className = "pr-head";
  head.title = `${name} ${pull.title}`;
  head.setAttribute("aria-expanded", String(open));
  const words = el("span", "pr-words");
  const title = el("b", undefined, `#${pull.number} ${pull.title}`);
  const sub = el("small");
  if (row.fresh) sub.append(el("span", "rev-new", t("reviews.newTag")));
  const repo = pull.repo.split("/").at(-1) ?? pull.repo;
  sub.append(el("span", "rev-where", row.who ? `${repo} · ${row.who}` : repo));
  words.append(title, sub);
  head.append(row.sign, words);
  // What stands beside the button is part of what it says.
  head.setAttribute("aria-label", [title, ...sub.children, row.chip, row.end].map((part) => part?.textContent).filter(Boolean).join(" · "));
  const mini = open ? null : miniBelt(pull, name, () => actions.toggle(pull.url));
  const top = el("div", "pr-top");
  top.append(head, ...[row.chip, mini].filter((part) => part != null), row.end);
  group.append(top);
  if (open) {
    const said = actions.notices(pull.url).filter((n) => n.github && SAID.has(n.github.kind));
    const who = row.others ? whoMenu(pull, name, doneButton(pull.url, actions), actions.redraw) : null;
    group.append(...row.body(), ...belt(pull, name, actions), ...said.map((n) => noticeBox(n, actions)), row.foot({ title: `${name} ${pull.title}` }, who ? [who.button] : []), ...(who?.panel ? [who.panel] : []));
  }
  return group;
}

/** "Done", only while something of it waits for you. */
function doneButton(url: string, actions: PullActions): HTMLElement[] {
  const done = actions.done(url);
  return done ? [button("btn-neutral", t("needs.done"), done)] : [];
}

const openButton = (url: string, label: "box.open" | "box.seeError", actions: PullActions): HTMLElement => button("btn-neutral", `${t(label)} ↗`, () => actions.open(url));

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
      tone: "gray",
      sign: pull.requested_by ? face(pull.requested_by, "box-face") : authorFace(pull),
      end: el("span", "rev-age", waited(pull.requested_at)),
      who: pull.requested_by ?? pull.author ?? undefined,
      chip: actions.shown === pull.url ? null : riskChip(pull.url),
      body: () => [...facts(pull), ...analysisBox(pull.url, actions.redraw)],
      foot: (top, who) => (login ? verdictPanel(pull, login) : null) ?? buttons(top, ...who, openButton(pull.url, "box.open", actions), ...(login ? verdictButtons(pull, login) : [])),
      others: true,
    }, actions));
  }
  if (more > 0) list.append(el("div", "github-more", t("github.more", more)));
  return list;
}

/** Of whoever only stands in the list, or is hidden (#308): the same row, gray, and the same buttons while your review can go. */
export function quietRows(pulls: PullRequest[], actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows rev-quiet");
  for (const pull of pulls) {
    const login = actions.reviewer(pull.url);
    list.append(pullRow({
      pull,
      // Something said to you on it still tells.
      tone: actions.notices(pull.url).length > 0 ? "blue" : "gray",
      sign: authorFace(pull),
      end: el("span", "rev-age", waited(pull.requested_at)),
      who: pull.author ?? undefined,
      body: () => facts(pull),
      foot: (top, who) => (login ? verdictPanel(pull, login) : null) ?? buttons(top, ...who, openButton(pull.url, "box.open", actions), ...(login ? verdictButtons(pull, login) : [])),
      others: true,
    }, actions));
  }
  return list;
}

/** A pull request of yours in its state's words and color: what asks the most first. */
function ownState(pr: PullRequest): { tone: Tone; say: string } {
  if (pr.checks === "failing") return { tone: "red", say: t("prs.failing") };
  if (pr.review === "changes_requested") return { tone: "amber", say: t("github.changes") };
  if (readyToMerge(pr)) return { tone: "green", say: t("prs.ready") };
  if (pr.review === "approved") return { tone: "blue", say: t("github.approved") };
  if (pr.draft) return { tone: "gray", say: t("github.draft") };
  if (pr.checks === "pending" || goingNow(pr) > 0) return { tone: "gray", say: goingNow(pr) > 0 ? t("prs.going", goingNow(pr)) : t("prs.pending") };
  return { tone: "gray", say: pr.checks === "passing" ? t("prs.passing") : "" };
}

/** Yours, open (#255): each with its state in its color. */
export function ownRows(accounts: SummarizedAccount[], actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows");
  let more = 0;
  for (const { login, summary } of accounts) {
    for (const pull of summary.mine) {
      const { tone, say } = ownState(pull);
      list.append(pullRow({
        pull,
        tone: tone === "red" || tone === "amber" ? tone : "gray",
        sign: prIcon(),
        end: says(tone, say),
        who: accounts.length > 1 ? login : undefined,
        body: () => [
          ...facts(pull),
          ...(pull.approved_by?.length ? [approvers(pull.approved_by)] : []),
        ],
        foot: (top) => buttons(top, openButton(pull.url, pull.checks === "failing" ? "box.seeError" : "box.open", actions), ...doneButton(pull.url, actions), ...applyInFoot(pull, actions)),
      }, actions));
    }
    more += Math.max(0, summary.mine_total - summary.mine.length);
  }
  if (list.childElementCount === 0) list.append(el("p", "tab-none", t("github.nothing")));
  if (more > 0) list.append(el("div", "github-more", t("github.more", more)));
  return list;
}

/** When it merged: the hour today, how long ago before. */
function mergedWords(pull: PullRequest, now: number): string {
  if (!pull.merged_at) return t("prs.merged");
  return mergedToday(pull, now) ? t("prs.mergedAt", moment(Date.parse(pull.merged_at)).slice(11)) : t("prs.mergedAgo", waited(pull.merged_at, now));
}

/** The ones that merged lately, in GitHub's purple. */
export function endedRows(pulls: PullRequest[], ofOthers: (pull: PullRequest) => boolean, actions: PullActions): HTMLElement {
  const list = el("div", "rev-rows");
  const now = Date.now();
  for (const pull of pulls) {
    const sign = mergeIcon();
    sign.classList.add("pr-merged");
    list.append(pullRow({
      pull,
      tone: "gray",
      sign,
      end: says("merged", mergedWords(pull, now)),
      who: pull.author ?? undefined,
      body: () => facts(pull),
      foot: (top, who) => buttons(top, ...who, openButton(pull.url, "box.open", actions), ...(ofOthers(pull) ? [] : doneButton(pull.url, actions))),
      others: ofOthers(pull) || undefined,
    }, actions));
  }
  return list;
}
