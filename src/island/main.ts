/**
 * The island. Dumb by design: it draws the latest snapshot from Rust and
 * forwards clicks back. The only state kept here is view state (which tab
 * is open, which options are ticked, where the first steps are).
 */

import { listen } from "@tauri-apps/api/event";

import { button, el } from "../shared/dom";
import {
  api,
  AWAY_EVENT,
  REPLY_EVENT,
  type ReplyTurn,
  HOOKS_EVENT,
  GAZE_EVENT,
  type Gaze,
  GITHUB_EVENT,
  GITHUB_PHOTOS_EVENT,
  type GithubNotice,
  githubShown,
  type GithubStatus,
  HOVER_EVENT,
  type HooksStatus,
  ISLAND_CUTOUT_EVENT,
  type IslandCutout,
  ISLAND_PREFS_EVENT,
  ISLAND_SHOW_EVENT,
  ISLAND_TABS,
  type IslandPosition,
  type IslandPrefs,
  type IslandTab,
  MASCOT_SIZE,
  type MascotSize,
  NOTICE_SWITCH,
  type NoticeSwitch,
  OPENING_CLOSED_EVENT,
  OUTSIDE_CLICK_EVENT,
  type PendingApproval,
  type Plan,
  type PullRequest,
  REQUEST_DONE_EVENT,
  REQUEST_REVIEW_EVENT,
  REQUEST_UNANSWERED_EVENT,
  type RequestRecord,
  REQUESTS_EVENT,
  type RequestsView,
  type SessionView,
  type Snapshot,
  STATE_EVENT,
  UPDATE_ASK_EVENT,
  UPDATES_EVENT,
  type UpdateStatus,
  type Watched,
} from "../shared/ipc";
import type { Mascot } from "../shared/mascots";
import { fromRust, language, setLanguage, t } from "../shared/i18n";
import { applyLook } from "../shared/look";
import { hears, playSound, setSoundPrefs } from "../shared/sounds";
import { atlantisCard, atlantisSign, running, tick } from "./atlantis/atlantis";
import { askBox, askComposing, askDrawn, askLayout, asking as askOpen, askPicking, closeAsk, closeFan, type FanPick, fanNode, fanOpen, holdKeys, openAsk, openFan, retryInBox, setAskHooks, setAskLayout } from "./box/ask";
import { agentRow, approvalCard, armCard, cardKey, cardsOutOfSight, pruneSelections, questionCard, savedNote, stateLabel } from "./cards/cards";
import { keepReviews, setReviewHooks } from "./github/approve";
import { heldReplies, keepReplies, letGo, replyTurn, setReplyHooks } from "./github/reply";
import { photoKey, setPhotos } from "./github/faces";
import { ownRows, ownTone, shownAccounts } from "./github/github";
import { agentIcon, agentKnown, agentTag, byUrgency, prIcon, rank, sessionKey, sessionTone, type Tone, topTone } from "./notch";
import { greet, livelyMascot, onGaze, poke, react, setBusy, setLively, setReading, stir } from "./mascot/lively";
import { litColors, litNow, readingNow, refreshSigns, setWorkHooks, setWorkingLook, signsKey, workingLook, workNodes } from "./working";
import { helperRows } from "./helpers/helpers";
import { noticeBoxes } from "./notices/boxes";
import { closeHistory, historyDrawn, historyItems, historyOpen, staleHistory } from "./history/history";
import { replyEscape } from "./history/reply";
import { allEscape, allItems, agentsView, isListed, openListed, openWaiting, showNow, staleAll, viewSwitch } from "./history/list";
import { fieldComposing, fieldsDrawn, setFieldHooks } from "./notices/field";
import { agentNotice, awayLine, facedBy, githubNotice, joinKind, type Phrase, sayLine, type ViewNotice } from "./notices/notices";
import { arrive, type Arrivals, covered, drawn, EMPTY, ends, members, next as moveOn } from "./notices/arrivals";
import { type Onboarding, type Steps, stepsDone } from "./steps/count";
import { stepsBox } from "./steps/steps";
import { isReview, reviewOrder, type ReviewRow, reviewRows, waited } from "./github/reviews";
import { chatOf, doneNotice, failureText, pendingRecords, pendingRow, requestById, requestsView, reviewNotice, runningChats, setRequestsView, unansweredNotice } from "./conversations/conversations";
import { terminalState } from "./box/terminal";
import { updatePill, updateQuestion } from "./updates/updates";
import { cornerMoves } from "./fit/fit";
import { fullOrder, keyedTab, openingView, placed, TAB_PANEL, tabDragging, tabEmpty, tabId, type TabInfo, tabStrip, type TabView } from "./tabs/tabs";

/** The open island as it comes: `OPEN_SIZE` in cortex-core's placement. */
const OPEN_SIZE: [number, number] = [460, 440];
/** With the box open (#263), it may take this much more: the list stays in sight under it; and a conversation's reply, its history above it. */
const TALL_EXTRA = 160;
/** `MAX_OPEN` in cortex-core's placement: the grip drags it this large at most, the screen first. */
const MAX_OPEN = 1600;
/** The open island's size, as its grip left it (#221) or as it comes. */
let openSize: [number, number] = OPEN_SIZE;
/** How long the island takes to open or fold: the `--island` time in tokens.css (#244). */
const MORPH_MS = 360;
/** Agent tags shown side by side; the rest becomes a counter. */
const MAX_TAGS = 4;
/** How long the pointer must be gone before an idle island folds. */
const HIDE_DELAY_MS = 700;

const root = document.getElementById("island")!;

let snapshot: Snapshot = { sessions: [], approvals: [] };
let github: GithubStatus | null = null;
let updates: UpdateStatus | null = null;
let updatesError: string | null = null;
let mascot: Mascot = "eyes";
let mascotSize: MascotSize = "small";
let position: IslandPosition = "top";
/** It can be dragged along its edge (#184); Rust says where. */
let draggable = true;
let cutout: IslandCutout | null = null;
let soundReady = false;
/** `null` until Rust answers. */
let hooksInstalled: boolean | null = null;
/** A new install's first steps (#264): in the Notices tab until "Later", or all done. */
let steps = false;
/** A new install, told by Rust: the first steps open once the opening goes and somebody looks. */
let stepsOwed = false;
/** The island opened itself (the first steps, #264; the update's question asked from Settings, #265): once they close, it lets go. */
let pinnedByItself = false;
/** The question before updating over the island's conversations (#265), on top of Notices until answered or the island folds. */
let updateAsk = false;
/** All done: the box goes a moment after "All set". */
let stepsTimer: number | undefined;
const STEPS_DONE_MS = 2200;
/** The first steps' Claude Code row: its review, done or failed. */
let onboarding: Onboarding = { phase: "closed" };
/** The pointer is over the island (or left it less than `HIDE_DELAY_MS` ago). */
let hovered = false;
let hideTimer: number | undefined;
/** Cards folded away by a click outside the island; a new card opens it again. */
let dismissed = new Set<string>();
/** What the folded island shows, or `null` while unfolded. */
let folded: string | null = null;
/** Each session's last event when the user last clicked it, or the island. */
const seen = new Map<string, number>();
/** Cards already rung for: a new card rings even when its session was amber already. */
const rungCards = new Set<string>();
/** Green (finished) or red (failed) sessions nobody clicked yet, kept after the session is gone. */
const unseen = new Map<string, ViewNotice>();
/** GitHub notices clicked away; forgotten once the notice goes, so its return is news. */
const seenNotices = new Set<string>();
/** Each account's GitHub notices already there; an account's first answer is not news. */
const knownNotices = new Map<string, Set<string>>();
/** The notices each account's last answer had turned off (#260): turned back on, what stood is not news. */
const offBefore = new Map<string, readonly NoticeSwitch[]>();
/** GitHub's notices of the shown accounts, worked out once per render. */
let githubNow: ViewNotice[] = [];
/** Each session's state, to speak on a change that has a phrase. */
const previousStates = new Map<string, SessionView["state"]>();
/**
 * What the folded island says (#131): the phrase on screen, those waiting
 * their turn, and the groups of notices alike still open (#258).
 */
let arrivals: Arrivals = EMPTY;
/** Ends the phrase on screen: set while one is drawn. */
let sayTimer: number | undefined;
/** The notices that came since you last looked (#258): the number in the mascot's corner. */
const unlooked = new Set<string>();
/** Notices alike join until you look (#258): Settings → Notices & sounds. */
let joinNotices = true;
let tone: Tone = "gray";
/** The color rose, or a phrase came: the next mascot drawn reacts to it, once; `good`, it hops. */
let bounce: { tone: Exclude<Tone, "gray"> | "pink"; good?: boolean } | null = null;
/**
 * Nobody is looking (#157): the screen is locked, the mouse and the keyboard
 * rested ten minutes, or the computer slept. Nothing rings or speaks then.
 */
let away = false;
/** What came while nobody was looking, or while Cortex was closed. */
const kept = new Map<string, ViewNotice>();
/** The pink summary of what was kept, until See all or Dismiss (#157). */
const awaySummary = new Map<string, ViewNotice>();
/** Requests asked from the island that ended or waited (#86): standing until clicked. */
const requestNotices = new Map<string, ViewNotice>();
/** Requests that failed before their agent started a conversation, whole as they ended (#263): the view shortens older ones, or no longer has them. */
const failedAlone = new Map<string, RequestRecord>();
/** The ones that just came: spoken once, as a session's change of state is. */
const requestSpoken: ViewNotice[] = [];
/** The summary's notices as they stand, worked out once per render. */
let summaryNow: ViewNotice[] = [];
/** The summary's soft sound is owed: it rings once, when the summary first shows. */
let summaryOwed = false;
/** A card came while nobody was looking: its sound rings once somebody is back. */
let cardWhileAway = false;
/** The opening screen went: the island is in sight. */
let revealed = false;
/** The notch was drawn once since nobody is looking; it then waits as it is. */
let awayDrawn = false;
/** Opened by a click (the Atlantis sign, an Atlantis notice): open until a click outside (#173). */
let pinned = false;
/** The island was pinned by the box or the fan: closed (Esc, Close, a pick sent), it unpins. */
let pinnedByBox = false;
/** The request the box just sent (#263): its conversation is outlined in the list until the box opens again or the island folds. */
let justSent: string | null = null;
/** The open island's tab, and whether its list is open (#255); `null` while folded. */
let view: TabView | null = null;
/** Opened by the user (the pointer, a click), not by a card alone: its tab was worked out then. */
let userOpen = false;
/** The tab picked last, and when: the island opens on it for ten minutes (#255). */
let picked: { tab: IslandTab; at: number } | null = null;
/** The notices whose phrase was on screen as the island opened: lit in Notices, and scrolled to once. */
let lit = new Set<string>();
let scrollToLit = false;
/** The tabs in the user's order (#255): Settings → Island, or a drag on the island. */
let tabOrder: IslandTab[] = fullOrder([]);
/** Atlantis was seen on a pull request: its tab stays while Ferlo runs. */
let atlantisSeen = false;
/** The Atlantis card open: its pull request's URL; "" once the user closed it. */
let focus: string | null = null;
/** The card just picked comes into view once drawn. */
let scrollToFocus = false;
/** The Atlantis tab's pull requests, worked out once per render. */
let atlantisNow: Watched[] = [];
/** How many of them run now: the sign's number. */
let atlantisRuns = 0;
/** Ticks the running clocks while they are in sight (#173). */
let clockTimer: number | undefined;
/** Review requests that came as news: NEW in the Reviews tab until opened or seen there (#179). */
const arrived = new Set<string>();
/** The new ones the Reviews tab showed: once the island folds, they are not new anymore. */
const reviewsSeen = new Set<string>();
/** New review requests came: the pull request count hops once, when next drawn. */
let hopReviews = false;
/** A press on the island's edge part; past `DRAG_POINTS` it is a drag along the edge (#184). */
let press: { x: number; y: number; id: number; dragging: boolean } | null = null;
/** Just dropped: the pointer passing over it as it lands does not open it. */
let droppedUntil = 0;
/** The click that ends a drag is not a click on the island; the next press is. */
let swallowClick = false;
/** The latest move of a drag, sent once a frame. */
let dragTo = { dx: 0, dy: 0 };
let dragFrame: number | undefined;
/** A click stays a click: a drag starts once the pointer went this far, pressed. */
const DRAG_POINTS = 6;

/**
 * No card demanding eyes and nobody looking: the island folds into the
 * notch, even with live sessions (hover shows them) or with cards the user
 * folded away.
 */
function isHidden(): boolean {
  return (
    !askOpen() &&
    nothingWaits() &&
    // The fan comes out of the closed island, under the pointer too (#86).
    // The pink summary stays folded under the pointer: its buttons are there.
    // Opened by a click, the island opens over it; folded again, it is back.
    (fanOpen() || !(hovered || pinned) || (showsSummary() && !pinned))
  );
}

/** No card: the island may stay folded. The first steps open it once, and then wait in Notices (#264). */
function nothingWaits(): boolean {
  return snapshot.approvals.every((a) => dismissed.has(a.request_id));
}

