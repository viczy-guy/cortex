/**
 * Notices (#131): one short phrase per thing that happened, in the color of
 * its meaning, read at a glance (#258): who, what happened, where, and what
 * a click does. GitHub's come computed from Rust; the agents' come from
 * their sessions. View helpers only.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { GithubNotice, Plan, PullRequest, SessionView } from "../../shared/ipc";
import { agentIcon, agentName, atlantisIcon, prIcon, sessionKey, type Tone } from "../notch";
import { planSay } from "../atlantis/plans";
import { face } from "../github/faces";
import { listed, words } from "../github/reviews";

export interface ViewNotice {
  key: string;
  tone: Exclude<Tone, "gray">;
  /** Who did what: "Claude Code finished", "Plan ready: 2 to add". */
  say: string;
  /** Where: "cortex #128 · checks", "api". */
  detail: string;
  /** GitHub's: opened on a click. */
  url?: string;
  /** A phrase around a title: only the title gives way when space runs out. */
  around?: { before: string; title: string; after: string };
  /** An Atlantis run: its line opens its pull request's Atlantis card (#173). */
  plan?: Plan;
  /** What its box shows (#255): the agent it is from, its session, or GitHub's notice. */
  agent?: string;
  session?: SessionView;
  github?: GithubNotice;
  /** The same notice made again, in the language shown now (#154). */
  again: () => ViewNotice;
}

const merged = (n: GithubNotice): string => (n.by ? t("notice.merged", n.by, n.number) : t("notice.mergedPr", n.number));

const GITHUB: Record<GithubNotice["kind"], { tone: ViewNotice["tone"]; say: (n: GithubNotice) => string }> = {
  // Atlantis (#161): red when something goes or fails; its own turquoise
  // when it only adds or changes, and when it is applied (#173).
  plan_destroys: { tone: "red", say: (n) => planSay(n.kind, n.plan) },
  plan_failed: { tone: "red", say: (n) => planSay(n.kind, n.plan) },
  apply_failed: { tone: "red", say: (n) => planSay(n.kind, n.plan) },
  plan_ready: { tone: "atlantis", say: (n) => planSay(n.kind, n.plan) },
  applied: { tone: "atlantis", say: (n) => planSay(n.kind, n.plan) },
  failed: { tone: "red", say: (n) => t("box.prFailed", n.number) },
  action: { tone: "red", say: () => t("notice.actionFailed") },
  review: { tone: "blue", say: () => t("notice.review") },
  // The maintainer's words (#135): "Seu PR#000 (titulo breve do PR) - Foi aprovado!"
  // Blue, like a review request: both are about reviews (#141).
  approved: { tone: "blue", say: (n) => `${t("notice.approvedBefore", n.number)}${n.title}${t("notice.approvedAfter")}` },
  // What GitHub's notifications mark (#260), blue as reviews; changes asked
  // wait for you, amber. Who, once their words are read.
  mention: { tone: "blue", say: (n) => (n.by ? t("notice.mention", n.by) : t("notice.mentioned")) },
  comment: { tone: "blue", say: (n) => t("notice.comment", n.by ?? "GitHub") },
  assigned: { tone: "blue", say: (n) => t("notice.assigned", n.number) },
  changes_requested: { tone: "amber", say: (n) => t("notice.changes", n.by ?? "GitHub") },
  // A pull request you approved, merged (#260): calm; amber when its plan was never applied.
  merged: { tone: "blue", say: merged },
  merged_unapplied: { tone: "amber", say: merged },
};

export function githubNotice(notice: GithubNotice): ViewNotice {
  const { tone, say } = GITHUB[notice.kind];
  const view: ViewNotice = { key: `github:${notice.key}`, tone, say: say(notice), detail: notice.detail, url: notice.url, plan: notice.plan, github: notice, again: () => githubNotice(notice) };
  // Rust names a run on several projects without an environment in English.
  const projects = notice.plan && !notice.plan.env ? `${notice.plan.projects} projects` : null;
  if (projects && notice.plan && notice.detail.endsWith(projects)) {
    view.detail = notice.detail.slice(0, -projects.length) + t("notice.projects", notice.plan.projects);
  }
  if (notice.kind === "approved") {
    view.around = { before: t("notice.approvedBefore", notice.number), title: notice.title, after: t("notice.approvedAfter") };
  }
  return view;
}