const toneOf = (session: SessionView): Tone =>
  sessionTone(session, (seen.get(sessionKey(session)) ?? -1) >= session.last_event_ms);

// Who works on the closed island (#226): its ties to the island, before any draw.
setWorkHooks({
  sessions: () => snapshot.sessions,
  tone: toneOf,
  reviewStands: (id) => requestNotices.has(`request-review:${id}`),
  redraw: render,
  mascot: () => mascot,
});

/** Every GitHub notice of the shown accounts, once each, clicked away or not; and the boxes kept for replies sent (#261). */
function allGithubNotices(): ViewNotice[] {
  if (!github?.enabled) return [];
  const byKey = new Map<string, ViewNotice>();
  for (const { summary } of shownAccounts(github.accounts)) {
    for (const notice of summary.notices) {
      const view = githubNotice(notice);
      if (!byKey.has(view.key)) byKey.set(view.key, view);
    }
  }
  const views = [...byKey.values()];
  const shown = new Set(shownAccounts(github.accounts).map((a) => a.login.toLowerCase()));
  for (const { login, notice } of heldReplies()) {
    // A hidden account's boxes go, kept ones too: Rust then writes nothing as it.
    if (!shown.has(login.toLowerCase())) continue;
    const view = keptBox(login, notice);
    // Where its box stood (githubNow is still the last list): its Undo stays under the pointer.
    const was = githubNow.findIndex((n) => n.key === view.key);
    const at = was >= 0 ? was : githubNow.findIndex((n) => n.key === `github:${notice.key}`);
    views.splice(at < 0 ? views.length : Math.min(at, views.length), 0, view);
  }
  return views;
}

/** A box with a reply let go: the reply of the account it shows (a kept box's own). */
function letReplyGo(view: ViewNotice): void {
  const login = view.github?.reply ? (view.replier ?? replierOf(view.github)) : undefined;
  if (login && view.github) letGo(login, view.github);
}

/** A reply's box as it was sent, kept while GitHub's answer moved its notice on: a key of its own, beside a newer comment's, and its reply's account. */
function keptBox(login: string, notice: GithubNotice): ViewNotice {
  return { ...githubNotice(notice), key: `github:${notice.key} ${notice.url} ${login.toLowerCase()}`, replier: login, again: () => keptBox(login, notice) };
}

/** Every notice standing, the most urgent first: agents', gone sessions' and GitHub's. */
function activeNotices(): ViewNotice[] {
  const live = new Set(snapshot.sessions.map(sessionKey));
  const notices = [
    ...snapshot.sessions.filter((s) => !s.request).map((s) => agentNotice(s, toneOf(s))),
    ...[...unseen.values()].filter((n) => !live.has(n.key)),
    ...requestNotices.values(),
    ...githubNow.filter((n) => !seenNotices.has(n.key)),
  ].filter((n): n is ViewNotice => n !== null);
  return notices.sort((a, b) => rank(b.tone) - rank(a.tone));
}

/** You looked, or nobody looks: nothing waits to be said and the groups close (#258). */
function quiet(): void {
  window.clearTimeout(sayTimer);
  sayTimer = undefined;
  arrivals = EMPTY;
}

/** The phrase on screen (#258): its notices still standing, or `null`. */
function phraseNow(standing: ViewNotice[]): (Phrase & { id: string; tone: Exclude<Tone, "gray"> }) | null {
  const said = arrivals.saying;
  if (!said) return null;
  const byKey = new Map(standing.map((n) => [n.key, n]));
  const notices = members(arrivals, said.entry).flatMap((key) => byKey.get(key) ?? []);
  const top = topTone(notices.map((n) => n.tone));
  // "4 new notices" with one left standing is that one's own line.
  return top === "gray" ? null : { id: said.entry.id, tone: top, notices, many: said.entry.many !== undefined && notices.length > 1 };
}

/**
 * GitHub's notices that just appeared, the most urgent first. An account's
 * first answer (after launch, after turning GitHub on, or once it is shown
 * again) is not news; a notice that went and comes back is.
 */
function freshGithubNotices(): ViewNotice[] {
  // Standing already, in another account shown: not news.
  const before = new Set(githubNow.map((n) => n.key));
  githubNow = allGithubNotices();
  const standing = new Set(githubNow.map((n) => n.key));
  for (const key of seenNotices) if (!standing.has(key)) seenNotices.delete(key);
  const fresh: ViewNotice[] = [];
  const accounts = github?.enabled ? shownAccounts(github.accounts) : [];
  for (const login of knownNotices.keys()) {
    if (!accounts.some((a) => a.login === login)) knownNotices.delete(login);
  }
  for (const { login, summary, new_since_last_run: news } of accounts) {
    const keys = new Set(summary.notices.map((n) => githubNotice(n).key));
    const known = knownNotices.get(login);
    knownNotices.set(login, keys);
    const wasOff = offBefore.get(login) ?? [];
    offBefore.set(login, summary.off ?? []);
    if (!known) {
      // Not news, except what came while Cortex was closed: that is kept for the summary (#157).
      for (const notice of summary.notices) {
        const view = githubNotice(notice);
        if (news?.includes(notice.key) && !seenNotices.has(view.key)) {
          kept.set(view.key, view);
          if (isReview(view)) arrived.add(view.key);
        }
      }
      continue;
    }
    for (const notice of summary.notices) {
      const view = githubNotice(notice);
      const switched = NOTICE_SWITCH[notice.kind];
      if (switched && wasOff.includes(switched)) continue;
      if (!known.has(view.key) && !before.has(view.key) && !seenNotices.has(view.key) && !fresh.some((f) => f.key === view.key)) fresh.push(view);
    }
  }
  for (const view of fresh) if (isReview(view)) arrived.add(view.key);
  for (const key of arrived) if (!standing.has(key)) arrived.delete(key);
  return fresh.sort((a, b) => rank(b.tone) - rank(a.tone));
}

/**
 * What came, and the island's color (#258). Each notice that came takes its
 * place in line, alike ones joining; one sound for those that do not join,
 * else a quiet "tic" for those that did (#259).
 * Green, blue and turquoise color the island only while their phrase speaks,
 * then pass to the number in the mascot's corner; amber and red stay until
 * you act.
 */
function updateTone(): void {
  const live = new Set<string>();
  const spoken: ViewNotice[] = [];
  for (const session of snapshot.sessions) {
    const key = sessionKey(session);
    live.add(key);
    const t = toneOf(session);
    const view = session.request ? null : agentNotice(session, t);
    // A phrase on a change of state that has one, even within one color.
    if (view && session.state !== previousStates.get(key)) spoken.push(view);
    previousStates.set(key, session.state);
    if (view && (t === "green" || t === "red")) unseen.set(key, view);
    else unseen.delete(key);
  }
  for (const key of seen.keys()) if (!live.has(key)) seen.delete(key);
  for (const key of previousStates.keys()) if (!live.has(key)) previousStates.delete(key);
  const cards = new Set(snapshot.approvals.map((a) => a.request_id));
  const newCard = [...cards].some((id) => !rungCards.has(id));
  for (const id of rungCards) if (!cards.has(id)) rungCards.delete(id);
  for (const id of cards) rungCards.add(id);
  spoken.push(...requestSpoken.splice(0));
  const came = [...spoken, ...freshGithubNotices()].sort((a, b) => rank(b.tone) - rank(a.tone));
  let ring: Tone = newCard ? "amber" : "gray";
  if (away) {
    // Nobody is looking (#157): what came waits for the summary, without a sound or a phrase.
    cardWhileAway ||= newCard;
    for (const view of came) kept.set(view.key, view);
  } else {
    if (kept.size > 0) {
      for (const [key, view] of kept) awaySummary.set(key, view);
      kept.clear();
      summaryOwed = true;
    }
    // A nap ends for what is new, not for what stands (#145).
    if (came.length > 0 || newCard) stir();
    let review = false;
    let tic = false;
    if (soundReady) {
      const now = Date.now();
      const there = new Set(activeNotices().map((n) => n.key));
      for (const view of came) {
        unlooked.add(view.key);
        const { state, joined } = arrive(arrivals, { key: view.key, tone: view.tone, kind: joinNotices ? joinKind(view) : null }, now, (key) => there.has(key));
        arrivals = state;
        // Joined, a new review still makes the count hop (#179), with a "tic" (#259).
        if (isReview(view)) hopReviews = true;
        tic ||= joined;
        if (joined) continue;
        ring = topTone([ring, view.tone]);
        review ||= isReview(view);
      }
    }
    if (soundReady && ring !== "gray") {
      const rang = playSound(ring);
      // Under a louder sound, a moment later: a new review always rings (#179).
      if (review && (!rang || ring !== "blue") && hears("blue")) window.setTimeout(() => !away && playSound("blue"), 2500);
    } else if (tic) playSound("join");
  }
  const stand = activeNotices();
  const keys = new Set(stand.map((n) => n.key));
  for (const key of unlooked) if (!keys.has(key)) unlooked.delete(key);
  // Folded, the line moves on: the phrase ended, or its notices went. Open, it waits.
  if (isHidden()) arrivals = moveOn(arrivals, Date.now(), (key) => keys.has(key));
  const color = colorNow(stand);
  if (color !== "gray" && rank(color) > rank(tone)) bounce = { tone: color };
  tone = color;
}

/** The island's color (#258): amber and red while they stand, the others while their phrase speaks. */
function colorNow(stand: ViewNotice[]): Tone {
  const urgent = (t: Tone): Tone => (rank(t) >= rank("amber") ? t : "gray");
  return topTone([...snapshot.sessions.map((s) => urgent(toneOf(s))), ...stand.map((n) => urgent(n.tone)), phraseNow(stand)?.tone ?? "gray"]);
}

/** Every pull request waiting for the user's review, of every account shown, each once. */
function reviewPulls(): Map<string, PullRequest> {
  const pulls = new Map<string, PullRequest>();
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    for (const pull of summary.review_requests) if (!pulls.has(pull.url)) pulls.set(pull.url, pull);
  }
  return pulls;
}

/** The first shown account a review request asks: the one to approve as (#91). */
function reviewerOf(url: string): string | undefined {
  return (github?.enabled ? shownAccounts(github.accounts) : []).find(({ summary }) => summary.review_requests.some((p) => p.url === url))?.login;
}

/** The first shown account a comment or a mention came to, as the box shows it: the one to reply as (#261). */
function replierOf(notice: GithubNotice): string | undefined {
  return (github?.enabled ? shownAccounts(github.accounts) : []).find(({ summary }) => summary.notices.some((n) => n.key === notice.key && n.url === notice.url && n.reply))?.login;
}

/** The comments each shown account can reply to, by login in lower case: the comment's address, by notice. */
function repliesRead(): Map<string, Map<string, string>> {
  return new Map((github?.enabled ? shownAccounts(github.accounts) : []).map(({ login, summary }) => [login.toLowerCase(), new Map(summary.notices.filter((n) => n.reply).map((n) => [n.key, n.url]))]));
}

/** The review requests each shown account read, by login in lower case: GitHub's id for each, by address. */
function reviewsAsked(): Map<string, Map<string, string>> {
  return new Map((github?.enabled ? shownAccounts(github.accounts) : []).map(({ login, summary }) => [login.toLowerCase(), new Map(summary.review_requests.map((p) => [p.url, p.node_id ?? ""]))]));
}

/**
 * A pull request of any account shown, by its address: a box's size, checks
 * and approvers (#255). A review's from the reviews asked: another account
 * shown may have it as its own, without who asked.
 */
function pullByUrl(url: string, review: boolean): PullRequest | undefined {
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    // One you approved, merged (#260), is in neither open list.
    const pull = (review ? summary.review_requests : [...summary.mine, ...summary.approved_merged]).find((p) => p.url === url);
    if (pull) return pull;
  }
  return undefined;
}

/** One of the shown accounts' own open pull requests: never one merged that another account approved (#163). */
function ownPull(url: string): PullRequest | undefined {
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    const pull = summary.mine.find((p) => p.url === url);
    if (pull) return pull;
  }
  return undefined;
}

/**
 * The account a comment to Atlantis goes as (#163): the shown one whose
 * open pull request it is, its own first, else the one asked to review it;
 * only one GitHub answers for now (Rust sends as no other).
 */
function atlantisWriter(url: string): string | null {
  const shown = github?.enabled ? shownAccounts(github.accounts).filter((a) => a.state === "ok") : [];
  const owner = shown.find(({ summary }) => summary.mine.some((p) => p.url === url)) ?? shown.find(({ summary }) => summary.review_requests.some((p) => p.url === url));
  return owner?.login ?? null;
}

/** The Reviews tab's rows, and how many more wait than GitHub listed. */
function reviewsNow(): { rows: ReviewRow[]; more: number } {
  const rows = [...reviewPulls().values()].map((pull) => {
    const key = `github:review:${pull.url}`;
    return { pull, key, fresh: arrived.has(key) };
  });
  // GitHub listed up to 20 per account; the rest are only counted.
  let more = 0;
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) more += Math.max(0, summary.review_requests_total - summary.review_requests.length);
  return { rows: reviewOrder(rows), more };
}

/** A click on a review row: it opens on GitHub, and its notice goes. */
function openReview(row: ReviewRow): void {
  seenNotices.add(row.key);
  arrived.delete(row.key);
  void api.openUrl(row.pull.url).catch(() => { /* The notice is cleared either way. */ });
  render();
}

/** The island open on a tab, its list open: a phrase clicked, a sign, a request sent (#255). */
function showTab(tab: IslandTab): void {
  view = { tab, list: true };
  userOpen = true;
  render();
}

/** A tab clicked, or reached with ← →: its list opens, and the island opens on it for ten minutes. */
function pickTab(tab: IslandTab): void {
  picked = { tab, at: Date.now() };
  showTab(tab);
}

/**
 * The summary as it stands (#157): a notice clicked away or gone leaves it,
 * and each one is taken as it is now (an agent done, then failed, is red).
 */
function refreshSummary(): void {
  if (awaySummary.size > 0) {
    const standing = new Map(activeNotices().map((n) => [n.key, n]));
    for (const key of [...awaySummary.keys()]) {
      const now = standing.get(key);
      if (now) awaySummary.set(key, now);
      else awaySummary.delete(key);
    }
  }
  if (awaySummary.size === 0) summaryOwed = false;
  summaryNow = [...awaySummary.values()];
}

/** The island is pink with the summary: a waiting card comes first (#157). */
function showsSummary(): boolean {
  return snapshot.approvals.length === 0 && summaryNow.length > 0;
}

/** The summary's soft sound; under a louder one it waits for that one to end. */
function ringSummary(): void {
  if (!hears("pink") || playSound("pink")) return;
  window.setTimeout(() => {
    if (!away && !arrivals.saying && showsSummary() && isHidden()) playSound("pink");
  }, 2500);
}

/** "See all" on the summary: the list opens, each notice in its color, and the pink goes. */
function seeAll(): void {
  awaySummary.clear();
  summaryOwed = false;
  // What came while away is in Notices (#255).
  view = { tab: "notices", list: true };
  userOpen = true;
  if (hovered) render();
  else setHovered(true);
}

/** "Dismiss" on the summary: everything counts as seen, as a click on the island. */
function dismissSummary(): void {
  awaySummary.clear();
  summaryOwed = false;
  acknowledge();
  // Gone, not opened: the island stays folded until the pointer comes back.
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  hovered = false;
  render();
}

/** A click on the island: every notice goes back to gray, GitHub's included. */
function acknowledge(): void {
  for (const session of snapshot.sessions) seen.set(sessionKey(session), session.last_event_ms);
  unseen.clear();
  requestNotices.clear();
  failedAlone.clear();
  for (const notice of githubNow) {
    seenNotices.add(notice.key);
    letReplyGo(notice);
  }
  // A click closes the groups too (#258).
  quiet();
  unlooked.clear();
}

/** "Clear all" under the list: every notice goes, as on a click on the island. */
function clearAll(): void {
  acknowledge();
  render();
}

/** Opened by a click, the island stays open until a click outside; Rust reports that click (#173). */
function setPinned(on: boolean): void {
  if (pinned === on) return;
  pinned = on;
  // A click's keys go with the pin; the box, the fan or a field keep theirs.
  if (!on) {
    pinnedByItself = false;
    holdKeys("click", false);
    armCard(null);
  }
  // Unpinned in Rust, an outside click would never come: fold on hover out instead.
  void api.islandPin(on).catch(() => {
    if (!on || !pinned) return;
    pinned = false;
    holdKeys("click", false);
    armCard(null);
    if (isHidden()) render();
  });
}

/** The Atlantis tab on a pull request's card, open until a click outside (#173). */
function openAtlantis(url: string | null): void {
  setPinned(true);
  focus = url;
  scrollToFocus = true;
  showTab("atlantis");
}

/** A click on an Atlantis notice: that one goes, and its pull request's card opens (#173); without a card, GitHub. */
function goToCard(notice: ViewNotice): void {
  const url = notice.url ?? null;
  if (!atlantisCards(url).some((w) => w.pull.url === url)) {
    actOn(notice);
    return;
  }
  seenNotices.add(notice.key);
  openAtlantis(url);
}

/** At most this many cards in the Atlantis tab, as each account sends them. */
const MAX_CARDS = 8;

/** The Atlantis tab's pull requests, of every account shown, each once, in the core's order. */
function watchedNow(): Watched[] {
  if (!github?.enabled) return [];
  const byUrl = new Map<string, Watched>();
  for (const { summary } of shownAccounts(github.accounts)) {
    for (const watched of summary.atlantis) if (!byUrl.has(watched.pull.url)) byUrl.set(watched.pull.url, watched);
  }
  return [...byUrl.values()].sort((a, b) => a.order - b.order || b.at.localeCompare(a.at)).slice(0, MAX_CARDS);
}

/** The sign's click: the first run going now, read at the click, not when drawn. */
function openFirstRun(): void {
  openAtlantis(atlantisNow.find((w) => running(w.pull.plan))?.pull.url ?? null);
}

/** The pull requests in the Atlantis tab, with the one a notice opened even when it moved over an hour ago. */
function atlantisCards(pick = focus): Watched[] {
  if (!pick || atlantisNow.some((w) => w.pull.url === pick)) return atlantisNow;
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    const own = summary.mine.find((p) => p.url === pick);
    const pull = own ?? summary.review_requests.find((p) => p.url === pick);
    // In the cap too: the last card gives way.
    if (pull?.plan) return [{ pull, own: own !== undefined, merged: false, order: 2, at: "" }, ...atlantisNow].slice(0, MAX_CARDS);
  }
  return atlantisNow;
}

/** A link in an Atlantis card: the pull request, its plan's comment, a live log. */
function openLink(url: string): void {
  void api.openUrl(url).catch(() => { /* Nothing to undo. */ });
}

/** The running clocks tick only while in sight and somebody looks (#51). */
function setClock(on: boolean): void {
  if (on && clockTimer === undefined) clockTimer = window.setInterval(() => tick(root), 1000);
  if (!on && clockTimer !== undefined) {
    window.clearInterval(clockTimer);
    clockTimer = undefined;
  }
}

/** A click on one notice in the list: that one goes, and GitHub's open. */
function actOn(notice: ViewNotice): void {
  if (requestNotices.delete(notice.key)) {
    // Its conversation's history, with its reply (#263): a reply that failed before it ran has no session of its own, its conversation has.
    const id = notice.key.replace(/^request(-wait|-review)?:/, "");
    // Failed before its agent started a conversation: no history; your message goes back in the box, with why.
    const alone = failedAlone.get(id);
    if (alone) {
      failedAlone.delete(id);
      retryInBox(alone.agent, alone.folder, alone.prompt, failureText(alone));
      showBox();
      return;
    }
    const record = requestById(id);
    const session = record?.session ?? chatOf(id)?.session;
    openListed(record && session ? { agent: record.agent === "claude-code" ? "claude" : "codex", id: session } : null);
    if (historyOpen()) closeHistory(false);
    // The box gives way, what you wrote kept: the history is what you asked for.
    closeAsk();
    setPinned(true);
    showTab("agents");
    return;
  }
  if (notice.url) {
    seenNotices.add(notice.key);
    letReplyGo(notice);
    arrived.delete(notice.key);
    void api.openUrl(notice.url).catch(() => { /* The notice is cleared either way. */ });
    render();
    return;
  }
  const session = snapshot.sessions.find((s) => sessionKey(s) === notice.key);
  if (session) {
    acknowledgeSession(session);
  } else {
    unseen.delete(notice.key);
    render();
  }
}

/** A click on a session's card: that session goes back to gray. */
function acknowledgeSession(session: SessionView): void {
  const before = toneOf(session);
  const key = sessionKey(session);
  seen.set(key, session.last_event_ms);
  unseen.delete(key);
  // A redraw for nothing would drop a text selection or cut the mascot's jump.
  if (toneOf(session) !== before) render();
}

/** Pull requests waiting for your review, and your own with failing checks. */
function prTotals(): { reviews: number; failing: number } {
  let reviews = 0;
  let failing = 0;
  if (github?.enabled) {
    for (const { summary } of shownAccounts(github.accounts)) {
      reviews += summary.review_requests_total;
      failing += summary.mine.filter((pr) => pr.checks === "failing").length;
    }
  }
  return { reviews, failing };
}

/** Everything the folded notch shows: the same key means nothing to repaint. */
/** The fan's icons, greyed or not: they follow what Ferlo found. */
const fanKey = (): string => `fan:${requestsView()?.agents.map((a) => `${a.id}${a.path ? "+" : "-"}`).join() ?? ""}`;

function foldedKey(phrase: Phrase | null, badge: HTMLElement | null): string {
  const { reviews, failing } = prTotals();
  // Who asks for a review comes with GitHub's next answer, after the notice.
  const say = phrase ? phrase.notices.map((n) => `${n.key}|${n.say}|${n.detail}|${n.github?.kind === "review" ? pullByUrl(n.github.url, true)?.requested_by ?? "" : ""}`).join() : "";
  // A one-notice line shows its person, and their photo as it is now (#90).
  const [only] = phrase?.notices.length === 1 ? phrase.notices : [];
  const faced = only ? facedBy(only, pullByUrl) : undefined;
  const pink = !phrase && showsSummary() ? summaryNow.map((n) => n.tone).join() : "";
  // The Atlantis sign turns until nobody looks (#173): then it is drawn once more, still.
  const atlantis = atlantisRuns > 0 ? `${atlantisRuns}${away ? " still" : ""}` : "";
  // Who works (#226), as drawn.
  const signs = `${signsKey()}${away ? " still" : ""}`;
  return `${tone}|${mascot}|${mascotSize}|${position}|${reviews}|${failing}|${bounce?.tone}|${badge?.className}${badge?.textContent}|${cutout?.width}|${cutout?.height}|${say}|${faced ? `${faced}:${photoKey(faced)}` : ""}|${pink}|${language()}|${atlantis}|${fanOpen() ? fanKey() : ""}|${signs}`;
}

/** The folded island is pink while the summary stands, unless a phrase speaks over it (#157). */
function shownTone(open: boolean): Tone | "pink" {
  return !open && !arrivals.saying && showsSummary() ? "pink" : tone;
}

/** At the left or right edge the island stands (#183) and opens along it (#189); the bottom corners lie as on top. */
const standing = (): boolean => position === "left" || position === "right";

/**
 * Press and drag the island along its edge (#184): sideways on top, up and
 * down at the sides. It folds while it moves and Rust moves the window; a
 * short press stays a click.
 */
function listenForDrags(): void {
  const cardInView = (): boolean => snapshot.approvals.some((a) => !dismissed.has(a.request_id));
  /** The drag ends where the pointer is: Rust moves the window there and saves it. */
  const finish = (): void => {
    const moved = press?.dragging === true;
    press = null;
    if (dragFrame !== undefined) cancelAnimationFrame(dragFrame);
    dragFrame = undefined;
    if (!moved) return;
    void api.islandDrag("end", dragTo.dx, dragTo.dy).catch(() => { /* Unsaved: back where it was next launch. */ });
    swallowClick = true;
    droppedUntil = Date.now() + 1000;
    render();
  };
  root.addEventListener("pointerdown", (event) => {
    swallowClick = false;
    press = null;
    // Anywhere but a card and the list's scroll bar: hovered, the island is open by the time it is pressed.
    // Nor the box, a conversation, an explanation or the first steps: pressed there, it selects text. A tab holds its own drag (#255).
    const grip = event.target instanceof Element && !event.target.matches(".panel, .hist-log") && !event.target.closest(".card, .ask, .hist-foot, .hist-command, .explain, .steps, .tabs, textarea, input");
    if (event.button !== 0 || !grip || cardInView() || !draggable) return;
    press = { x: event.screenX, y: event.screenY, id: event.pointerId, dragging: false };
    dragTo = { dx: 0, dy: 0 };
  });
  root.addEventListener("pointermove", (event) => {
    if (!press || event.pointerId !== press.id) return;
    // Released where the island did not hear it, or a card came to answer.
    if ((event.buttons & 1) === 0 || cardInView()) {
      finish();
      return;
    }
    dragTo = { dx: event.screenX - press.x, dy: event.screenY - press.y };
    if (!press.dragging) {
      // Only along the edge: across it, the press stays a click.
      if (Math.abs(position === "top" ? dragTo.dx : dragTo.dy) < DRAG_POINTS) return;
      press.dragging = true;
      root.setPointerCapture(event.pointerId);
      void api.islandDrag("start", 0, 0).catch(() => { /* It stays where it was. */ });
      closeFan();
      setPinned(false);
      window.clearTimeout(hideTimer);
      hideTimer = undefined;
      hovered = false;
      render();
    }
    dragFrame ??= requestAnimationFrame(() => {
      dragFrame = undefined;
      void api.islandDrag("move", dragTo.dx, dragTo.dy).catch(() => { /* The next move tries again. */ });
    });
  });
  const release = (event: PointerEvent): void => {
    if (!press || event.pointerId !== press.id) return;
    if (event.type === "pointerup") dragTo = { dx: event.screenX - press.x, dy: event.screenY - press.y };
    finish();
  };
  root.addEventListener("pointerup", release);
  root.addEventListener("pointercancel", release);
  root.addEventListener("lostpointercapture", release);
  window.addEventListener("blur", () => finish());
  root.addEventListener("click", (event) => {
    if (!swallowClick) return;
    swallowClick = false;
    event.stopImmediatePropagation();
    event.preventDefault();
  }, { capture: true });
}