/** The phrase in bold; around a title, "was approved!" stays in sight. */
function bold(notice: ViewNotice): HTMLElement {
  if (!notice.around) return el("b", undefined, notice.say);
  const { before, title, after } = notice.around;
  const node = el("b", "phrase");
  node.title = notice.say;
  node.append(el("span", undefined, before), el("span", "phrase-title", title), el("span", undefined, after));
  return node;
}

const AGENT_SAYS: Partial<Record<SessionView["state"], "box.finished" | "box.failed" | "box.waits">> = {
  finished: "box.finished",
  error: "box.failed",
  waiting_input: "box.waits",
};

/** A session's notice in its current color: "Claude Code finished · api"; none while gray or on a card (the card speaks). */
export function agentNotice(session: SessionView, tone: Tone): ViewNotice | null {
  const say = AGENT_SAYS[session.state];
  if (!say || tone === "gray") return null;
  const folder = session.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? "";
  return { key: sessionKey(session), tone, say: t(say, agentName(session.key.agent)), detail: folder, agent: session.key.agent, session, again: () => agentNotice(session, tone)! };
}

/** "infra-live #812": where a pull request is. */
export const pullWhere = (pull: PullRequest): string => `${pull.repo.split("/").at(-1) ?? pull.repo} #${pull.number}`;

/** The kinds that join until you look (#258), each with its own; the rest never join. */
const JOINS: Partial<Record<GithubNotice["kind"], string>> = {
  review: "review",
  approved: "approved",
  plan_ready: "plan",
  applied: "applied",
  mention: "mention",
  comment: "comment",
  assigned: "assigned",
  merged: "merged",
};

/** The kind a notice joins others of while you have not looked (#258): calm ones alike; `null`, never. */
export function joinKind(notice: ViewNotice): string | null {
  if (notice.github) return JOINS[notice.github.kind] ?? null;
  // An agent that finished, by its folder; a conversation asked from the island is named by its answer: it never joins.
  return notice.session && notice.tone === "green" ? "done" : null;
}

const ATLANTIS: ReadonlySet<GithubNotice["kind"]> = new Set(["plan_ready", "plan_destroys", "plan_failed", "applied", "apply_failed"]);

/** What a click on the phrase leads to, for each of GitHub's and Atlantis's. */
const ACTS: Record<GithubNotice["kind"], "say.review" | "box.open" | "box.see" | "box.seeError" | "box.seePlan"> = {
  review: "say.review",
  approved: "box.open",
  failed: "box.seeError",
  action: "box.seeError",
  plan_ready: "box.seePlan",
  plan_destroys: "box.seePlan",
  plan_failed: "box.seeError",
  applied: "box.see",
  apply_failed: "box.seeError",
  mention: "box.open",
  comment: "box.open",
  assigned: "box.open",
  changes_requested: "box.open",
  merged: "box.open",
  merged_unapplied: "box.open",
};

const act = (notice: ViewNotice): string => t(notice.github ? ACTS[notice.github.kind] : notice.tone === "red" ? "box.seeError" : "box.see");

/** Who: the agents' icons, GitHub's or Atlantis's, each once. */
function signs(notices: ViewNotice[]): HTMLElement {
  const node = el("span", "say-sign");
  const shown = new Set<string>();
  for (const notice of notices) {
    const atlantis = notice.github !== undefined && ATLANTIS.has(notice.github.kind);
    const who = notice.agent ?? (atlantis ? "atlantis" : "github");
    if (shown.has(who) || shown.size === 3) continue;
    shown.add(who);
    node.append(notice.agent ? agentIcon(notice.agent) : atlantis ? atlantisIcon() : prIcon());
  }
  return node;
}

/** A pull request GitHub sent, by its address; `review`, among the reviews asked. */
export type PullLookup = (url: string, review: boolean) => PullRequest | undefined;

/** What the folded island says (#258): one notice, notices alike that joined, or "4 new notices". */
export interface Phrase {
  notices: ViewNotice[];
  many: boolean;
}

const GROUPS: Record<
  string,
  "box.reviews" | "group.approved" | "group.plans" | "group.applied" | "group.done" | "group.mentions" | "group.comments" | "group.assigned" | "group.merged"
> = {
  review: "box.reviews",
  approved: "group.approved",
  plan: "group.plans",
  applied: "group.applied",
  done: "group.done",
  mention: "group.mentions",
  comment: "group.comments",
  assigned: "group.assigned",
  merged: "group.merged",
};