/** The size shown: the one kept, within the screen the island is on now, with room left for the box open (#263). */
function shownSize(): [number, number] {
  const fit = (value: number, base: number, room: number): number => Math.round(Math.max(base, Math.min(value, room)));
  return [fit(openSize[0], OPEN_SIZE[0], window.screen.availWidth), fit(openSize[1], OPEN_SIZE[1], window.screen.availHeight - TALL_EXTRA)];
}

/** The open island's size as CSS lengths: its width, and the height it gained. Touched only when it changes (#51), on every draw: another screen may hold less. */
function applySize(): void {
  const [width, height] = shownSize();
  const set = (name: string, value: string): void => {
    if (root.style.getPropertyValue(name) !== value) root.style.setProperty(name, value);
  };
  set("--open-w", `${width}px`);
  set("--grow-h", `${height - OPEN_SIZE[1]}px`);
}

/** Two presses this close on the grip put the size as it comes back (a double click: under pointer capture it may not reach the grip). */
const DOUBLE_PRESS_MS = 400;
let lastGripPress = 0;

/** The grip (#221): two strokes in the open island's corner away from its edge. */
function gripNode(): HTMLElement {
  const grip = el("div", "island-grip");
  grip.title = t("island.grip");
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 12 12");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", "M10.5 4.5l-6 6M10.5 8l-2.5 2.5");
  svg.append(path);
  grip.append(svg);
  grip.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    // Not a drag along the edge, nor a poke.
    event.stopPropagation();
    event.preventDefault();
    const now = performance.now();
    if (now - lastGripPress < DOUBLE_PRESS_MS) {
      lastGripPress = 0;
      void api.islandSetSize(null).catch(() => { /* It keeps the size it has. */ });
      return;
    }
    lastGripPress = now;
    const from = shownSize();
    resizing = { x: event.screenX, y: event.screenY, id: event.pointerId, from, want: from, reached: false };
    root.setPointerCapture(event.pointerId);
    root.dataset.resizing = "";
    // Pressed while it still eases, held still: the ease must not fit the window under it (#301).
    if (cornered()) stopMorph();
  });
  return grip;
}

let resizing: { x: number; y: number; id: number; from: [number, number]; want: [number, number]; reached: boolean } | null = null;
let resizeFrame: number | undefined;

/** In a bottom corner the island hangs from the window's corner: a larger window shows it just the same (#301). */
const cornered = (): boolean => position === "bottom-left" || position === "bottom-right";
/** Held in a bottom corner, the window takes at once all the grip can reach, and fits the island again when let go (#301). */
const heldInCorner = (): boolean => resizing !== null && cornered();

/** Growing, the window grows first, so the island never spills out of it for a frame; then the size shows and the window fits it. */
async function showResize(): Promise<void> {
  const [width, height] = shownSize();
  if (resizing && heldInCorner()) {
    // Asked once per hold: the window may come out a pixel off it, or bounded by the screen.
    if (!resizing.reached) {
      resizing.reached = true;
      // ISLAND_MAX_HEIGHT in src-tauri's island.rs.
      const reach = { width: Math.min(MAX_OPEN, window.screen.availWidth), height: Math.min(MAX_OPEN + 200, window.screen.availHeight) };
      await fitWindow(reach).catch(() => { /* Let go, it fits the island again. */ });
    }
  } else {
    // The open island is its width, and its height while the grip is held, give or take its bar.
    const room = { width: Math.max(window.innerWidth, width), height: Math.max(window.innerHeight, height + 40) };
    if (room.width > window.innerWidth || room.height > window.innerHeight) await fitWindow(room).catch(() => { /* The fit below tries again. */ });
  }
  applySize();
  await fitWindowToContent(undefined, false);
}

/**
 * Drag the grip and the open island grows with the pointer (#221). Where it
 * is centered (across the top, along a side) it grows on both sides, so it
 * grows twice the pointer's move and the grip stays under it; held against
 * the screen's edge, on one side only. Never under the size as it comes nor
 * over the screen. Let go, Rust keeps the size.
 */
function listenForResizes(): void {
  root.addEventListener("pointermove", (event) => {
    if (!resizing || event.pointerId !== resizing.id) return;
    // Let go where the island did not hear it.
    if ((event.buttons & 1) === 0) {
      finish();
      return;
    }
    const dx = event.screenX - resizing.x;
    const dy = event.screenY - resizing.y;
    resizing.x = event.screenX;
    resizing.y = event.screenY;
    const area = window.screen as Screen & { availLeft?: number; availTop?: number };
    const free = (start: number, size: number, edge: number, length: number): boolean => start > edge + 1 && start + size < edge + length - 1;
    const both = position === "top"
      ? free(window.screenX, window.outerWidth, area.availLeft ?? 0, area.availWidth)
      : free(window.screenY, window.outerHeight, area.availTop ?? 0, area.availHeight);
    const across = position === "top" ? (both ? 2 : 1) : position === "right" || position === "bottom-right" ? -1 : 1;
    const along = position === "left" || position === "right" ? (both ? 2 : 1) : position === "top" ? 1 : -1;
    resizing.want = [resizing.want[0] + across * dx, resizing.want[1] + along * dy];
    openSize = [Math.min(resizing.want[0], MAX_OPEN), Math.min(resizing.want[1], MAX_OPEN)];
    openSize = shownSize();
    // At once, not eased: the island follows the pointer.
    resizeFrame ??= requestAnimationFrame(() => {
      resizeFrame = undefined;
      void showResize();
    });
  });
  const finish = (): void => {
    if (!resizing) return;
    const moved = openSize[0] !== resizing.from[0] || openSize[1] !== resizing.from[1];
    const corner = heldInCorner();
    resizing = null;
    delete root.dataset.resizing;
    if (moved) {
      swallowClick = true;
      const asItComes = openSize[0] === OPEN_SIZE[0] && openSize[1] === OPEN_SIZE[1];
      void api.islandSetSize(asItComes ? null : openSize).catch(() => { /* As it comes again at the next launch. */ });
    }
    // Fitted again in any case: held, the list took all the height.
    render();
    // A redraw may not come (text being composed, a tab dragged, folded while held): the window must not stay as large as the reach.
    if (corner) void fitWindowToContent(sizeBefore(), false);
  };
  const release = (event: PointerEvent): void => {
    if (resizing && event.pointerId === resizing.id) finish();
  };
  window.addEventListener("blur", finish);
  root.addEventListener("pointerup", release);
  root.addEventListener("pointercancel", release);
  root.addEventListener("lostpointercapture", release);
}

/** Touch the class only when it changes: any DOM change costs a repaint (#51). */
function setClass(open: boolean, folded = false): void {
  // Away, nothing turns (#51, #173): a turning ring repaints on every frame.
  const work = folded ? `${readingNow() ? " island--reading" : ""}${litNow() && !standing() ? " work-lit" : ""}` : "";
  const name = `island tone-${shownTone(open)}${open ? " island--open" : ""}${folded && standing() ? " island--standing" : ""}${cutout ? " island--cutout" : ""}${away ? " island--away" : ""}${work}`;
  if (root.className !== name) root.className = name;
  if (root.dataset.position !== position) root.dataset.position = position;
}

// ---------------------------------------------------------------------------
// Rendering

function reveal(): void {
  // A new install: the island opens by itself, once, on Notices with the first steps (#264). Not
  // while nobody looks: open, every event would redraw it (#51); it waits for them to be back.
  // Nor while it lands: measured mid-squash, its window would be fitted to a squashed island.
  // On macOS a click elsewhere folds it, as one opened by a click; elsewhere, without the
  // keyboard (ADR 0006: it never takes it by itself), it stays until a click in it.
  if (stepsOwed && !away && !document.body.classList.contains("arrive")) {
    stepsOwed = false;
    steps = true;
    setPinned(true);
    pinnedByItself = true;
    showTab("notices");
  }
  if (revealed) return;
  revealed = true;
  document.body.classList.remove("waiting");
  // A summary kept for this moment rings now (#157).
  if (summaryOwed) queueMicrotask(render);
}

/** Each list that scrolls, by its key and its turn: the same pull request in two lists keeps each its own place. */
function scrollKeys(root: HTMLElement): [HTMLElement, string][] {
  const seen = new Map<string, number>();
  return [...root.querySelectorAll<HTMLElement>("[data-scroll]")].map((n) => {
    const key = n.dataset.scroll ?? "";
    const nth = seen.get(key) ?? 0;
    seen.set(key, nth + 1);
    return [n, `${key} ${nth}`];
  });
}

function render(): void {
  // A character being composed in the box or a notice's field: the island is drawn once it is done.
  if (askComposing() || fieldComposing()) return;
  // A tab being dragged: the island is drawn once it is dropped (#255).
  if (tabDragging()) return;
  if (pinnedByBox && !askOpen() && !fanOpen()) {
    pinnedByBox = false;
    setPinned(false);
  }
  // Nothing to ask anymore (#265): what it named all ended, the update went, or a card came first.
  if (updateAsk && !updateAskable()) updateAnswered();
  // A card waits on the user: it cannot wait for the opening screen.
  if (snapshot.approvals.length > 0) reveal();
  const pending = new Set(snapshot.approvals.map((a) => a.request_id));
  dismissed = new Set([...dismissed].filter((id) => pending.has(id)));
  pruneSelections(pending);
  updateTone();
  refreshSummary();
  setBusy(snapshot.sessions.some((s) => s.state === "working" || s.state === "thinking"));
  atlantisNow = watchedNow();
  atlantisRuns = atlantisNow.filter((w) => running(w.pull.plan)).length;

  if (isHidden()) {
    // Opened again, the island works its tab out anew (#255), on its first card (#173).
    view = null;
    userOpen = false;
    // The update's question was for that look (#265): the pill asks again.
    updateAsk = false;
    lit = new Set();
    for (const key of reviewsSeen) arrived.delete(key);
    reviewsSeen.clear();
    focus = null;
    cardsOutOfSight();
    // The fan out keeps the island pinned: Rust then reports the click outside that puts it away.
    if (!fanOpen()) setPinned(false);
    setClock(false);
    // The phrase's seconds count from when it is drawn (#258).
    const fresh = arrivals.saying?.start === null;
    arrivals = drawn(arrivals, Date.now());
    window.clearTimeout(sayTimer);
    sayTimer = arrivals.saying ? window.setTimeout(render, ends(arrivals.saying) - Date.now()) : undefined;
    const stand = activeNotices();
    const phrase = phraseNow(stand);
    // A phrase comes: the mascot turns to it, and hops only for what went well (#254).
    if (fresh && phrase) bounce = { tone: phrase.tone, good: phrase.notices.every((n) => n.github?.kind === "approved") || undefined };
    const pink = !phrase && showsSummary();
    if (pink && summaryOwed && revealed && soundReady && !away) {
      // Back, and something came (#157): one soft sound, once, and the mascot jumps.
      summaryOwed = false;
      bounce = { tone: "pink" };
      ringSummary();
    }
    // Same notch: paint nothing. Each paint with the screen locked keeps WebKit
    // retrying to free its buffers, which costs ~1% CPU until unlock (#51).
    // Nobody looking, it is drawn once more (a phrase goes) and then waits as
    // it is until somebody is back (#157).
    // Who works (#226): worked out once for this draw, its key included.
    refreshSigns(Date.now());
    const badge = pink ? null : unseenBadge(stand);
    const key = `${phrase?.id ?? ""}|${foldedKey(phrase, badge)}`;
    if (away && folded !== null && (awayDrawn || folded === key)) {
      awayDrawn = true;
      return;
    }
    if (folded === key) return;
    awayDrawn = away;
    // With the fan, the window holds more than the island: it is not eased.
    const fanning = fanOpen() || fanFit;
    const before = fanning ? undefined : sizeBefore();
    const fade = folded === null;
    setClass(false, true);
    const side = standing();
    const node = el("div", side ? "side-pill" : phrase || pink ? "notch notch--say" : "notch");
    const left = mascotSeat(badge);
    const totals = prTotals();
    // Without the camera, a phrase takes the counts' place: they are drawn (and hop, #179) once it goes.
    const counts = cutout !== null || side || !(phrase || pink);
    const right = counts && (totals.reviews > 0 || totals.failing > 0) ? [prCount(totals)] : [];
    // Atlantis running (#173): its sign beside the pull requests, a click opens its tab.
    if (counts && atlantisRuns > 0) right.push(atlantisSign(atlantisRuns, openFirstRun));
    // A new notice says what happened for a few seconds, and the pink summary
    // stays until a click (#157); beside the camera, on a row under it.
    const say = phrase ? sayLine(phrase, pullByUrl) : pink ? awayLine(summaryNow, seeAll, dismissSummary) : [];
    // Who works (#226), beside the mascot: their icons, or the mascot's dots;
    // the light runs round the island itself. A phrase in the pill is the
    // whole line while it speaks (#258): they come back once it goes.
    const work = phrase && !side && !cutout ? [] : workNodes();
    if (litNow()) {
      const [litA, litB] = litColors();
      // At the side the light runs round the pill, not round the pill and its balloon.
      const target = side ? node : root;
      target.classList.add("work-lit");
      target.style.setProperty("--lit-a", litA);
      target.style.setProperty("--lit-b", litB);
    }
    // Reading: eyes toward the dots, beside the mascot or, at the side, under it.
    setReading(readingNow(), side);
    let top: HTMLElement = node;
    if (side) {
      // Standing at the edge (#183): the mascot on top, the counts under it,
      // and the phrase in a balloon beside it, in the phrase's color.
      node.append(left, ...work, ...right);
      top = el("div", "side-row");
      top.append(node);
      if (phrase || pink) {
        const balloon = el("div", "side-balloon");
        balloon.style.setProperty("--tone", `var(--tone-${phrase ? phrase.tone : "pink"})`);
        balloon.append(...say);
        top.append(balloon);
      }
    } else if (cutout) {
      splitAtCamera(node, [left], [...work, ...right]);
      if (phrase || pink) {
        top = el("div");
        const below = el("div", "say-row");
        below.append(...say);
        top.append(node, below);
      }
    } else {
      node.append(left, ...work, ...(phrase || pink ? say : right));
    }
    // A phrase comes in once (#258): its words slide in and the pill glows, once.
    if (fresh && phrase) {
      top.classList.add("say-enter");
      node.classList.add("say-pulse");
    }
    top.addEventListener("click", (event) => {
      pokeUnlessButton(event);
      if (onMascot(event)) {
        acknowledge();
        openBox();
        return;
      }
      // On the summary, a click shows the list rather than clearing it.
      if (pink) {
        seeAll();
        return;
      }
      // GitHub's line does what it says (#258): its pull request, its plan, or
      // a group's tab (#179), open until a click outside. You looked: the line
      // and the number go.
      const [one, ...more] = phrase && !phrase.many ? phrase.notices : [];
      if (one?.github) {
        quiet();
        unlooked.clear();
        const atlantis = one.plan !== undefined && !isReview(one);
        if (more.length > 0) {
          setPinned(true);
          // Mentions, comments, assignments and merges (#260) are listed only with the notices.
          showTab(NOTICE_SWITCH[one.github.kind] ? "notices" : atlantis ? "atlantis" : "prs");
        } else if (atlantis) goToCard(one);
        else actOn(one);
        return;
      }
      acknowledge();
      setHovered(true);
      pinByClick();
    });
    folded = key;
    root.replaceChildren(top);
    fieldsDrawn();
    root.classList.toggle("island--fan", fanOpen());
    if (fanOpen()) root.append(fanNode(requestsView(), (picked) => openBox(picked)));
    // Hovered, the bar is at least as tall as the pill: the pointer that came in stays in (#183).
    if (side) root.style.setProperty("--stand-height", `${node.offsetHeight}px`);
    void fitWindowToContent(before, fade);
    return;
  }
  const fade = folded !== null;
  folded = null;
  // Open, the island shows who works in its bar: no light round it, no reading.
  setReading(false);
  const tabs = tabsNow();
  // Opened by the user (#255): on the phrase's notice, lit; else on a tab with red
  // or amber; else on the tab picked last. Opened by a card alone, its tabs wait closed.
  if (hovered || pinned) {
    if (!userOpen) {
      userOpen = true;
      const said = arrivals.saying;
      lit = new Set(said && said.start !== null ? members(arrivals, said.entry) : []);
      scrollToLit = lit.size > 0;
      view = openingView(tabs.order, tabs.info, lit.size > 0, picked, Date.now());
    }
  } else {
    userOpen = false;
    view = { tab: view?.tab ?? "notices", list: false };
  }
  // Its tab gone (GitHub turned off, say): Notices, always there.
  if (view && !tabs.order.includes(view.tab)) view = { ...view, tab: "notices" };
  // Open, the list shows every notice: no phrase on top of it. Opened by
  // you, you looked: the line empties, the groups close, the number goes
  // (#258); opened by a card, what waits speaks once it folds.
  window.clearTimeout(sayTimer);
  sayTimer = undefined;
  if (userOpen) {
    quiet();
    unlooked.clear();
    // The phrase's color went with it.
    tone = colorNow(activeNotices());
  } else arrivals = covered(arrivals);

  // A redraw (any agent event) must not scroll the user back to the top.
  const scrolled = new Map<string, number>();
  for (const [n, key] of scrollKeys(root)) scrolled.set(key, n.scrollTop);

  // Something to answer came over the fan: the fan goes, and does not come back after it.
  if (fanOpen()) {
    closeFan();
    setPinned(false);
  }
  const panel = panelContent(tabs);
  // Out of the fan, the box opens without easing from the fan's window.
  const before = fanFit ? undefined : sizeBefore();
  setClass(panel.length > 0);
  root.classList.remove("island--fan");
  let list: HTMLElement | null = null;
  if (panel.length > 0) {
    list = el("div", "panel");
    list.dataset.scroll = "panel";
    list.append(...panel);
  }
  if (standing()) {
    // At a side the panel comes out of the spine (#189).
    const row = el("div", "side-open");
    row.append(spine());
    if (list) {
      const body = el("div", "side-body");
      body.append(list);
      row.append(body);
    }
    root.replaceChildren(row);
  } else {
    root.replaceChildren(bar());
    if (list) root.append(list);
  }
  if (root.classList.contains("island--open")) root.append(gripNode());
  if (!resizing) applySize();
  for (const [n, key] of scrollKeys(root)) {
    const top = scrolled.get(key);
    if (top) n.scrollTop = top;
  }
  // The notice whose phrase was on screen comes into view (#255).
  if (scrollToLit) {
    scrollToLit = false;
    (root.querySelector(".box-deck-row--lit") ?? root.querySelector(".box--lit"))?.scrollIntoView({ block: "nearest" });
  }
  // A card just picked (the sign, a notice) comes into view.
  if (scrollToFocus) {
    scrollToFocus = false;
    for (const card of root.querySelectorAll<HTMLElement>(".atl-card")) if (card.dataset.url === focus) card.scrollIntoView({ block: "nearest" });
  }
  setClock(!away && root.querySelector("[data-since]") !== null);
  askDrawn();
  fieldsDrawn();
  historyDrawn();
  void fitWindowToContent(before, fade);
}

/**
 * The mascot in the island's color, or a dot when the user hid it. The jump
 * is spent on the first mascot drawn after the color rose: a redraw never
 * starts it again, so it cannot loop. The mascot is one node across redraws,
 * so the lively mascot keeps its eyes (#145).
 */
function mascotNode(): Element {
  const svg = livelyMascot(mascot, MASCOT_SIZE[mascotSize].width);
  const node: Element = svg ?? el("span", "brand-dot");
  if (bounce) {
    const { tone: color, good } = bounce;
    bounce = null;
    if (svg) react(color, good);
    else node.classList.add("bounce");
  }
  return node;
}

/** The number in the mascot's corner (#258): the notices that came since you last looked, in the most urgent one's color. */
function unseenBadge(standing: ViewNotice[]): HTMLElement | null {
  const notices = standing.filter((n) => unlooked.has(n.key));
  if (notices.length === 0) return null;
  const badge = el("span", `say-count tone-${topTone(notices.map((n) => n.tone))}`, String(notices.length));
  badge.setAttribute("role", "img");
  badge.setAttribute("aria-label", t("say.unseen", notices.length));
  badge.title = t("say.unseen", notices.length);
  return badge;
}

/** The mascot, with the number in its corner. */
function mascotSeat(badge: HTMLElement | null): Element {
  const node = mascotNode();
  if (!badge) return node;
  const seat = el("span", "mascot-seat");
  seat.append(node, badge);
  return seat;
}

/** The click landed on the mascot (or its dot). */
function onMascot(event: Event): boolean {
  return event.target instanceof Element && event.target.closest(".mascot, .brand-dot") !== null;
}

/** The box opens on your click, at the top of the Agents tab (#263), and the island stays open until a click elsewhere; with the fan, the icons come out first, unless something waits on you. */
function openBox(picked?: FanPick): void {
  if (picked === undefined && !askOpen() && askLayout() === "fan" && nothingWaits() && !steps) {
    if (!pinned) pinnedByBox = true;
    if (fanOpen()) closeFan();
    else openFan();
    setPinned(fanOpen());
    render();
    return;
  }
  // Open already: the mascot's click keeps it as it is (the trust question), in sight.
  if (!askOpen() || picked !== undefined) openAsk(picked);
  showBox();
}

/** The box open over the Agents tab's list (#263), not over a conversation's history: the island stays open on it until a click elsewhere. */
function showBox(): void {
  if (!pinned) pinnedByBox = true;
  setPinned(true);
  hovered = true;
  justSent = null;
  if (historyOpen()) closeHistory(false);
  showTab("agents");
}

/** The conversation of the request the box just sent: Claude Code's takes the request's id until its session is told. */
const justSession = (): string | null => (justSent ? (requestById(justSent)?.session ?? justSent) : null);

/** A click on the island, not on one of its buttons, is a poke for the mascot. */
function pokeUnlessButton(event: Event): void {
  if (!(event.target instanceof Element && event.target.closest("button"))) poke();
}

function prCount({ reviews, failing }: { reviews: number; failing: number }): HTMLElement {
  const node = el("span", hopReviews && reviews > 0 ? "pr-count pr-count--hop" : "pr-count");
  if (reviews > 0) hopReviews = false;
  const notes = [t("island.prs", reviews)];
  node.append(prIcon());
  if (reviews > 0 || failing === 0) node.append(el("span", undefined, String(reviews)));
  if (failing > 0) {
    node.append(el("span", "pr-failing"));
    notes.push(t("island.failing", failing));
  }
  node.title = notes.join(" · ");
  return node;
}

/**
 * A click outside folds the island, cards included (the notch stays amber
 * while they wait), and an island opened by a click (#173).
 */
function foldAway(): void {
  // The system's folder picker took the focus: not a click elsewhere.
  if (askPicking()) return;
  closeAsk();
  closeFan();
  justSent = null;
  if (snapshot.approvals.length === 0 && !pinned) return;
  for (const approval of snapshot.approvals) dismissed.add(approval.request_id);
  setPinned(false);
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  hovered = false;
  render();
}

function setHovered(inside: boolean): void {
  // Its grip held, it stays open though the pointer leaves it (#221).
  if (!inside && resizing) return;
  // Moved by hand, it opens once the pointer comes back to it (#184).
  if (inside && (press?.dragging || Date.now() < droppedUntil)) return;
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  if (inside) {
    if (!hovered) {
      hovered = true;
      render();
    }
    return;
  }
  if (!hovered) return;
  // One short timer, only after the pointer left: brushing past the edge
  // must not fold the island, and a folded island runs no timers at all.
  hideTimer = window.setTimeout(() => {
    hideTimer = undefined;
    hovered = false;
    if (isHidden()) render();
  }, HIDE_DELAY_MS);
}

/** A click on the island keeps it open until a click outside, and takes the keys for ← → (#255); the box or the fan, open, keep the pin theirs. True when it took them. */
function pinByClick(): boolean {
  if (folded !== null || askOpen() || fanOpen()) return false;
  setPinned(true);
  // Yours now: the first steps closing no longer let it go (#264).
  pinnedByItself = false;
  holdKeys("click", true);
  return true;
}

/** The mascot's size on the island (#254); true when it changed. */
function setMascotSize(size: MascotSize): boolean {
  const changed = size !== mascotSize;
  mascotSize = size;
  root.style.setProperty("--notch-height", `${MASCOT_SIZE[size].notch}px`);
  return changed;
}

function setCutout(value: IslandCutout | null): void {
  cutout = value;
  if (value) {
    root.style.setProperty("--cutout-width", `${value.width}px`);
    root.style.setProperty("--cutout-height", `${value.height}px`);
  }
}

function splitAtCamera(node: HTMLElement, left: Element[], right: Element[]): void {
  const leftSide = el("div", "cutout-left");
  const rightSide = el("div", "cutout-right");
  leftSide.append(...left);
  rightSide.append(...right);
  node.classList.add("cutout-row");
  node.append(leftSide, rightSide);
}

/** Agent tags around the mascot, the most urgent first; the PR count and the gear. */
function bar(): HTMLElement {
  const node = el("div", "bar");
  const sessions = byUrgency(snapshot.sessions, toneOf);
  // Beside the camera the right side only has room for the counter, the PR
  // count and the gear: tags stay on the left, one when "1 of N" is there too.
  const room = cutout ? (snapshot.approvals.length > 1 ? 1 : 2) : MAX_TAGS;
  const tags = sessions.slice(0, room).map((session) => agentTag(session, toneOf(session), sessionLabel(session)));
  const center = el("span", "bar-center");
  center.append(mascotNode());
  // A click on the mascot opens the box (#86); elsewhere it stays a poke.
  center.addEventListener("click", (event) => {
    if (!onMascot(event)) return;
    event.stopPropagation();
    openBox();
  });
  if (snapshot.approvals.length > 1) center.append(el("span", "queue", t("island.queue", snapshot.approvals.length)));
  const right = tags.slice(2);
  if (sessions.length > room) right.push(el("span", "more", `+${sessions.length - room}`));

  right.push(...prButton());
  if (atlantisRuns > 0) right.push(atlantisSign(atlantisRuns, openFirstRun));
  right.push(settingsButton());
  const firstTags = tags.slice(0, 2);
  if (cutout) splitAtCamera(node, [center, ...firstTags], right);
  else node.append(...firstTags, center, ...right);
  return onClick(node);
}