/**
 * The phrase's line: who · what happened · where · what a click does
 * ("Claude Code finished · api · See ›"); notices alike, counted ("3 PRs
 * wait for your review · #1258, #1257 and #1248 · Review ›"); many, one
 * count per color.
 */
export function sayLine(phrase: Phrase, pull: PullLookup): HTMLElement[] {
  const [first] = phrase.notices;
  if (!first) return [];
  if (phrase.many) return [text(el("b", undefined, t("say.many", phrase.notices.length)), ""), toneCounts(phrase.notices), el("span", "say-act", `${t("box.see")} ›`)];
  const go = el("span", "say-act", `${act(first)} ›`);
  const kind = joinKind(first);
  if (phrase.notices.length > 1 && kind) {
    const where = kind === "done" ? words([...new Set(phrase.notices.map((n) => n.detail).filter(Boolean))]) : listed(phrase.notices.map((n) => n.github?.number ?? 0));
    return [signs(phrase.notices), text(el("b", undefined, t(GROUPS[kind] ?? "group.done", phrase.notices.length)), where), go];
  }
  // A review says who asks, an approval who gave it, a failure which pull
  // request: GitHub's own facts.
  const github = first.github;
  const looked = github && (github.kind === "review" || github.kind === "approved" || github.kind === "failed");
  const found = looked ? pull(github.url, github.kind === "review") : undefined;
  const approver = github?.kind === "approved" ? found?.approved_by?.[0] : undefined;
  const say =
    github?.kind === "review" && found?.requested_by
      ? el("b", undefined, t("box.review", found.requested_by))
      : approver && github
        ? el("b", undefined, t("box.approved", approver, github.number))
        : bold(first);
  const who = person(first, found);
  // An approval names its number already: only the repository.
  const where = found && github?.kind !== "approved" ? pullWhere(found) : first.detail;
  return [who ? photo(who) : signs([first]), text(say, where), go];
}

/** The kinds whose notice names who did it (#90). */
const BY: ReadonlySet<GithubNotice["kind"]> = new Set(["mention", "comment", "changes_requested", "merged", "merged_unapplied"]);

/** The person behind a notice, when one is: who asks, approved, wrote or merged. */
function person(notice: ViewNotice, found: PullRequest | undefined): string | undefined {
  const github = notice.github;
  if (github?.kind === "review") return found?.requested_by;
  if (github?.kind === "approved") return found?.approved_by?.[0];
  return github && BY.has(github.kind) ? github.by : undefined;
}

/** Their photo where the line's icon goes (#90): 14 pt, before the name. */
function photo(login: string): HTMLElement {
  const node = el("span", "say-sign");
  node.append(face(login, "say-face"));
  return node;
}

function text(say: HTMLElement, where: string): HTMLElement {
  const node = el("span", "say-text");
  node.append(say);
  if (where) node.append(el("small", undefined, where));
  return node;
}

const AWAY_COUNTS: [ViewNotice["tone"], "away.red" | "away.amber" | "away.blue" | "away.atlantis" | "away.green"][] = [
  ["red", "away.red"],
  ["amber", "away.amber"],
  ["blue", "away.blue"],
  ["atlantis", "away.atlantis"],
  ["green", "away.green"],
];

/**
 * The pink summary (#157): what came while nobody was looking, one count per
 * color, the most urgent first, and the two ways out.
 */
export function awayLine(notices: ViewNotice[], seeAll: () => void, dismiss: () => void): HTMLElement[] {
  const actions = el("span", "away-buttons");
  actions.append(button("btn-pink", t("away.seeAll"), seeAll), button("btn-neutral", t("away.dismiss"), dismiss));
  return [text(el("b", undefined, t("away.title")), ""), toneCounts(notices), actions];
}

/** One count per color, the most urgent first: "● 2 ● 1". */
function toneCounts(notices: ViewNotice[]): HTMLElement {
  const counts = el("span", "away-counts");
  for (const [tone, meaning] of AWAY_COUNTS) {
    const n = notices.filter((notice) => notice.tone === tone).length;
    if (n === 0) continue;
    const count = el("span", "away-count");
    count.setAttribute("role", "img");
    count.setAttribute("aria-label", t(meaning, n));
    count.title = t(meaning, n);
    count.append(el("span", `notice-dot tone-${tone}`), el("span", undefined, String(n)));
    counts.append(count);
  }
  return counts;
}