/**
 * Open at the left or right edge (#189): the standing pill grown along the
 * edge, the bar's mascot, counts, tags and gear one under the other.
 */
function spine(): HTMLElement {
  const node = el("div", "spine");
  const sessions = byUrgency(snapshot.sessions, toneOf);
  node.append(mascotNode());
  node.addEventListener("click", (event) => {
    if (!onMascot(event)) return;
    event.stopPropagation();
    openBox();
  });
  if (snapshot.approvals.length > 1) node.append(el("span", "queue", t("island.queueShort", snapshot.approvals.length)));
  node.append(...prButton());
  if (atlantisRuns > 0) node.append(atlantisSign(atlantisRuns, openFirstRun));
  for (const session of sessions.slice(0, MAX_TAGS)) node.append(agentTag(session, toneOf(session), sessionLabel(session)));
  if (sessions.length > MAX_TAGS) node.append(el("span", "more", `+${sessions.length - MAX_TAGS}`));
  node.append(settingsButton());
  return onClick(node);
}

function prButton(): HTMLElement[] {
  if (!github?.enabled || shownAccounts(github.accounts).length === 0) return [];
  const pr = button("btn-pr", "", () => pickTab("prs"));
  const count = prCount(prTotals());
  // Its name would be the bare number otherwise.
  pr.setAttribute("aria-label", count.title);
  pr.append(count);
  return [pr];
}

/**
 * Any click on the bar is a click on the island: it clears the colors, even
 * on a button (seen while capturing, before the button stops it). It keeps
 * the island open, as a click anywhere in it does (#255).
 */
function onClick(top: HTMLElement): HTMLElement {
  top.addEventListener("click", (event) => {
    // The Atlantis sign opens its tab and clears nothing (#173).
    if (event.target instanceof Element && event.target.closest(".atl-sign")) return;
    acknowledge();
    pokeUnlessButton(event);
    // A button stops the click and may not redraw: the cleared colors still must.
    queueMicrotask(render);
  }, { capture: true });
  return top;
}

function sessionLabel(session: SessionView): string {
  return session.current ?? fromRust(session.ticker.at(-1)?.label ?? stateLabel(session.state));
}

/** A ready update's pill (#265), never offered over a card: restarting would drop the agent's waiting request. */
function updatePills(): HTMLElement[] {
  if (snapshot.approvals.length > 0 || updates?.state !== "ready") return [];
  return [updatePill(updates, runningChats().length, updateClicked, () => void api.updatesWait(false).catch(() => { /* Still waiting: the × stays. */ }))];
}

/** The island's Terminal runs a shell: a restart closes it (#265). */
const terminalOpen = (): boolean => ["starting", "on"].includes(terminalState());

/** The question has something to ask about: a ready update, no card first, and conversations or the Terminal it would stop. */
const updateAskable = (): boolean => updates?.state === "ready" && snapshot.approvals.length === 0 && (runningChats().length > 0 || terminalOpen());

/** The pill's click: over the island's own conversations, or its Terminal, it asks first, on your click; else the update screen. */
function updateClicked(): void {
  if (updateAskable()) {
    pinByClick();
    updateAsk = true;
    showTab("notices");
    return;
  }
  void startUpdate(false);
}

/** Asked by Rust (#265): Settings' Update and restart, or a conversation that started as the pill was clicked. */
function askBeforeUpdating(): void {
  updateAsk = true;
  if (!pinned) {
    setPinned(true);
    pinnedByItself = true;
  }
  showTab("notices");
}

function updateAnswered(): void {
  updateAsk = false;
  unpinOwn();
}

function updateQuestionBox(): HTMLElement {
  return updateQuestion(runningChats(), terminalOpen(), {
    now: () => {
      updateAnswered();
      void startUpdate(true);
      render();
    },
    whenDone: () => {
      updateAnswered();
      void api.updatesWait(true).catch(() => { /* No update is ready anymore: the pill went with it. */ });
      render();
    },
    notNow: () => {
      updateAnswered();
      render();
    },
  });
}

/** Opened by itself, the island lets go once what it opened for is closed: it folds once the pointer leaves. */
function unpinOwn(): void {
  if (pinnedByItself && !steps && !updateAsk) setPinned(false);
}

function settingsButton(): HTMLButtonElement {
  const node = button("btn-icon", "\u2699\uFE0E", () => void api.openSettings());
  node.title = t("island.settings");
  node.setAttribute("aria-label", t("island.settings"));
  return node;
}

/** One card at a time; the ones after it wait in view below. "Rule saved" stays a moment on top (#256). */
function cardsInView(): HTMLElement[] {
  const note = savedNote();
  const top = note ? [note] : [];
  const [first, ...rest] = snapshot.approvals;
  if (!first) return top;
  const card = first.questions.length > 0 ? questionCard(first, render) : approvalCard(first, mascot, render);
  return rest.length === 0 ? [...top, card] : [...top, card, nextUp(rest)];
}

function nextUp(rest: PendingApproval[]): HTMLElement {
  const node = el("div", "next-up");
  for (const approval of rest.slice(0, 3)) {
    const row = el("div", "next-row");
    row.append(agentIcon(approval.session.agent));
    // The agents without a glyph of their own share one: here its name tells them apart.
    if (!agentKnown(approval.session.agent)) row.append(el("span", "next-name", approval.session.agent));
    row.append(el("span", "next-text", approval.questions.length > 0 ? t("island.asks") : t("island.wants", approval.tool_name, approval.detail)));
    node.append(row);
  }
  if (rest.length > 3) node.append(el("div", "next-row next-more", t("island.more", rest.length - 3)));
  return node;
}

function panelContent(tabs: Tabs): HTMLElement[] {
  // The tabs (#255), under the cards: on the user's hover or click; a card alone shows them closed.
  if (!(hovered || pinned) && snapshot.approvals.length === 0) return [];
  const shown = view ?? { tab: "notices", list: false };
  const strip = tabStrip({
    order: tabs.order,
    info: tabs.info,
    view: shown,
    narrow: standing(),
    pick: pickTab,
    moved: (order) => {
      tabOrder = placed(tabOrder, order);
      void api.islandSetTabs(tabOrder).catch(() => { /* Unsaved: the order shown comes back next launch. */ });
    },
    // The drag goes on with the pointer out of the island: it stays open.
    held: () => setPinned(true),
    // Drawn again: the strip's order is the new one, and what came meanwhile shows.
    dropped: render,
  });
  // A ready update's pill at the end of the tabs' row (#265).
  const row = el("div", "tabs-row");
  row.append(strip, ...updatePills());
  return [...cardsInView(), row, ...(shown.list && tabs.order.includes(shown.tab) ? [tabList(shown.tab, tabs)] : [])];
}

/** What each tab holds now, and the tabs there (#255): worked out once per drawing. */
interface Tabs {
  order: IslandTab[];
  info: Map<IslandTab, TabInfo>;
  notices: ViewNotice[];
  reviews: { rows: ReviewRow[]; more: number };
  accounts: ReturnType<typeof shownAccounts>;
  cards: Watched[];
}

/** An Atlantis run's color, as its notices': red when something goes or fails, its turquoise while it plans or applies (#173). */
function planTone(plan: Plan | null): Tone {
  if (!plan || plan.stage === "locked") return "gray";
  if (plan.stage === "plan_failed" || plan.stage === "apply_failed" || (plan.stage === "planned" && plan.destroy > 0)) return "red";
  return "atlantis";
}

function tabsNow(): Tabs {
  const accounts = github?.enabled ? shownAccounts(github.accounts) : [];
  const notices = activeNotices();
  const reviews = reviewsNow();
  const cards = atlantisCards();
  if (cards.length > 0) atlantisSeen = true;
  const mine = accounts.flatMap((account) => account.summary.mine);
  const mineCount = accounts.reduce((n, { summary }) => n + Math.max(summary.mine_total, summary.mine.length), 0);
  const fresh = reviews.rows.filter((row) => row.fresh).map((): Tone => "blue");
  const info = new Map<IslandTab, TabInfo>([
    ["notices", { count: notices.length + Number(steps) + Number(updateAsk), tone: topTone(notices.map((n) => n.tone)) }],
    ["agents", { count: snapshot.sessions.length, tone: topTone(snapshot.sessions.map(toneOf)) }],
    ["prs", { count: reviews.rows.length + reviews.more + mineCount, tone: topTone([...fresh, ...mine.map(ownTone)]) }],
    ["atlantis", { count: cards.length, tone: topTone(cards.map((w) => planTone(w.pull.plan))) }],
  ]);
  // Only the tab of what is not used is left out: no GitHub, no Atlantis.
  const there: Record<IslandTab, boolean> = {
    notices: true,
    agents: true,
    prs: accounts.length > 0,
    atlantis: atlantisSeen,
  };
  return { order: tabOrder.filter((tab) => there[tab]), info, notices, reviews, accounts, cards };
}

/** The list of the tab shown (#255); an empty one shows the mascot asleep. */
function tabList(tab: IslandTab, tabs: Tabs): HTMLElement {
  const list = el("div", "tab-list");
  list.id = TAB_PANEL;
  list.setAttribute("role", "tabpanel");
  list.setAttribute("aria-labelledby", tabId(tab));
  list.append(...tabItems(tab, tabs));
  return list;
}

function tabItems(tab: IslandTab, tabs: Tabs): HTMLElement[] {
  if (tab === "agents") return agentItems(tabs.info.get(tab)?.count ?? 0);
  if ((tabs.info.get(tab)?.count ?? 0) === 0) return [tabEmpty(tab, mascot)];
  switch (tab) {
    case "notices": {
      const boxes = tabs.notices.length > 0 ? [noticeBoxes(tabs.notices, { act: actOn, clearAll, plan: goToCard, pull: pullByUrl, mine: ownPull, reviewer: reviewerOf, replier: replierOf, open: openLink, redraw: render, writer: atlantisWriter }, lit)] : [];
      return [...(updateAsk ? [updateQuestionBox()] : []), ...(steps ? [firstSteps()] : []), ...boxes];
    }
    case "prs":
      for (const row of tabs.reviews.rows) if (row.fresh) reviewsSeen.add(row.key);
      return [
        el("div", "tab-section", t("prs.review")),
        reviewRows(tabs.reviews.rows, tabs.reviews.more, openReview, { open: openLink, redraw: render, writer: atlantisWriter }),
        el("div", "tab-section", t("prs.mine")),
        ownRows(tabs.accounts, openLink, { open: openLink, redraw: render, writer: atlantisWriter }),
      ];
    case "atlantis":
      return [atlantisList(tabs.cards)];
  }
}

/** The Agents tab: the box to start a conversation (#263), over the ones at work now or every conversation on this computer (#262). */
function agentItems(count: number): HTMLElement[] {
  const just = justSession();
  // A message from the box with no conversation yet, at the top of either list until it has one.
  const pending = pendingRecords().map((record) => {
    const row = pendingRow(record, stopRequest);
    if (record.id === justSent) row.classList.add("agent-just");
    return row;
  });
  if (agentsView() === "all") {
    const live = new Map(snapshot.sessions.map((s) => [s.key.session_id, { tone: toneOf(s), label: stateLabel(s.state) }]));
    // A conversation opened: its history, in place of the list ("‹ All" goes back).
    openWaiting(render, askOpen());
    if (historyOpen()) return historyItems(live, mascot, () => {
      showNow();
      render();
    }, dismissReview, render);
    return [box(), viewSwitch(count, render), ...pending, ...allItems(live, render, just)];
  }
  const top = [box(), viewSwitch(count, render), ...pending];
  if (count === 0) return pending.length > 0 ? top : [...top, tabEmpty("agents", mascot)];
  return [
    ...top,
    ...byUrgency(snapshot.sessions, toneOf).map((session) => {
      const tone = toneOf(session);
      const ago = waited(new Date(session.last_event_ms).toISOString());
      const row = agentRow(session, agentTag(session, tone, sessionLabel(session)), tone, ago, () => acknowledgeSession(session));
      if (session.key.session_id === just) row.classList.add("agent-just");
      if (session.helpers.length === 0) return row;
      const group = el("div", `agent-group tone-${tone}`);
      group.append(row, helperRows(session, sessionKey(session), mascot, render));
      return group;
    }),
  ];
}

/** The box, with the folders the agents at work are in to pick from. */
function box(): HTMLElement {
  const folders = [...new Set(snapshot.sessions.map((s) => s.cwd).filter((c): c is string => Boolean(c)))];
  return askBox(requestsView(), folders);
}

/** Stop on a request: one waiting leaves the queue; one running ends. */
function stopRequest(id: string): void {
  void api.requestsStop(id).catch(() => { /* It ends on its own, or with Ferlo. */ });
}

/** A reviewer's points set aside: its notice goes too. */
function dismissReview(id: string): void {
  requestNotices.delete(`request-review:${id}`);
  void api.requestsDismissReview(id).catch(() => { /* It stays: a later click tries again. */ });
}

/** The Atlantis tab (#173): a card per pull request, one open. */
function atlantisList(cards: Watched[]): HTMLElement {
  // A pick that left the list falls back to the first card; "" keeps them all closed.
  const open = focus === "" ? null : cards.some((w) => w.pull.url === focus) ? focus : (cards[0]?.pull.url ?? null);
  const list = el("div", "atl-cards");
  const actions = {
    open: openLink,
    toggle: (url: string) => {
      focus = url === open ? "" : url;
      render();
    },
    redraw: render,
    writer: atlantisWriter,
  };
  for (const watched of cards) list.append(atlantisCard(watched, watched.pull.url === open, actions));
  return list;
}

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
type Size = { width: number; height: number };
/** The island easing between two sizes, and where it is going. */
let morph: { animation: Animation; from: Size; to: Size } | undefined;
/** Bumped by every fit: a newer one takes over a morph mid-way. */
let fitTurn = 0;
/** The size last fitted; none yet: the first fit shows the island at once. */
let lastFit: Size | undefined;
/** The size last asked of the window: the asks run in order, so it ends there. */
let asked: Size | undefined;
/** Asks not answered yet: until then the window may still pass through each. */
const asking: Size[] = [];
async function fitWindow(size: Size): Promise<void> {
  asked = size;
  asking.push(size);
  try {
    if (WINDOWS) await placeInTurn(size);
    else await api.islandFit(size.width, size.height);
  } finally {
    asking.splice(asking.indexOf(size), 1);
  }
}

/**
 * WebView2 draws the page at a new window size some frames after the window
 * took it, and meanwhile the old page shows from the window's new top-left
 * corner (#301). In a bottom corner that corner moves up or left, and the
 * island hanging from the bottom would show out of its place: it is hidden
 * until the page has the new size. The grip held there changes the window
 * only when held and let go.
 */
const WINDOWS = /Windows/.test(navigator.userAgent);
/** On Windows the asks run one after the other: one that hides the island first is never overtaken. */
let fits: Promise<void> = Promise.resolve();
/** The size the window took last; none yet. */
let windowSize: Size | undefined;
/** Asks under way that hide the island: it shows again when the last ends. */
let hiding = 0;

/** A frame drawn, or a moment if frames have stopped (a hidden window). */
const frame = (): Promise<void> => new Promise((resolve) => {
  requestAnimationFrame(() => resolve());
  setTimeout(resolve, 50);
});

/** The page has the size asked, or long enough passed: the screen may have bounded the window. */
function resized(to: Size): Promise<void> {
  return new Promise((resolve) => {
    const done = (): void => {
      window.removeEventListener("resize", check);
      clearTimeout(timer);
      resolve();
    };
    // Within a point: a fractional scale rounds the window to whole pixels.
    const check = (): void => {
      if (Math.abs(window.innerWidth - to.width) <= 1 && Math.abs(window.innerHeight - to.height) <= 1) done();
    };
    const timer = setTimeout(done, 250);
    window.addEventListener("resize", check);
    check();
  });
}

function placeInTurn(to: Size): Promise<void> {
  const turn = fits.then(() => placeWindow(to));
  fits = turn.catch(() => { /* The next ask runs anyway. */ });
  return turn;
}

async function placeWindow(to: Size): Promise<void> {
  // A later ask came while this one waited: the window goes there instead.
  if (to !== asked) return;
  const from = windowSize;
  if (from === undefined || !cornerMoves(position, from, to)) {
    await api.islandFit(to.width, to.height);
    windowSize = to;
    return;
  }
  if (hiding++ === 0) root.style.opacity = "0";
  try {
    // Hidden on screen before the window moves; shown once the page is drawn at its new size.
    await frame();
    await frame();
    await api.islandFit(to.width, to.height);
    windowSize = to;
    await resized(to);
    await frame();
    await frame();
  } finally {
    if (--hiding === 0) root.style.opacity = "";
  }
}

const fitSize = (rect: { width: number; height: number }): Size => ({
  width: Math.ceil(rect.width),
  // The box open, the list under it (#263), may take more; a reply under its history too.
  height: Math.min(shownSize()[1] + (document.querySelector(".ask, .hist-reply") ? TALL_EXTRA : 0), Math.ceil(rect.height)),
});
/** The last fit held the fan (#86): the next one does not ease from it. */
let fanFit = false;
/** What the window holds: the island, and the fan out of it when it is there. */
function drawnRect(): { width: number; height: number } {
  const island = root.getBoundingClientRect();
  const fan = root.querySelector(".ask-fan")?.getBoundingClientRect();
  fanFit = fan !== undefined;
  if (!fan) return island;
  return {
    width: Math.max(island.right, fan.right) - Math.min(island.left, fan.left),
    height: Math.max(island.bottom, fan.bottom) - Math.min(island.top, fan.top),
  };
}
const sameSize = (a: Size, b: Size): boolean => a.width === b.width && a.height === b.height;
const holds = (a: Size, b: Size): boolean => a.width >= b.width && a.height >= b.height;
/** What the island shows before a redraw: measured only while it eases. */
const sizeBefore = (): Size | undefined => (morph ? fitSize(drawnRect()) : lastFit);

/** An ease under way stops where it is, and does not fit the window when it would have ended. */
function stopMorph(): void {
  fitTurn++;
  morph?.animation.cancel();
  morph = undefined;
  root.classList.remove("island--morphing");
}

/**
 * Size the window to what is drawn, so no invisible area eats clicks. A
 * change of size eases (#118): the window first grows to hold both sizes,
 * the island eases from `before` to its new size (its content already laid
 * out at the final width, so nothing rewraps), and the window then shrinks
 * to fit. A redraw that keeps the destination (an agent event mid-way)
 * carries on from where the ease was. Nothing animates at rest.
 */
async function fitWindowToContent(before: Size | undefined, fade: boolean): Promise<void> {
  if (heldInCorner()) {
    // The size held shows at once.
    stopMorph();
    // The let-go eases from the size shown.
    lastFit = fitSize(drawnRect());
    return;
  }
  const turn = ++fitTurn;
  const running = morph;
  const elapsed = running?.animation.currentTime;
  const started = running?.animation.startTime;
  running?.animation.cancel();
  morph = undefined;
  root.classList.remove("island--morphing");
  const to = fitSize(drawnRect());
  const carryOn = running !== undefined && sameSize(running.to, to) && typeof elapsed === "number";
  const from = carryOn ? running.from : before;
  if (from === undefined || reducedMotion.matches || sameSize(from, to)) {
    lastFit = to;
    await fitWindow(to);
    return;
  }
  const inner = root.firstElementChild?.getBoundingClientRect().width ?? to.width;
  root.style.setProperty("--morph-inner", `${inner}px`);
  root.classList.add("island--morphing");
  const animation = root.animate(
    [{ width: `${from.width}px`, height: `${from.height}px` }, { width: `${to.width}px`, height: `${to.height}px` }],
    { duration: MORPH_MS, easing: "cubic-bezier(0.32, 0.72, 0, 1)", fill: "both" },
  );
  const grown = { width: Math.max(from.width, to.width), height: Math.max(from.height, to.height) };
  // Held where it is until the window can show the new size. A window that
  // holds it already (a fold, a redraw mid-way), and is not on its way to a
  // smaller size, lets it run on: every hold costs a frame, and busy agents
  // redraw many times in one ease (#171).
  const ready =
    asked !== undefined &&
    holds(asked, grown) &&
    asking.every((size) => holds(size, grown)) &&
    holds({ width: window.innerWidth, height: window.innerHeight }, grown);
  if (!ready) animation.pause();
  // A new ease stands still for a frame before it moves: on the same start
  // it goes on as if it had never stopped.
  if (carryOn && ready && typeof started === "number") animation.startTime = started;
  else if (carryOn) animation.currentTime = elapsed;
  morph = { animation, from, to };
  // Opening or folding, the new content comes in softly (it goes with its
  // nodes on the next render); a redraw of what is shown must not blink.
  if (fade) {
    for (const child of root.children) {
      child.animate([{ opacity: 0 }, { opacity: 1 }], { duration: MORPH_MS * 0.7, delay: MORPH_MS * 0.15, easing: "ease-out", fill: "backwards" });
    }
  }
  try {
    if (!ready) {
      await fitWindow(grown);
      // The page learns its new size a frame or so after the window: easing
      // before that would push the island off its edge for a frame.
      for (let i = 0; i < 3 && (window.innerWidth < grown.width || window.innerHeight < grown.height); i++) {
        await new Promise(requestAnimationFrame);
      }
      if (turn !== fitTurn) return;
      animation.play();
    }
    await animation.finished;
  } catch {
    // Cancelled by a newer change, which then owns the window; or the IPC
    // failed, and the island must not stay held at its old size.
    if (turn !== fitTurn) return;
  }
  if (turn !== fitTurn) return;
  animation.cancel();
  morph = undefined;
  lastFit = to;
  root.classList.remove("island--morphing");
  await fitWindow(to).catch(() => { /* The next redraw fits it again. */ });
}

// ---------------------------------------------------------------------------
// First steps (#264)

const stepsNow = (): Steps => ({ mascot, hooks: hooksInstalled, claude: onboarding, updates, updatesError, github });
const allDone = (): boolean => {
  const [done, of] = stepsDone(stepsNow());
  return done === of;
};

/** The box, drawn with what is done now; all done, it goes a moment later and the mascot is glad. */
function firstSteps(): HTMLElement {
  if (allDone() && stepsTimer === undefined) {
    stepsTimer = window.setTimeout(() => {
      stepsTimer = undefined;
      // A status that came meanwhile (the updates' own, say) may have left a step to do: then it stays.
      if (allDone()) closeSteps();
      else render();
    }, STEPS_DONE_MS);
    greet();
  }
  return stepsBox(stepsNow(), {
    // Read on your click: the island stays open while you do (#173).
    review: () => {
      pinByClick();
      void openOnboarding();
    },
    install: (token) => void installHooks(token),
    cancel: () => {
      onboarding = { phase: "closed" };
      render();
    },
    answer: (enabled) => void answerUpdates(enabled),
    settings: (at) => void api.openSettings(at).catch(() => { /* The step stays; Settings → Overview has it too. */ }),
    later: closeSteps,
  });
}

function closeSteps(): void {
  window.clearTimeout(stepsTimer);
  stepsTimer = undefined;
  steps = false;
  onboarding = { phase: "closed" };
  unpinOwn();
  render();
}

async function refreshHooksStatus(): Promise<void> {
  try {
    hooksInstalled = (await api.hooksStatus()).installed;
  } catch {
    hooksInstalled = null; // unknown: do not nag
  }
}

async function openOnboarding(): Promise<void> {
  try {
    const preview = await api.hooksPreview();
    if (preview.changes) onboarding = { phase: "review", preview };
    else {
      // Nothing to add: the hooks are there (put there outside Ferlo, or after the status was read).
      hooksInstalled = true;
      onboarding = { phase: "closed" };
    }
  } catch (error) {
    onboarding = { phase: "error", message: String(error) };
  }
  render();
}

/** A double click on "Install" ran it twice: the second, on a file the first had changed, failed. */
let installing = false;

async function installHooks(token: string): Promise<void> {
  if (installing) return;
  installing = true;
  try {
    const result = await api.hooksInstall(token);
    onboarding = { phase: "done", backupPath: result.backup_path };
    hooksInstalled = true;
  } catch (error) {
    onboarding = { phase: "error", message: String(error) };
  } finally {
    installing = false;
  }
  render();
}

// ---------------------------------------------------------------------------
// Updates

async function answerUpdates(enabled: boolean): Promise<void> {
  try {
    await api.updatesSetEnabled(enabled);
    updatesError = null;
  } catch (error) {
    updatesError = String(error);
  }
  render();
}

async function startUpdate(now: boolean): Promise<void> {
  try {
    await api.updatesStart(now);
  } catch {
    // Only refused over a card, and the pill is not offered then.
  }
}

// ---------------------------------------------------------------------------

async function start(): Promise<void> {
  listenForDrags();
  listenForResizes();
  let awayChanged = false;
  await listen<ReplyTurn>(REPLY_EVENT, ({ payload }) => replyTurn(payload));
  await listen<boolean>(AWAY_EVENT, ({ payload }) => {
    awayChanged = true;
    away = payload;
    // Back to what came meanwhile: a napping mascot wakes for it (#145).
    if (!away && (cardWhileAway || kept.size > 0)) stir();
    if (away) {
      // The notch is drawn once more without the phrase, then waits. An
      // island left open by a click folds: open, every event redraws it (#51).
      quiet();
      awayDrawn = false;
      if (pinned) {
        setPinned(false);
        window.clearTimeout(hideTimer);
        hideTimer = undefined;
        hovered = false;
      }
    } else if (cardWhileAway) {
      cardWhileAway = false;
      // Back with an agent waiting: its card comes first, and rings once (#157).
      if (snapshot.approvals.length > 0 && soundReady) playSound("amber");
    }
    // Back: the first steps that waited for somebody to look open now (#264).
    if (!away && stepsOwed && revealed) reveal();
    render();
  });
  // Before any notice is heard: one that comes while nobody looks is kept (#157).
  const awayAtLaunch = await api.awayNow().catch(() => false);
  if (!awayChanged) away = awayAtLaunch;
  // The island starts hidden (index.html) and appears once this launch's
  // opening screen goes (#152); the event can come before the answer. That
  // screen waits for a click, a minute at most (#192), and Rust closes it
  // within 100 s of opening it (`splash_waits` in main.rs) if its page does
  // not: never hidden past that, whatever it does.
  let openingDone = false;
  await listen<boolean>(OPENING_CLOSED_EVENT, ({ payload: landed }) => {
    openingDone = true;
    // The opening's own way out ran (the assembly shrank toward the island, or the arrival's car
    // drove off, #265): it lands here (#192), and its mascot smiles (#264).
    if (landed && !revealed) {
      document.body.classList.add("arrive");
      window.setTimeout(() => {
        document.body.classList.remove("arrive");
        // Landed: the first steps open now (#264).
        if (stepsOwed) reveal();
      }, 800);
      window.setTimeout(greet, 350);
    }
    reveal();
  });
  const { shown: opening, first } = await api.openingShown().catch(() => ({ shown: false, first: false }));
  stepsOwed = first;
  if (!opening || openingDone) reveal();
  else window.setTimeout(reveal, 110_000);
  let githubChanged = false;
  await listen<GithubStatus>(GITHUB_EVENT, (event) => {
    githubChanged = true;
    // A redraw under the pointer can lose a click: only for a change.
    const same = githubShown(github) === githubShown(event.payload);
    github = event.payload;
    // A review sent leaves with its request (#91); a reply, with its comment (#261).
    keepReviews(reviewsAsked());
    keepReplies(repliesRead());
    if (!same) render();
  });
  let photosChanged = false;
  await listen<Record<string, string>>(GITHUB_PHOTOS_EVENT, (event) => {
    photosChanged = true;
    setPhotos(event.payload);
    render();
  });
  // Settings' Update and restart over the island's conversations: the island asks (#265).
  await listen(UPDATE_ASK_EVENT, askBeforeUpdating);
  // What's new's "See where it is" (#265): open on that tab, as a click would, but without the keys.
  await listen<IslandTab>(ISLAND_SHOW_EVENT, ({ payload }) => {
    if (!ISLAND_TABS.includes(payload)) return;
    // A fan out would keep the island closed over the tab; a pin the fan made would be let go with it.
    closeFan();
    pinnedByBox = false;
    setPinned(true);
    // The user's now: the update question or the first steps closing no longer let it go.
    pinnedByItself = false;
    pickTab(payload);
  });
  let updatesChanged = false;
  await listen<UpdateStatus>(UPDATES_EVENT, (event) => {
    updatesChanged = true;
    updates = event.payload;
    render();
  });
  await listen<HooksStatus>(HOOKS_EVENT, (event) => {
    hooksInstalled = event.payload.installed;
    render();
  });
  let islandChanged = false;
  await listen<IslandPrefs>(ISLAND_PREFS_EVENT, ({ payload }) => {
    islandChanged = true;
    applyLook(payload);
    // Not while the grip is held: the size it drags is the one shown.
    const size = payload.size ?? OPEN_SIZE;
    if (!resizing && (size[0] !== openSize[0] || size[1] !== openSize[1])) {
      openSize = size;
      applySize();
      render();
    }
    if (payload.working !== workingLook()) {
      setWorkingLook(payload.working);
      render();
    }
    if (payload.box_layout !== askLayout()) {
      const fanning = fanOpen();
      setAskLayout(payload.box_layout);
      if (fanning && !fanOpen()) setPinned(false);
      render();
    }
    setSoundPrefs(payload);
    joinNotices = payload.join_notices;
    setLively(payload.lively);
    const relabel = payload.language !== language();
    setLanguage(payload.language);
    if (relabel) {
      // Notices kept from before carry their phrase: made again in this language.
      for (const map of [unseen, kept, awaySummary, requestNotices]) for (const [key, view] of map) map.set(key, view.again());
    }
    const resized = setMascotSize(payload.mascot_size);
    const reordered = payload.tabs.join() !== tabOrder.join();
    tabOrder = fullOrder(payload.tabs);
    if (!relabel && !resized && !reordered && mascot === payload.mascot && position === payload.position) return;
    draggable = payload.drags;
    mascot = payload.mascot;
    // The camera is only on top; Rust's word on it comes apart from this one.
    if (payload.position !== "top" && cutout) setCutout(null);
    position = payload.position;
    render();
  });
  let cutoutChanged = false;
  await listen<IslandCutout | null>(ISLAND_CUTOUT_EVENT, ({ payload }) => {
    cutoutChanged = true;
    setCutout(payload);
    render();
  });
  await listen<boolean>(HOVER_EVENT, (event) => setHovered(event.payload));
  await listen<Gaze>(GAZE_EVENT, ({ payload }) => onGaze(payload));
  await listen(OUTSIDE_CLICK_EVENT, foldAway);
  // Windows / Linux: the island only learns of an outside click if it had focus.
  window.addEventListener("blur", foldAway);
  // Esc puts the fan away (#86), and folds an island a click kept open (#255); the box has its own.
  // In an island a click keeps open, ← → go through its tabs (#255): with the focus on no
  // control (a click focuses none on macOS), or on a tab, whose strip handles them itself.
  document.addEventListener("keydown", (event) => {
    if (event.defaultPrevented) return;
    // ↵ and esc answer the card a click went to (#256), before esc folds the island;
    // the box and the fan, open, keep their keys.
    const inView = root.querySelector<HTMLElement>(".permission")?.dataset.card ?? null;
    if (!askOpen() && !fanOpen() && cardKey(event, inView)) return;
    const loose = event.target === document.body || event.target === document.documentElement;
    if ((event.key === "ArrowLeft" || event.key === "ArrowRight") && loose && pinned && view && !root.querySelector(".ask") && !fanOpen()) {
      const strip = root.querySelector<HTMLElement>(".tabs");
      const tab = strip ? keyedTab(strip, view.tab, event.key) : null;
      if (tab) {
        event.preventDefault();
        pickTab(tab);
      }
      return;
    }
    // Esc held down folds nothing more: its first press may have denied a card.
    if (event.key !== "Escape" || event.isComposing || event.repeat) return;
    if (fanOpen()) {
      event.preventDefault();
      closeFan();
      setPinned(false);
      render();
      return;
    }
    // A field's Esc is its own (a question's free answer); the box's, in it, too.
    if (!pinned || (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]"))) return;
    event.preventDefault();
    // In a conversation's history, Esc closes its reply's menu, then goes back to the list (#262).
    if (view?.tab === "agents" && agentsView() === "all" && historyOpen()) {
      if (!replyEscape()) closeHistory();
      render();
      return;
    }
    // In All, a question, a "…" open or "Select" goes first.
    if (view?.tab === "agents" && agentsView() === "all" && allEscape()) {
      render();
      return;
    }
    // Then the box open over the list (#263), what you wrote kept; out of sight (another tab), it closes with the island.
    if (askOpen()) {
      const inSight = root.querySelector(".ask") !== null;
      closeAsk();
      if (inSight) {
        render();
        return;
      }
    }
    setPinned(false);
    hovered = false;
    render();
  });
  // A click that moves about the island (its background, a tab, the PRs button, a conversation
  // opened, its older messages, its reply's field) keeps it open until a click outside (#255); one that does
  // something (an answer, a link, the mascot's box) leaves it as it was, and the keyboard where it is.
  root.addEventListener("click", (event) => {
    const control = event.target instanceof Element ? event.target.closest("button, a, input, textarea, select, [role=button], .mascot, .brand-dot") : null;
    const took = !control || control.matches(".tab, .btn-pr, .conv-title, .hist-back, .hist-earlier, .convs-act, .hist-reply .box-field") ? pinByClick() : false;
    // A click that took the keys gives ↵ and esc to the card it went to (#256); any other takes them away.
    armCard(took ? event : null);
  }, { capture: true });
  // As does any click in the window past the island, or of another button anywhere (#256).
  window.addEventListener("click", (event) => {
    if (!(event.target instanceof Node && root.contains(event.target))) armCard(null);
  }, { capture: true });
  for (const type of ["auxclick", "contextmenu"] as const) window.addEventListener(type, () => armCard(null), { capture: true });
  // A click beside the fan, in the window it widened (#86): the fan goes.
  document.body.addEventListener("click", (event) => {
    if (!fanOpen() || !(event.target instanceof Element) || !event.target.isConnected) return;
    if (event.target.closest(".ask-puck") || root.firstElementChild?.contains(event.target)) return;
    closeFan();
    setPinned(false);
    render();
  });
  document.documentElement.addEventListener("mouseenter", () => setHovered(true));
  document.documentElement.addEventListener("mouseleave", () => setHovered(false));
  let snapshotChanged = false;
  // A terminal from before a reload has no box to show it: it ends (ADR 0006, 13).
  void api.terminalReset().catch(() => { /* It ends with Ferlo. */ });
  setFieldHooks(render);
  // Approve… or Request changes… clicked: the island stays open on it until a click outside (#91).
  setReviewHooks(render, () => setPinned(true));
  setReplyHooks(render, () => setPinned(true));
  setAskHooks(render, (id) => {
    // Sent: the island stays open on the list, the new conversation outlined in it (#263), until a click elsewhere.
    pinnedByBox = false;
    justSent = id;
    staleAll();
    view = { tab: "agents", list: true };
    userOpen = true;
  }, showBox);
  await listen<RequestsView>(REQUESTS_EVENT, ({ payload }) => {
    setRequestsView(payload);
    // All reads again until it lists the conversation just started, so it comes at its top (#263): once it has one (waiting its turn, it has none), and not once it ended.
    const record = justSent ? requestById(justSent) : undefined;
    if (record?.session && record.state === "running" && !isListed(record.session)) staleAll();
    render();
  });
  await listen<RequestRecord>(REQUEST_DONE_EVENT, ({ payload }) => {
    // Its conversation is written by now: All reads once more, past the last event that asked it to; its history, if open.
    const session = payload.session ?? chatOf(payload.id)?.session;
    if (payload.id === justSent && session) staleAll();
    if (session) staleHistory(payload.agent === "claude-code" ? "claude" : "codex", session);
    else if (payload.state === "failed") failedAlone.set(payload.id, payload);
    const view = doneNotice(payload);
    if (view) {
      requestNotices.set(view.key, view);
      requestSpoken.push(view);
    }
    render();
  });
  await listen<RequestRecord>(REQUEST_REVIEW_EVENT, ({ payload }) => {
    const view = reviewNotice(payload);
    if (!view) return;
    requestNotices.set(view.key, view);
    requestSpoken.push(view);
    render();
  });
  await listen<string>(REQUEST_UNANSWERED_EVENT, ({ payload }) => {
    const record = requestById(payload);
    if (!record) return;
    const view = unansweredNotice(record);
    requestNotices.set(view.key, view);
    requestSpoken.push(view);
    render();
  });
  void api.requestsView().then((view) => {
    setRequestsView(view);
    render();
  }).catch(() => { /* The box and the replies wait for the first request's view. */ });
  await listen<Snapshot>(STATE_EVENT, (event) => {
    snapshotChanged = true;
    snapshot = event.payload;
    render();
  });
  const [initialSnapshot] = await Promise.all([api.snapshot(), refreshHooksStatus(), api.githubStatus().then((value) => { if (!githubChanged) github = value; }).catch(() => { /* GitHub is optional. */ }), api.githubPhotos().then((urls) => { if (!photosChanged) setPhotos(urls); }).catch(() => { /* Initials meanwhile. */ }), api.updatesStatus().then((value) => { if (!updatesChanged) updates = value; }).catch(() => { /* Without a status the first steps leave updates out until the next event. */ }), api.islandPrefs().then((value) => { if (!islandChanged) { applyLook(value); openSize = value.size ?? OPEN_SIZE; applySize(); setAskLayout(value.box_layout); setWorkingLook(value.working); setMascotSize(value.mascot_size); tabOrder = fullOrder(value.tabs); ({ mascot, position, drags: draggable, join_notices: joinNotices } = value); setSoundPrefs(value); setLively(value.lively); setLanguage(value.language); } }).catch(() => { /* Keep the island defaults. */ }), api.islandCutout().then((value) => { if (!cutoutChanged) setCutout(value); }).catch(() => { /* Keep the regular layout. */ })]);
  if (!snapshotChanged) snapshot = initialSnapshot;
  render();
  soundReady = true;
  // What came while Cortex was closed may be in already (#157).
  if (summaryOwed) render();
}

void start();
