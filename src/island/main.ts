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
  type DayEntry,
  type Gaze,
  GITHUB_EVENT,
  ANALYSIS_EVENT,
  CLEANUP_EVENT,
  type CleanupView,
  type CleanupWarning,
  MUSIC_EVENT,
  MUSIC_SITE_EVENT,
  type MusicSite,
  type MusicView,
  type AnalysisView,
  GITHUB_PHOTOS_EVENT,
  type GithubNotice,
  githubShown,
  type GithubStatus,
  HOVER_EVENT,
  type HooksStatus,
  ISLAND_CUTOUT_EVENT,
  JIRA_EVENT,
  type JiraItem,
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
  type TaskLink,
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
import { agentRow, agentWords, approvalCard, armCard, cardKey, cardLine, cardsOutOfSight, pruneSelections, questionCard, savedNote, stateLabel } from "./cards/cards";
import { keepReviews, setReviewHooks } from "./github/approve";
import { heldReplies, keepReplies, letGo, replyTurn, setReplyHooks } from "./github/reply";
import { photoKey, setPhotos } from "./github/faces";
import { shownAccounts } from "./github/github";
import { setAnalyses } from "./github/analysis";
import { whoButton, whoPanel } from "./github/people";
import { endedByDay } from "./github/ended";
import { endedRows, ownRows, type PullActions, quietRows, reviewRows } from "./github/pulls";
import { agentIcon, agentKnown, agentName, agentTag, byStart, byUrgency, rank, sessionKey, sessionTone, type Tone, topTone } from "./notch";
import { greet, livelyMascot, onGaze, poke, react, setBusy, setLively, setReading, stir } from "./mascot/lively";
import { litColors, litNow, readingNow, refreshSigns, setWorkHooks, setWorkingLook, signsKey, workingLook, workNodes } from "./working";
import { helperRows } from "./helpers/helpers";
import { agentDetail, type BoxActions, noticeBox } from "./notices/boxes";
import { happenedNow, newsCount } from "./home/count";
import { dayKey, dayNow, happened, keepDone, loadDay, sawDay } from "./home/day";
import { type Glance, glances, happenedRows, homeClosed, homeHead, homeKey, waitingRows } from "./home/home";
import { musicBars, musicDrawn, musicFoot, musicItems, musicKey, musicOpened, musicPicked, musicRow, musicSays, musicThere, setMusic, setMusicPrefs, setMusicSite, whenMusicChanges } from "./music/music";
import { cleanupEscape, cleanupItems, cleanupOpened, cleanupSays, cleanupTab, cleanupWarned, setCleanup, setCleanupPrefs, warnedLine } from "./cleanup/cleanup";
import { foldJira, type JiraActions, jiraAsking, jiraBusy, jiraCard, jiraCardId, jiraDrawn, jiraItems, jiraKey, jiraLine, jiraOpened, jiraPuck, jiraSays, jiraTelling, jiraTold, jiraUp, jiraWaits, sawJira, setJira } from "./jira/jira";
import { botBalloon, botDoing, botRow, botSign } from "./jira/live";
import { closeHistory, historyDrawn, historyItems, historyOpen, keepFocus, staleHistory } from "./history/history";
import { replyEscape } from "./history/reply";
import { allEscape, allItems, agentsView, isListed, openListed, openWaiting, showNow, staleAll, viewSwitch } from "./history/list";
import { fieldComposing, fieldsDrawn, setFieldHooks } from "./notices/field";
import { setSettingsHooks, settingsAt, settingsEscape, settingsList, settingsNode, settingsPicking, settingsShown } from "./settings/settings";
import { act, agentNotice, CRASH, crashNotice, facedBy, githubNotice, isAtlantis, joinKind, noticeLine, type Phrase, sayLine, type ViewNotice } from "./notices/notices";
import { arrive, type Arrivals, covered, drawn, EMPTY, ends, members, next as moveOn } from "./notices/arrivals";
import { type Onboarding, type Steps, stepsDone } from "./steps/count";
import { stepsBox } from "./steps/steps";
import { isReview, reviewOrder, type ReviewRow, waited } from "./github/reviews";
import { chatOf, doneNotice, failureText, pendingRecords, pendingRow, requestById, requestsView, reviewNotice, runningChats, setRequestsView, unansweredNotice } from "./conversations/conversations";
import { openShell, setShellHooks, shellDrawn, shellItems, shellLive, shellOpened } from "./box/shell";
import { updatePill, updateQuestion } from "./updates/updates";
import { cornerMoves } from "./fit/fit";
import { type Need, needsOf, pullOf, waits } from "./needs/needs";
import { type Line, peek, turn, turns, waitingBadge } from "./pill/pill";
import { watchPress } from "./press";
import { keepSelection } from "./selection";
import { dueTasks, loadTasks, nowHere, type SeenTask, tasksFailed, tasksNow, tasksStale } from "./tasks/store";
import { closeTask, openTask, setDone, type TaskActions, taskItems, taskRow, tasksClosed } from "./tasks/tasks";
import { foldReminders, inSight, reminderCard, reminderKey, reminderLine, reminderTones, reminderUp, ringReminder, setTaskPrefs, settleSeen, told } from "./tasks/reminder";
import { TONE } from "./tasks/words";
import { type Section, sectionEmpty, sidebar, sideDragging, type SideItem } from "./side/side";
import { SIDE_MIN, SIDE_NORMAL } from "./side/width";

/** The open island as it comes: `OPEN_SIZE` in cortex-core's placement. */
const OPEN_SIZE: [number, number] = [660, 600];
/** The open island's padding above and below what it holds (side.css). */
const OPEN_PADDING = 24;
/** `MAX_OPEN` in cortex-core's placement: the grip drags it this large at most, the screen first. */
const MAX_OPEN = 1600;
/** The open island's size, as its grip left it (#221) or as it comes. */
let openSize: [number, number] = OPEN_SIZE;
/** How long the island takes to open or fold: the `--island` time in tokens.css (#244). */
const MORPH_MS = 360;
/** How long the pointer must be gone before the peek folds. */
const HIDE_DELAY_MS = 350;
/** How long each thing that waits stays on the pill, with more than one. */
const TURN_MS = 2600;
/** How long the section picked last is the one the island opens on. */
const PICKED_MS = 10 * 60_000;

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
/** A new install's first steps (#264): on Home until "Later", or all done. */
let steps = false;
/** A new install, told by Rust: the first steps open once the opening goes and somebody looks. */
let stepsOwed = false;
/** The island opened itself (the first steps, #264; the update's question asked from Settings, #265): once they close, it lets go. */
let pinnedByItself = false;
/** The question before updating over the island's conversations (#265), on top of Home until answered or the island folds. */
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
/** GitHub notices marked done, on disk too (#305); forgotten once the notice goes, so its return is news. */
const seenNotices = new Set<string>();
/** Each account's GitHub notices already there; an account's first answer is not news. */
const knownNotices = new Map<string, Set<string>>();
/** The notices of each account hidden since: what was marked done of them stays so until it is shown again. shortcut: only while Ferlo runs; on disk, if a restart in between bothers. */
const hiddenNotices = new Map<string, Set<string>>();
/** The notices each account's last answer had turned off (#260): turned back on, what stood is not news. */
const offBefore = new Map<string, readonly NoticeSwitch[]>();
/** And the notices your choice of who tells kept quiet in it (#308): told again, they are no news either. */
const hushedBefore = new Map<string, ReadonlySet<string>>();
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
/** The JiraBot's balloon goes then (#313). */
let botTimer: number | undefined;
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
/** Something came while nobody was looking, or while Ferlo was closed. */
let cameAway = false;
/** Back, and something came: one soft sound and the mascot's jump are owed. */
let welcomeOwed = false;
/** Requests asked from the island that ended or waited (#86): standing until clicked. */
const requestNotices = new Map<string, ViewNotice>();
/** Requests that failed before their agent started a conversation, whole as they ended (#263): the view shortens older ones, or no longer has them. */
const failedAlone = new Map<string, RequestRecord>();
/** The ones that just came: spoken once, as a session's change of state is. */
const requestSpoken: ViewNotice[] = [];
/** A card came while nobody was looking: its sound rings once somebody is back. */
let cardWhileAway = false;
/** The opening screen went: the island is in sight. */
let revealed = false;
/** The notch was drawn once since nobody is looking; it then waits as it is. */
let awayDrawn = false;
/** Opened by a click: open until a click outside (#173). */
let pinned = false;
/** The request the box just sent (#263): its conversation is outlined in the list until the box opens again or the island folds. */
let justSent: string | null = null;
/** The section the open island shows; `null` while it is closed (the pill, the peek, a card). */
let view: Section | null = null;
/** The card a line led to: it goes before the ones that came earlier. */
let cardFirst: string | null = null;
/** The card on top as last drawn in Agents: another one comes into view. */
let cardOnTop: string | null = null;
/** The section just changed: it comes in once, softly. */
let entering = false;
/** The section picked last, and when: the island opens on it for ten minutes. */
let picked: { section: Section; at: number } | null = null;
/** What a click led to, by its key or its address: lit for a moment where it is, and scrolled to once. */
let lit = new Set<string>();
let litAt = 0;
let scrollToLit = false;
/** As the `lit` animation lasts in side.css. */
const LIT_MS = 1800;
/** The pull request open in PRs, by its address. */
let prOpen: string | null = null;
/** It just opened there: it comes into view whole. */
let scrollToPull = false;
/** A line of Home, or a task, led here: "‹ Home" goes back. */
let cameFrom: "notices" | "tasks" | null = null;
/** When Home was last drawn since the island opened: what it showed is not new the next time. */
let homeAt: number | null = null;
/** Just marked done: Undo brings it back for a moment; `end`, once it cannot. `closed`: on the closed island, from a reminder's card. */
let undo: { say: string; back: (() => void) | undefined; end: () => void; timer: number; closed: boolean } | null = null;
const UNDO_MS = 4500;
/** The sidebar's width, as its line left it. */
let sideNow = SIDE_NORMAL;
/** The pill's lines take turns. */
let turnTimer: number | undefined;
/** Atlantis was seen on a pull request: its section stays while Ferlo runs. */
let atlantisSeen = false;
/** The Atlantis card open: its pull request's URL; "" once the user closed it. */
let focus: string | null = null;
/** The card just picked comes into view once drawn. */
let scrollToFocus = false;
/** The Atlantis section's pull requests, worked out once per render. */
let atlantisNow: Watched[] = [];
/** How many of them run now: the sign's number. */
let atlantisRuns = 0;
/** Ticks the running clocks while they are in sight (#173). */
let clockTimer: number | undefined;
/** Review requests that came as news: NEW in PRs until opened or seen there (#179). */
const arrived = new Set<string>();
/** The new ones PRs showed: once the island folds, they are not new anymore. */
const reviewsSeen = new Set<string>();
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
 * How the island is drawn: folded to its pill; the pill with a peek under it,
 * while the pointer is over it; the pill grown into a card, when an agent is
 * stopped on one; or open, its sidebar and a section, on a click. The fan
 * comes out of the folded pill, under the pointer too (#86).
 */
type Mode = "folded" | "peek" | "card" | "open";
function modeNow(): Mode {
  if (view !== null && (pinned || hovered)) return "open";
  if (!nothingWaits() || savedNote() || undo?.closed) return "card";
  if (fanOpen()) return "folded";
  // An agent's card first; with nobody looking, it waits for them (#307).
  if (!away && snapshot.approvals.length === 0 && (jiraUp() || reminderUp() || jiraSays(hovered))) return "card";
  if (!hovered) return "folded";
  // Cards a click outside folded away are back under the pointer.
  return snapshot.approvals.length > 0 ? "card" : "peek";
}

/** No card to show: each was folded away, or there is none. */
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

setSettingsHooks({
  open: () => openOn("settings"),
  aside: () => {
    foldNow();
    render();
    // Opened on something else meanwhile (a card that came), it stays there.
    return () => {
      if (!pinned) openOn("settings");
    };
  },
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
  const fresh: ViewNotice[] = [];
  const accounts = github?.enabled ? shownAccounts(github.accounts) : [];
  for (const [login, keys] of knownNotices) {
    if (accounts.some((a) => a.login === login)) continue;
    knownNotices.delete(login);
    hiddenNotices.set(login, keys);
  }
  for (const login of hiddenNotices.keys()) {
    // Shown again, or signed out.
    if (accounts.some((a) => a.login === login) || (github?.enabled && !github.accounts.some((a) => a.login === login))) hiddenNotices.delete(login);
  }
  // Only once every account answered: one that failed for a moment would bring back what you marked done.
  if (accounts.length > 0 && github?.accounts.every((a) => !a.shown || (a.state === "ok" && a.summary !== null))) {
    const hidden = [...hiddenNotices.values()];
    for (const key of seenNotices) if (!standing.has(key) && !hidden.some((keys) => keys.has(key))) seenNotices.delete(key);
  }
  for (const { login, summary, new_since_last_run: news } of accounts) {
    const keys = new Set(summary.notices.map((n) => githubNotice(n).key));
    const known = knownNotices.get(login);
    knownNotices.set(login, keys);
    const wasOff = offBefore.get(login) ?? [];
    offBefore.set(login, summary.off ?? []);
    const wasHushed = hushedBefore.get(login);
    hushedBefore.set(login, new Set(summary.hushed));
    if (!known) {
      // Not news, except what came while Ferlo was closed (#157).
      for (const notice of summary.notices) {
        const view = githubNotice(notice);
        if (news?.includes(notice.key) && !seenNotices.has(view.key)) {
          cameAway = true;
          happened(view);
          if (isReview(view)) arrived.add(view.key);
        }
      }
      continue;
    }
    for (const notice of summary.notices) {
      const view = githubNotice(notice);
      const switched = NOTICE_SWITCH[notice.kind];
      if ((switched && wasOff.includes(switched)) || wasHushed?.has(notice.key)) continue;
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
 * Green, blue and turquoise color the island only while their phrase speaks;
 * amber and red stay until you act.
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
  const cards = new Set(cardIds());
  const newCard = [...cards].some((id) => !rungCards.has(id));
  for (const id of rungCards) if (!cards.has(id)) rungCards.delete(id);
  for (const id of cards) rungCards.add(id);
  spoken.push(...requestSpoken.splice(0));
  const came = [...spoken, ...freshGithubNotices()].sort((a, b) => rank(b.tone) - rank(a.tone));
  for (const view of came) happened(view);
  keepDone(seenNotices);
  let ring: Tone = newCard ? "amber" : "gray";
  if (away) {
    // Nobody is looking (#157): what came waits on Home, without a sound or a phrase.
    cardWhileAway ||= newCard;
    cameAway ||= came.length > 0;
  } else {
    if (cameAway) {
      cameAway = false;
      welcomeOwed = true;
    }
    // A nap ends for what is new, not for what stands (#145).
    if (came.length > 0 || newCard) stir();
    let review = false;
    let tic = false;
    if (soundReady) {
      const now = Date.now();
      const there = new Set(activeNotices().map((n) => n.key));
      for (const view of came) {
        const { state, joined } = arrive(arrivals, { key: view.key, tone: view.tone, kind: joinNotices ? joinKind(view) : null }, now, (key) => there.has(key));
        arrivals = state;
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
  // On the pill, the line moves on: the phrase ended, or its notices went. Open or grown into a card, it waits.
  if (["folded", "peek"].includes(modeNow())) arrivals = moveOn(arrivals, Date.now(), (key) => keys.has(key));
  const color = colorNow(stand);
  if (color !== "gray" && rank(color) > rank(tone)) bounce = { tone: color };
  tone = color;
}

/** The island's color (#258): amber and red while they stand, the others while their phrase speaks. */
function colorNow(stand: ViewNotice[]): Tone {
  const urgent = (t: Tone): Tone => (rank(t) >= rank("amber") ? t : "gray");
  return topTone([...(jiraAsking() ? ["amber" as const] : []), ...reminderTones(), ...cleanupWarned().map((): Tone => "amber"), ...snapshot.sessions.map((s) => urgent(toneOf(s))), ...stand.map((n) => urgent(n.tone)), phraseNow(stand)?.tone ?? "gray"]);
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

/** The first shown account that sees this open pull request, one of whoever you hid too: the one to read a robot's comments as (#308). */
function readerOf(url: string): string | null {
  const shown = github?.enabled ? shownAccounts(github.accounts).filter((a) => a.state === "ok") : [];
  return shown.find(({ summary }) => [...summary.mine, ...summary.review_requests, ...(summary.hidden ?? [])].some((p) => p.url === url))?.login ?? null;
}

/** The ones of whoever only stands in the list, and of whoever is hidden (#308), each once. */
function quietPulls(): { listed: PullRequest[]; hidden: PullRequest[] } {
  const hidden = new Map<string, PullRequest>();
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) for (const pull of summary.hidden ?? []) hidden.set(pull.url, pull);
  return { listed: [...reviewPulls().values()].filter((pull) => pull.tell !== "notify"), hidden: [...hidden.values()] };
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

/** An Atlantis run the island tells of: yours, or of whoever notifies you (#308). */
const runsForYou = (w: Watched): boolean => running(w.pull.plan) && (w.own || w.pull.tell === "notify");

/** The review requests in PRs, the ones that tell you (#308), how many more wait than GitHub listed, and how many in all count. */
function reviewsNow(): { rows: ReviewRow[]; more: number; count: number } {
  const rows = [...reviewPulls().values()].filter((pull) => pull.tell === "notify").map((pull) => {
    const key = `github:review:${pull.url}`;
    return { pull, key, fresh: arrived.has(key) };
  });
  // GitHub listed up to 20 per account; the rest are only counted, and not where some are quiet: theirs may be too.
  let more = 0;
  let count = rows.length;
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    const rest = Math.max(0, summary.review_requests_total - summary.review_requests.length);
    more += rest;
    if (!summary.hidden && summary.review_requests.every((pull) => pull.tell === "notify")) count += rest;
  }
  return { rows: reviewOrder(rows), more, count };
}

/** The island open on a section until a click outside; `keys`: on your click, it takes the keyboard too. */
function openOn(section: Section, keys = true): void {
  setPinned(true);
  if (keys) {
    // Yours now: the first steps or the update's question closing no longer let it go (#264).
    pinnedByItself = false;
    // Beside the box's own: closed with Esc, the island keeps them for the next one.
    holdKeys("click", true);
  }
  entering ||= view !== section;
  if (section === "terminal") shellOpened();
  if (section === "jira" && keys) jiraOpened();
  // The file is yours too: what you changed in it shows.
  if (section === "tasks" && view !== section) void loadTasks().then(render);
  if (section === "cleanup" && view !== section) cleanupOpened();
  if (section === "music" && view !== section) musicOpened();
  view = section;
  render();
}

/** A section of the sidebar clicked: the island opens on it for ten minutes. */
function pick(section: Section): void {
  // Clicked again, its cards.
  if (section === "settings" && view === section) settingsList();
  picked = { section, at: Date.now() };
  lit = new Set();
  cameFrom = null;
  openOn(section);
}

/** The pill clicked: on the section picked a moment ago, else on Home. */
function openIsland(): void {
  openOn(picked && Date.now() - picked.at < PICKED_MS ? picked.section : "notices");
}

/** The island closes to its pill, until the pointer comes back. */
function foldNow(): void {
  setPinned(false);
  view = null;
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  hovered = false;
}

/** What a click led to lights up for a moment, in sight. */
function light(...keys: string[]): void {
  lit = new Set(keys);
  litAt = Date.now();
  scrollToLit = true;
}

const isLit = (key: string): boolean => lit.has(key) && Date.now() - litAt < LIT_MS;

/** Done (#305): everything that need stands for goes, with an Undo for a moment. */
function markDone(need: Need): void {
  undo?.end();
  const back: (() => void)[] = [];
  for (const { key, ...notice } of need.notices) {
    if (notice.github) {
      const fresh = arrived.delete(key);
      seenNotices.add(key);
      back.push(() => {
        seenNotices.delete(key);
        if (fresh) arrived.add(key);
      });
    } else if (requestNotices.delete(key)) back.push(() => requestNotices.set(key, { key, ...notice }));
    else {
      const before = seen.get(key);
      const gone = unseen.get(key);
      if (notice.session) seen.set(key, notice.session.last_event_ms);
      unseen.delete(key);
      back.push(() => {
        if (before === undefined) seen.delete(key);
        else seen.set(key, before);
        if (gone) unseen.set(key, gone);
      });
    }
  }
  const end = (): void => {
    // Not before: the words of a reply you were writing come back with it.
    for (const notice of need.notices) {
      letReplyGo(notice);
      failedAlone.delete(notice.key.replace(/^request(-wait)?:/, ""));
      if (notice.key === CRASH) void api.crashSeen().catch(() => { /* Told again at the next launch. */ });
    }
  };
  const say = noticeLine(need.lead, pullByUrl)[1]?.querySelector("b")?.textContent ?? need.lead.say;
  const onward = nextLine();
  toast(t("needs.doneSay", say), () => {
    for (const one of back) one();
    render();
  }, end);
  onward();
}

/** A word over the section's foot, for a moment; `back`, its Undo; `gone`, once there is no way back. Draws. */
function toast(say: string, back?: () => void, gone: () => void = () => undefined): void {
  undo?.end();
  const clear = (): void => {
    window.clearTimeout(undo?.timer);
    undo = null;
  };
  const end = (): void => {
    clear();
    gone();
  };
  undo = {
    say,
    back: back && (() => {
      clear();
      back();
    }),
    end,
    timer: window.setTimeout(() => {
      end();
      render();
    }, UNDO_MS),
    closed: view === null,
  };
  render();
}

/** A line of Home with the keys on it may go: once it did, they go on to the next one. */
function nextLine(): () => void {
  const lines = (): HTMLElement[] => [...root.querySelectorAll<HTMLElement>(".home-go, .task-go")];
  const held = document.activeElement?.closest(".home-need, .task");
  const rows = lines();
  const at = rows.findIndex((row) => held?.contains(row));
  const [mine, next] = [rows[at], rows[at + 1] ?? rows[at - 1]].map((row) => row?.dataset.focus);
  return () => {
    const now = lines();
    if (mine && !now.some((row) => row.dataset.focus === mine)) now.find((row) => row.dataset.focus === next)?.focus({ preventScroll: true });
  };
}

/** "Done: ana asks for your review · Undo", over the section's foot. */
function undoToast(): HTMLElement[] {
  if (!undo) return [];
  const node = el("div", "toast");
  node.setAttribute("role", "status");
  node.append(el("span", undefined, undo.say), ...(undo.back ? [button("btn-text", t("reply.undo"), undo.back)] : []));
  return [node];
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
    render();
  });
}

/** The Atlantis section on a pull request's card (#173). */
function openAtlantis(url: string | null): void {
  focus = url;
  scrollToFocus = true;
  if (url) light(url);
  openOn("atlantis");
}

/** An Atlantis notice's place: its pull request's card (#173); without one, GitHub. */
function goToCard(notice: ViewNotice): void {
  const url = notice.url ?? null;
  if (atlantisCards(url).some((w) => w.pull.url === url)) openAtlantis(url);
  else actOn(notice);
}

/** A notice's exact place, the notice staying: its card, its pull request, its conversation. */
function goTo(notice: ViewNotice): void {
  cameFrom = view === "notices" && pinned ? "notices" : null;
  light(notice.key);
  if (!notice.github) {
    // A conversation asked from the island opens its history; one in a terminal, its row among those at work.
    if (requestNotices.has(notice.key)) actOn(notice);
    else {
      if (historyOpen()) closeHistory(false);
      showNow();
      openOn("agents");
    }
  } else if (isAtlantis(notice)) goToCard(notice);
  else openPull(notice.github.url, notice.key);
}

/** PRs with that pull request open and lit; `key`, the notice that has a box of its own there. */
function openPull(url: string, key = ""): void {
  prOpen = pullOf(url) ?? url;
  light(prOpen, key);
  openOn("prs");
}

/** Whether PRs shows it: among the reviews asked, yours, or the ones that ended. */
const inPulls = (url: string): boolean => {
  const pull = pullOf(url);
  return pull !== null && (pullByUrl(pull, true) ?? pullByUrl(pull, false) ?? endedPulls().find((p) => p.url === pull)) !== undefined;
};

/** The pull requests that ended lately: the ones you approved, and yours Atlantis still tells of. */
function endedPulls(): PullRequest[] {
  const open = new Set([...reviewPulls().keys()]);
  const ended = new Map<string, PullRequest>();
  for (const { summary } of github?.enabled ? shownAccounts(github.accounts) : []) {
    for (const pull of summary.mine) open.add(pull.url);
    for (const pull of [...summary.approved_merged, ...summary.atlantis.filter((w) => w.merged).map((w) => w.pull)]) ended.set(pull.url, pull);
  }
  return [...ended.values()].filter((pull) => !open.has(pull.url));
}

/** Where a line of what happened leads (#305): in Ferlo while it still shows it, else its page on GitHub. */
function placeOf(entry: DayEntry): Section | null {
  if (entry.area === "agents") return "agents";
  const pull = entry.url ? pullOf(entry.url) : null;
  if (entry.area === "infra" && atlantisCards(pull).some((w) => w.pull.url === pull)) return "atlantis";
  return entry.url && inPulls(entry.url) ? "prs" : null;
}

function goToEntry(entry: DayEntry): void {
  const place = placeOf(entry);
  if (place === null) {
    if (entry.url) openLink(entry.url);
    return;
  }
  cameFrom = "notices";
  if (place === "agents") openConversation(entry.agent ?? "", entry.session ?? null);
  else if (place === "atlantis") openAtlantis(pullOf(entry.url ?? ""));
  else openPull(entry.url ?? "");
}

/** A conversation's history (#263), once listed; without one, the list. */
function openConversation(agent: string, session: string | null): void {
  const known = agent === "claude-code" ? "claude" : agent === "codex" ? "codex" : null;
  openListed(known && session ? { agent: known, id: session } : null);
  if (historyOpen()) closeHistory(false);
  // The box gives way, what you wrote kept: the history is what you asked for.
  closeAsk();
  openOn("agents");
}

/** At most this many cards in the Atlantis section, as each account sends them. */
const MAX_CARDS = 8;

/** The Atlantis section's pull requests, of every account shown, each once, in the core's order. */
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
  openAtlantis(atlantisNow.find(runsForYou)?.pull.url ?? null);
}

/** The pull requests in the Atlantis section, with the one a notice opened even when it moved over an hour ago. */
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

/** What only a change on GitHub ends, or your Done: opened, it still waits for you (#305). */
const STAYS: ReadonlySet<GithubNotice["kind"]> = new Set(["review", "failed", "action", "changes_requested", "plan_destroys", "plan_failed", "apply_failed"]);

/** A notice's own button: what was only to read goes, and GitHub's open. */
function actOn(notice: ViewNotice): void {
  if (notice.key === CRASH) {
    // Written there for you to read and send: Settings marks it seen.
    requestNotices.delete(CRASH);
    void settingsAt("crash").catch(() => { /* Told again at the next launch. */ });
    return;
  }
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
    openConversation(record?.agent ?? "", session ?? null);
    return;
  }
  if (notice.url) {
    if (!notice.github || !STAYS.has(notice.github.kind)) {
      seenNotices.add(notice.key);
      letReplyGo(notice);
      arrived.delete(notice.key);
    }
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

/** The fan's icons, greyed or not: they follow what Ferlo found. */
const fanKey = (): string => `fan:${requestsView()?.agents.map((a) => `${a.id}${a.path ? "+" : "-"}`).join() ?? ""}`;

/** What a notice's line shows: who, their photo as it is now (#90), what and where. */
function lineKey(notice: ViewNotice): string {
  const faced = facedBy(notice, pullByUrl);
  // Who asks for a review comes with GitHub's next answer, after the notice.
  const asks = notice.github?.kind === "review" ? pullByUrl(notice.github.url, true)?.requested_by ?? "" : "";
  return `${notice.key}|${notice.tone}|${notice.say}|${notice.detail}|${asks}|${faced ? `${faced}:${photoKey(faced)}` : ""}`;
}

/** What waits for you, as the pill, the peek and Home say it: each once, the agents stopped on a card first. */
interface Waiting {
  lines: Line[];
  /** The most urgent one's color. */
  tone: Tone;
  /** What they say: the same, nothing to draw again. */
  key: string;
  needs: Need[];
}

function waitingNow(stand: ViewNotice[]): Waiting {
  const cards = snapshot.approvals;
  const jira = jiraWaits();
  const jiraTone = jira?.state === "asking" ? "amber" : "blue";
  const reminders = dueTasks();
  const warned = cleanupWarned();
  const needs = needsOf(stand);
  return {
    lines: [
      ...cards.map((card): Line => ({ key: card.request_id, tone: "amber", parts: () => cardLine(card), act: t("needs.answer"), go: () => goToCards(card.request_id) })),
      ...(jira ? [{
        key: jiraCardId(jira),
        tone: jiraTone,
        parts: () => jiraLine(jira),
        act: t(jira.state === "asking" ? "needs.answer" : "jira.see"),
        go: goToJira,
        done: jira.state === "asking" ? undefined : () => {
          sawJira();
          render();
        },
      } satisfies Line] : []),
      ...reminders.map((task): Line => ({
        key: `task ${task.id}`,
        tone: TONE[task.priority],
        parts: () => reminderLine(task),
        act: t("tasks.open"),
        go: () => goToTask(task),
        done: () => void setDone(task, true, taskActions),
      })),
      ...warned.map((one): Line => ({
        key: `cleanup ${one.about}`,
        tone: "amber",
        parts: () => warnedLine(one),
        act: t("cleanup.see"),
        go: () => goToCleanup(one.about),
        done: () => void api.cleanupWarned(one.about).catch(() => { /* It stands, then. */ }),
      })),
      ...needs.map((need): Line => ({ key: need.key, tone: need.tone, parts: (whole) => noticeLine(need.lead, pullByUrl, whole), act: act(need.lead), go: () => goTo(need.lead), done: () => markDone(need) })),
    ],
    tone: topTone([...cards.map((): Tone => "amber"), ...(jira ? [jiraTone] as const : []), ...reminders.map((task) => TONE[task.priority]), ...warned.map((): Tone => "amber"), ...needs.map((n) => n.tone)]),
    key: [...cards.map((c) => c.request_id), ...(jira ? [jiraKey(jira)] : []), ...reminders.map(reminderKey), ...warned.map((one) => `${one.about} ${one.small}`), ...needs.map((n) => lineKey(n.lead))].join(),
    needs,
  };
}

/** Agents, on that card: the others wait under it. */
function goToCards(id: string): void {
  cardFirst = id;
  cameFrom = view === "notices" && pinned ? "notices" : null;
  if (historyOpen()) closeHistory(false);
  openOn("agents");
}

/** Every card that waits on you: the agents' and the Jira bot's (#309). */
function cardIds(): string[] {
  const jira = jiraAsking();
  return [...snapshot.approvals.map((a) => a.request_id), ...(jira ? [jiraCardId(jira)] : [])];
}

const goToMusic = (): void => openOn("music");

/** Cleanup, on what that warning is about (#312). */
function goToCleanup(about: CleanupWarning): void {
  cameFrom = view === "notices" && pinned ? "notices" : null;
  cleanupTab(about);
  openOn("cleanup");
}

/** JiraBot, the keys where you ask. */
function goToJira(): void {
  cameFrom = view === "notices" && pinned ? "notices" : null;
  openOn("jira");
}

const jiraActions: JiraActions = { redraw: render, go: goToJira };

// ---------------------------------------------------------------------------
// Tasks (#307)

const taskActions: TaskActions = {
  redraw: render,
  toast,
  light: (id) => light(`task ${id}`),
  lit: (id) => isLit(`task ${id}`),
  follow: followLink,
  links: linksNow,
  onward: nextLine,
};

/** Tasks, with that one open; its reminder is answered by it. */
function goToTask(task: SeenTask): void {
  cameFrom = view === "notices" && pinned ? "notices" : null;
  openTask(task.id, taskActions);
  if (tasksNow().due.includes(task.id)) void told(task.id).then(render);
  openOn("tasks");
}

/** Where a task's pull request, plan or conversation is now. */
function followLink({ kind, to }: TaskLink): void {
  const space = to.indexOf(" ");
  if (kind === "session") {
    cameFrom = "tasks";
    openConversation(to.slice(0, space), to.slice(space + 1));
  } else if (kind === "plan" && atlantisCards(to).some((w) => w.pull.url === to)) {
    cameFrom = "tasks";
    openAtlantis(to);
  } else if (inPulls(to)) {
    cameFrom = "tasks";
    openPull(to);
  } else void api.openUrl(to).catch(() => toast(t("tasks.tieGone")));
}

/** What a task can be tied to now: the pull requests in sight, their plans and the conversations at work. */
function linksNow(): TaskLink[] {
  const mine = github?.enabled ? shownAccounts(github.accounts).flatMap(({ summary }) => summary.mine) : [];
  const pulls = new Map([...mine, ...reviewPulls().values()].map((pull) => [pull.url, pull]));
  return [
    ...[...pulls.values()].map((pull): TaskLink => ({ kind: "pr", to: pull.url, label: `#${pull.number} ${pull.title}` })),
    ...atlantisNow.map(({ pull }): TaskLink => ({ kind: "plan", to: pull.url, label: `#${pull.number}${pull.plan?.env ? ` ${pull.plan.env}` : ""}` })),
    ...snapshot.sessions.map((s): TaskLink => ({ kind: "session", to: `${s.key.agent} ${s.key.session_id}`, label: s.prompt ?? s.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? s.key.agent })),
  ];
}

/** What the JiraBot asks or answered, and a reminder, seen from a section that does not show them. */
function reminderStrip(): HTMLElement[] {
  const [first] = dueTasks();
  const jira = view === "jira" ? null : jiraWaits();
  const bot: HTMLElement[] = [];
  if (jira) {
    const line = button(`stopped tone-${jira.state === "asking" ? "amber" : "blue"}`, "", goToJira);
    line.append(...jiraLine(jira), el("span", "say-act", `${t(jira.state === "asking" ? "needs.answer" : "jira.see")} ›`));
    bot.push(line);
  }
  if (!first) return bot;
  const line = button(`stopped tone-${TONE[first.priority]}`, "", () => goToTask(first));
  line.append(...reminderLine(first), el("span", "say-act", `${t("tasks.open")} ›`));
  return [...bot, line];
}

/** The one up, or in Tasks the first one standing. */
function reminderNow(task: SeenTask | null, fold?: () => void): HTMLElement[] {
  return task ? [reminderCard(task, dueTasks().length - 1, taskActions, () => goToTask(task), fold)] : [];
}

/** The reminders this draw shows: all of them on Home, the first as a card or over another section. The pill's turns, or its number alone, do not count. */
function remindersDrawn(mode: Mode): SeenTask[] {
  if (mode === "card") return snapshot.approvals.length > 0 || savedNote() || undo || jiraUp() ? [] : [reminderUp() ?? []].flat();
  if (mode !== "open") return [];
  return view === "notices" ? dueTasks() : dueTasks().slice(0, 1);
}

/** Home: what is late and what is for today; a reminder standing is a line above already. */
const HOME_TASKS = 5;
function homeTasks(): HTMLElement[] {
  const { tasks, due } = tasksNow();
  const today = tasks.filter((task) => (task.when === "late" || task.when === "today") && !due.includes(task.id));
  if (today.length === 0) return [];
  const title = el("div", "main-title");
  title.append(el("span", undefined, t("tasks.homeTitle", today.length)), button("btn-text task-all", `${t("tasks.homeAll")} ›`, () => pick("tasks")));
  const rows = el("div", "task-rows");
  for (const task of today.slice(0, HOME_TASKS)) rows.append(...taskRow(task, taskActions, () => goToTask(task)));
  return [title, rows];
}

/** Often enough for a reminder to come on its minute; at rest, two texts compared. */
const TASKS_TICK_MS = 10_000;
let minuteDrawn = "";
async function tasksTick(): Promise<void> {
  const failed = tasksFailed();
  let changed = tasksStale() && ((await loadTasks()) !== null || tasksFailed() !== failed);
  if (soundReady && revealed) {
    const rang = ringReminder(away);
    if (rang && !away) {
      stir();
      bounce = { tone: rang };
    }
    changed ||= rang !== null;
  }
  changed = (await settleSeen(hovered || away)) || changed;
  // "In 10 min" is 9 now, and the agenda's line went down.
  const minute = nowHere();
  changed ||= !away && minute !== minuteDrawn && (dueTasks().length > 0 || view === "tasks");
  minuteDrawn = minute;
  if (changed) render();
}

/** Everything the folded pill shows: the same key means nothing to repaint. */
function foldedKey(phrase: Phrase | null, waiting: Waiting): string {
  const say = phrase ? phrase.notices.map(lineKey).join() : "";
  // The Atlantis sign turns until nobody looks (#173): then it is drawn once more, still.
  const atlantis = atlantisRuns > 0 ? `${atlantisRuns}${away ? " still" : ""}` : "";
  // Who works (#226), as drawn.
  const signs = `${signsKey()}${away ? " still" : ""}`;
  const bot = jiraBusy();
  return `${bot ? botDoing(bot) : ""}|${tone}|${mascot}|${mascotSize}|${position}|${bounce?.tone}|${waiting.key}|${waiting.lines.length}|${cutout?.width}|${cutout?.height}|${say}|${language()}|${atlantis}|${fanOpen() ? fanKey() : ""}|${signs}|${musicKey()}`;
}

/** At the left or right edge the island stands (#183) and opens along it (#189); the bottom corners lie as on top. */
const standing = (): boolean => position === "left" || position === "right";

/**
 * Press and drag the island along its edge (#184): sideways on top, up and
 * down at the sides. It folds while it moves and Rust moves the window; a
 * short press stays a click.
 */
function listenForDrags(): void {
  const cardInView = (): boolean => snapshot.approvals.some((a) => !dismissed.has(a.request_id)) || (drawnMode === "card" && (jiraUp() ?? reminderUp()) !== null);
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
    // By its pill and its peek, or open, by the sidebar's top: in a section, a press selects text.
    const grip = event.target instanceof Element && event.target.closest(".closed, .side-row, .side-head") !== null;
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
      pointer.over();
      root.setPointerCapture(event.pointerId);
      void api.islandDrag("start", 0, 0).catch(() => { /* It stays where it was. */ });
      closeFan();
      foldNow();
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

/** The size shown: the one kept, within the screen the island is on now. */
function shownSize(): [number, number] {
  const fit = (value: number, base: number, room: number): number => Math.round(Math.max(base, Math.min(value, room)));
  return [fit(openSize[0], OPEN_SIZE[0], window.screen.availWidth), fit(openSize[1], OPEN_SIZE[1], window.screen.availHeight)];
}

/** The open island's size as CSS lengths: its width, less at a side of the screen, where its sidebar is only icons, and the height of what it holds. Touched only when it changes (#51), on every draw: another screen may hold less. */
function applySize(): void {
  const [width, height] = shownSize();
  const set = (name: string, value: string): void => {
    if (root.style.getPropertyValue(name) !== value) root.style.setProperty(name, value);
  };
  set("--open-w", `${standing() ? width - (SIDE_NORMAL - SIDE_MIN) : width}px`);
  set("--open-h", `${height - OPEN_PADDING}px`);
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
function setClass(open: boolean): void {
  // Away, nothing turns (#51, #173): a turning ring repaints on every frame.
  const work = open ? "" : `${readingNow() ? " island--reading" : ""}${litNow() && !standing() ? " work-lit" : ""}`;
  const name = `island tone-${tone}${open ? " island--open" : ""}${!open && standing() ? " island--standing" : ""}${cutout ? " island--cutout" : ""}${away ? " island--away" : ""}${work}`;
  if (root.className !== name) root.className = name;
  if (root.dataset.position !== position) root.dataset.position = position;
}

// ---------------------------------------------------------------------------
// Rendering

function reveal(): void {
  // A new install: the island opens by itself, once, on Home with the first steps (#264). Not
  // while nobody looks: open, every event would redraw it (#51); it waits for them to be back.
  // Nor while it lands: measured mid-squash, its window would be fitted to a squashed island.
  // On macOS a click elsewhere folds it, as one opened by a click; elsewhere, without the
  // keyboard (ADR 0006: it never takes it by itself), it stays until a click in it.
  if (stepsOwed && !away && !document.body.classList.contains("arrive")) {
    stepsOwed = false;
    steps = true;
    openByItself();
  }
  if (revealed) return;
  revealed = true;
  document.body.classList.remove("waiting");
  // What came meanwhile rings now (#157).
  if (welcomeOwed) queueMicrotask(render);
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

const pointer = watchPress(root, window, render);

function render(): void {
  // A character being composed in the box or a notice's field: the island is drawn once it is done.
  if (askComposing() || fieldComposing()) return;
  // The sidebar's line being dragged: the island is drawn once it is let go.
  if (sideDragging()) return;
  // Nor under your click: the button you press would go before you let it go (#305).
  if (pointer.holds()) return;
  // Nothing to ask anymore (#265): what it named all ended, the update went, or a card came first.
  if (updateAsk && !updateAskable()) updateAnswered();
  // A card waits on the user: it cannot wait for the opening screen.
  if (snapshot.approvals.length > 0) reveal();
  const pending = new Set(snapshot.approvals.map((a) => a.request_id));
  dismissed = new Set([...dismissed].filter((id) => pending.has(id)));
  pruneSelections(new Set(cardIds()));
  updateTone();
  setBusy(atWorkNow() > 0 || jiraBusy() !== null);
  atlantisNow = watchedNow();
  atlantisRuns = atlantisNow.filter(runsForYou).length;
  if (welcomeOwed && revealed && soundReady && !away) {
    // Back, and something came (#157): one soft sound, once, and the mascot jumps.
    welcomeOwed = false;
    bounce = { tone: "pink" };
    ringWelcome();
  }

  const mode = modeNow();
  // A card seen again is new to the eye: it waits its moment anew (#256).
  if (!root.querySelector(".card.approval")) cardsOutOfSight();
  if (mode !== "folded" && fanOpen()) closeFan();
  const stand = activeNotices();
  if (mode === "open" && view === "jira") sawJira();
  const waiting = waitingNow(stand);
  if (mode === "open" && view !== null) drawOpen(view, waiting);
  else drawClosed(mode === "open" ? "folded" : mode, stand, waiting);
  inSight(remindersDrawn(mode));
  drawnMode = mode;
  if (!away) onBeat();
}

/**
 * What turns forever (a spinner, the dots) keeps the page's beat: drawn anew,
 * it goes on from where it was instead of from its start (#316). A delay
 * keeps its place in the beat (the dots one after another); a negative one
 * is a beat of its own already (Music's `--beat`), and what is paused stays.
 */
function onBeat(): void {
  for (const motion of root.getAnimations({ subtree: true })) {
    const timing = motion.effect?.getTiming();
    if (timing?.iterations === Infinity && (timing.delay ?? 0) >= 0 && motion.playState === "running" && motion.startTime !== 0) motion.startTime = 0;
  }
}

/** How it was last drawn: another way, its content comes in softly. */
let drawnMode: Mode | null = null;

/** The soft sound of coming back; under a louder one it waits for that one to end. */
function ringWelcome(): void {
  if (!hears("pink") || playSound("pink")) return;
  window.setTimeout(() => {
    if (!away) playSound("pink");
  }, 2500);
}

/** A redraw (any agent event) must not scroll the user back to the top. */
function keepScroll(draw: () => void): void {
  const scrolled = new Map<string, number>();
  for (const [n, key] of scrollKeys(root)) scrolled.set(key, n.scrollTop);
  draw();
  for (const [n, key] of scrollKeys(root)) {
    const top = scrolled.get(key);
    if (top) n.scrollTop = top;
  }
}

/** The pill's lines take turns only while one is in sight and somebody looks (#51). */
function setTurning(on: boolean): void {
  if (on) turnTimer ??= window.setInterval(() => turn(root), TURN_MS);
  else {
    window.clearInterval(turnTimer);
    turnTimer = undefined;
  }
}

/** The closed island: its pill and, under it, the peek or the card it grew into. */
function drawClosed(mode: "folded" | "peek" | "card", stand: ViewNotice[], waiting: Waiting): void {
  // Opened again, it starts anew.
  view = null;
  // The update's question was for that look (#265): the pill asks again.
  updateAsk = false;
  lit = new Set();
  prOpen = null;
  cameFrom = null;
  if (!undo?.closed) undo?.end();
  tasksClosed();
  if (homeAt !== null) {
    sawDay(homeAt);
    homeAt = null;
    homeClosed();
  }
  for (const key of reviewsSeen) arrived.delete(key);
  reviewsSeen.clear();
  focus = null;
  // A click on the card keeps it armed; the fan out keeps Rust telling of the click outside that puts it away.
  if (mode !== "card" && !fanOpen()) setPinned(false);
  setClock(false);
  window.clearTimeout(sayTimer);
  window.clearTimeout(botTimer);
  sayTimer = undefined;
  // Under a card, what came speaks once the card is gone; its seconds count from when it is drawn (#258).
  const fresh = mode !== "card" && arrivals.saying?.start === null;
  if (mode === "card") arrivals = covered(arrivals);
  else {
    arrivals = drawn(arrivals, Date.now());
    if (arrivals.saying) sayTimer = window.setTimeout(render, ends(arrivals.saying) - Date.now());
  }
  const phrase = mode === "card" ? null : phraseNow(stand);
  // A phrase comes: the mascot turns to it, and hops only for what went well (#254).
  if (fresh && phrase) bounce = { tone: phrase.tone, good: phrase.notices.every((n) => n.github?.kind === "approved") || undefined };
  // Who works (#226): worked out once for this draw, its key included.
  refreshSigns(Date.now());
  const side = standing();
  const count = waiting.lines.length;
  setTurning(mode === "folded" && !away && !phrase && !side && !cutout && count > 1);
  if (mode === "folded") {
    // Same pill: paint nothing. Each paint with the screen locked keeps WebKit
    // retrying to free its buffers, which costs ~1% CPU until unlock (#51).
    // Nobody looking, it is drawn once more (a phrase goes) and then waits as
    // it is until somebody is back (#157).
    const key = `${phrase?.id ?? ""}|${foldedKey(phrase, waiting)}`;
    if (away && folded !== null && (awayDrawn || folded === key)) {
      awayDrawn = true;
      return;
    }
    if (folded === key) return;
    awayDrawn = away;
    folded = key;
  } else folded = null;

  // With the fan, the window holds more than the island: it is not eased.
  const before = fanOpen() || fanFit ? undefined : sizeBefore();
  setClass(false);
  // The JiraBot at work (#313): its face, with what it does when nothing waits for you; not with "nothing" picked for who works.
  const bot = workingLook() === "quiet" ? null : jiraBusy();
  // Lying, its words: the phrase of what just came, what waits in turns, or that all is good.
  const words = side || cutout ? []
    : phrase ? sayLine(phrase, pullByUrl)
    : count === 0 ? (bot ? [botSign(bot, true, goToJira)] : [el("span", "calm", t("needs.none"))])
    : mode === "folded" ? [turns(waiting.lines)] : [el("span", "calm", t("needs.count", count))];
  const node = el("div", side ? "side-pill" : words.length > 0 ? "notch notch--say" : "notch");
  // A phrase in the pill is the whole line while it speaks (#258): the rest comes back once it goes.
  const alone = phrase !== null && words.length > 0;
  const signs = alone ? [] : [
    ...(count > 0 ? [waitingBadge(count, waiting.tone)] : []),
    ...(bot && (count > 0 || side || cutout) ? [botSign(bot, false, goToJira)] : []),
    // Who works (#226): their icons, or the mascot's dots.
    ...workNodes(),
    // Atlantis running (#173): a click opens its section.
    ...(atlantisRuns > 0 ? [atlantisSign(atlantisRuns, openFirstRun)] : []),
    ...(musicKey() ? [musicBars(goToMusic)] : []),
  ];
  if (cutout && !side) splitAtCamera(node, [mascotNode()], signs);
  else node.append(mascotNode(), ...words, ...signs);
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

  const top = el("div", side ? "side-row" : "closed");
  top.append(node);
  if (phrase && (side || cutout)) {
    // Beside the camera a phrase gets a row under it; at the side, a balloon in its color (#183).
    const say = el("div", side ? "side-balloon" : "say-row");
    if (side) say.style.setProperty("--tone", `var(--tone-${phrase.tone})`);
    say.append(...sayLine(phrase, pullByUrl));
    top.append(say);
  }
  const cards = mode === "card" ? cardsInView() : [];
  const jira = jiraUp();
  const ended = mode === "card" && cards.length === 0 && !undo?.closed && !jira && !reminderUp() ? jiraSays(hovered) : null;
  const grown = mode === "card" ? panel(cards.length > 0 ? cards : undo?.closed ? undoToast() : jira ? [jiraCard(jira, jiraActions, () => {
    foldJira();
    foldNow();
    render();
  })] : ended ? [botEnded(ended)] : reminderNow(reminderUp(), () => {
    foldReminders(render);
    foldNow();
    render();
  }))
    // At the side the balloon stays under the pointer while it speaks.
    : mode === "peek" && !(side && phrase) ? peek(waiting.lines, newsNow(waiting), () => openOn("notices"), updatePills()) : null;
  if (grown && mode === "peek" && bot) grown.prepend(botRow(bot, goToJira));
  if (grown && mode === "peek" && musicSays()) grown.append(musicRow(goToMusic));
  if (grown) {
    if (side) {
      const body = el("div", "side-grown");
      body.append(grown);
      top.append(body);
    } else {
      top.classList.add("closed--grown");
      top.append(grown);
    }
  }
  // A phrase comes in once (#258): its words slide in and the pill glows, once.
  if (fresh && phrase) {
    top.classList.add("say-enter");
    node.classList.add("say-pulse");
  }
  // Grown into a card, only its pill opens the island: a click on the card is the card's.
  (mode === "card" ? node : top).addEventListener("click", (event) => {
    pokeUnlessButton(event);
    if (onMascot(event)) openBox();
    else if (phrase) openPhrase(phrase);
    else openIsland();
  });
  keepScroll(() => root.replaceChildren(top));
  fieldsDrawn();
  // What grows under it is as wide as it at least: its end, the mascot's, would leave the pointer that came to it.
  if (mode === "folded") root.style.setProperty("--pill-w", `${node.offsetWidth}px`);
  root.classList.toggle("island--fan", fanOpen());
  if (fanOpen()) root.append(fanNode(requestsView(), (picked) => openBox(picked)));
  void fitWindowToContent(before, drawnMode !== mode);
}

/** The JiraBot's balloon (#313), for its seconds from when it is drawn; under the pointer it stays. */
function botEnded(item: JiraItem): HTMLElement {
  const { left, fresh } = jiraTelling();
  if (left > 0) botTimer = window.setTimeout(render, left + 20);
  return botBalloon(item, fresh, jiraActions, () => {
    jiraTold();
    foldNow();
    render();
  });
}

function panel(cards: HTMLElement[]): HTMLElement {
  const node = el("div", "panel");
  node.dataset.scroll = "panel";
  node.append(...cards);
  return node;
}

/** A phrase clicked: its notice's place, or, for several, the section that holds them (#179), each lit. */
function openPhrase(phrase: Phrase): void {
  const [one, ...more] = phrase.notices;
  quiet();
  if (one && more.length === 0) {
    goTo(one);
    return;
  }
  light(...phrase.notices.flatMap((n) => [n.key, ...(n.github ? [pullOf(n.github.url) ?? ""] : [])]));
  // Mentions, comments, assignments and merges (#260) are told only on Home.
  if (!one || phrase.many || (one.github && NOTICE_SWITCH[one.github.kind])) openOn("notices");
  else openOn(!one.github ? "agents" : isAtlantis(one) ? "atlantis" : "prs");
}

/** The open island: its sidebar and the section shown, the same size on each. */
function drawOpen(shown: Section, waiting: Waiting): void {
  folded = null;
  // Open, it is told there: a line on Home, a strip elsewhere.
  jiraTold();
  setTurning(false);
  // Open, the island says who works in its top line: no light round it, no reading.
  setReading(false);
  // You looked: the line empties and the groups close (#258); the phrase's color goes with it.
  quiet();
  // Told, and nothing to do about them: the day has them from now on.
  for (const map of [unseen, requestNotices]) for (const [key, notice] of map) if (!waits(notice)) map.delete(key);
  tone = colorNow(activeNotices());
  // Out of the fan, it opens without easing from the fan's window.
  const before = fanFit ? undefined : sizeBefore();
  const nodes = openNodes(shown, waiting);
  setClass(true);
  root.style.setProperty("--lit-since", `${litAt - Date.now()}ms`);
  root.classList.remove("island--fan");
  // Settings' own node stays where it is: what is typed, picked or selected in it goes on.
  const kept = view === "settings" ? nodes.find((node) => node.parentElement?.parentElement === root) : undefined;
  if (kept) {
    const body = kept.parentElement!;
    const at = nodes.indexOf(kept);
    for (const old of [...body.children, ...root.children]) if (old !== kept && old !== body) old.remove();
    kept.before(...nodes.slice(0, at));
    kept.after(...nodes.slice(at + 1));
    body.after(gripNode());
  } else {
    const body = el("div", "open-body");
    body.append(...nodes);
    keepSelection(root, () => keepScroll(() => root.replaceChildren(body, gripNode())));
    if (view === "settings") settingsShown();
  }
  if (!resizing) applySize();
  // Below in a long list you would not see it come, and a click outside puts it away.
  const card = view === "agents" ? (cardsInOrder()[0]?.request_id ?? null) : null;
  if (card !== null && card !== cardOnTop) root.querySelector(".main")?.scrollTo(0, 0);
  cardOnTop = card;
  // What a click led to comes into view (#255).
  if (scrollToLit) {
    scrollToLit = false;
    // The most inner one: a comment's box, in its pull request's row.
    [...root.querySelectorAll(".lit")].at(-1)?.scrollIntoView({ block: "nearest" });
  }
  if (scrollToPull) {
    scrollToPull = false;
    [...root.querySelectorAll<HTMLElement>(".pr-group")].find((row) => row.dataset.url === prOpen)?.scrollIntoView({ block: "nearest" });
  }
  if (scrollToFocus) {
    scrollToFocus = false;
    for (const card of root.querySelectorAll<HTMLElement>(".atl-card")) if (card.dataset.url === focus) card.scrollIntoView({ block: "nearest" });
  }
  setClock(!away && root.querySelector("[data-since]") !== null);
  askDrawn();
  fieldsDrawn();
  historyDrawn();
  shellDrawn(view === "terminal");
  if (view === "jira") jiraDrawn(root.querySelector(".main"));
  musicDrawn(view === "music" ? root : null, away);
  void fitWindowToContent(before, drawnMode !== "open");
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

/** The click landed on the mascot (or its dot). */
function onMascot(event: Event): boolean {
  return event.target instanceof Element && event.target.closest(".mascot, .brand-dot") !== null;
}

/** The box opens on your click, at the top of Agents (#263), and the island stays open until a click elsewhere; with the fan, the icons come out of the closed island first, unless something waits on you. */
function openBox(picked?: FanPick): void {
  if (picked === undefined && view === null && !askOpen() && askLayout() === "fan" && nothingWaits() && !steps) {
    if (fanOpen()) closeFan();
    else openFan();
    setPinned(fanOpen());
    render();
    return;
  }
  // Open already: the mascot's click keeps it as it is (the trust question), in sight.
  if (picked === "terminal") {
    closeFan();
    openShell();
    return;
  }
  if (!askOpen() || picked !== undefined) openAsk(picked);
  showBox();
}

/** The box open over Agents' list (#263), not over a conversation's history. */
function showBox(): void {
  justSent = null;
  if (historyOpen()) closeHistory(false);
  openOn("agents");
}

/** The conversation of the request the box just sent: Claude Code's takes the request's id until its session is told. */
const justSession = (): string | null => (justSent ? (requestById(justSent)?.session ?? justSent) : null);

/** A click on the island, not on one of its buttons, is a poke for the mascot. */
function pokeUnlessButton(event: Event): void {
  if (!(event.target instanceof Element && event.target.closest("button"))) poke();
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
  // A card in another section was not seen: folded, the island grows into it.
  if (view === null || view === "agents") for (const approval of snapshot.approvals) dismissed.add(approval.request_id);
  // Under an agent's card a reminder was not in sight: it comes once that one is answered.
  if (view !== null || snapshot.approvals.length === 0) {
    // One under the other: what was in sight folds, the next one comes.
    if (jiraUp() && (view === null || view === "jira")) foldJira();
    else foldReminders(render);
  }
  foldNow();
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
    // Opened by a click, it stays as it is.
    if (modeNow() !== "open") render();
  }, HIDE_DELAY_MS);
}

/** A click on the island keeps it open until a click outside, and takes the keys (#255); the box or the fan, open, keep theirs. True when it took them. */
function pinByClick(): boolean {
  if (folded !== null || askOpen() || fanOpen()) return false;
  setPinned(true);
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

function sessionLabel(session: SessionView): string {
  return session.current ?? fromRust(session.ticker.at(-1)?.label ?? stateLabel(session.state));
}

/** A ready update's pill (#265), never offered over a card: restarting would drop the agent's waiting request. */
function updatePills(): HTMLElement[] {
  if (cardIds().length > 0 || updates?.state !== "ready") return [];
  return [updatePill(updates, runningChats().length, updateClicked, () => void api.updatesWait(false).catch(() => { /* Still waiting: the × stays. */ }))];
}

/** The question has something to ask about: a ready update, no card first, and conversations or the Terminal it would stop. */
const updateAskable = (): boolean => updates?.state === "ready" && cardIds().length === 0 && (runningChats().length > 0 || shellLive());

/** The update pill's click: over the island's own conversations, or its Terminal, it asks first, on your click; else the update screen. */
function updateClicked(): void {
  if (updateAskable()) {
    updateAsk = true;
    openOn("notices");
    return;
  }
  void startUpdate(false);
}

/** Asked by Rust (#265): Settings' Update and restart, or a conversation that started as the pill was clicked. */
function askBeforeUpdating(): void {
  updateAsk = true;
  openByItself();
}

/** Open on Home without your click: it takes no keys, and lets go once what it opened for is closed, unless it was yours already. */
function openByItself(): void {
  if (!pinned) {
    setPinned(true);
    pinnedByItself = true;
  }
  openOn("notices", false);
}

function updateAnswered(): void {
  updateAsk = false;
  unpinOwn();
}

function updateQuestionBox(): HTMLElement {
  return updateQuestion(runningChats(), shellLive(), {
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

/** The cards as they came, the one a line led to first. */
const cardsInOrder = (): PendingApproval[] => [...snapshot.approvals].sort((a, b) => Number(b.request_id === cardFirst) - Number(a.request_id === cardFirst));

/** One card at a time; the ones after it wait in view below. "Rule saved" stays a moment on top (#256). */
function cardsInView(): HTMLElement[] {
  const note = savedNote();
  const top = note ? [note] : [];
  const [first, ...rest] = cardsInOrder();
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

/** What the agents' steps leave as it was: who they are and how they stand (one marked done that asks again, in its color), the cards, what they wait on. */
const STEPS: ReadonlySet<string> = new Set(["ticker", "current", "changes", "doing", "last_event_ms"]);
const besidesSteps = (of: Snapshot): string => {
  // Rust puts the one that took the last step first: that order is no change (#316).
  const sessions = byStart(of.sessions);
  return sessions.map(toneOf).join() + JSON.stringify({ ...of, sessions }, (key, value: unknown) => (STEPS.has(key) ? undefined : value));
};

/**
 * Agents' list open, and only steps came: each row's words change where they
 * are, and nothing is drawn again, so nothing blinks under the pointer
 * (#316). `false` when that is not enough: helpers, a conversation open, a
 * row that is not there.
 */
function stepsInPlace(): boolean {
  if (historyOpen() || snapshot.sessions.some((s) => s.helpers.length > 0)) return false;
  const rows = new Map([...root.querySelectorAll<HTMLElement>(".agent-row[data-session]")].map((row) => [row.dataset.session, row]));
  if (rows.size !== snapshot.sessions.length) return false;
  const changes: [HTMLElement, string][] = [];
  for (const session of snapshot.sessions) {
    const row = rows.get(sessionKey(session));
    const age = row?.querySelector<HTMLElement>(".rev-age");
    const doing = row?.querySelector<HTMLElement>(".agent-doing");
    const trail = row?.querySelector<HTMLElement>(".agent-trail") ?? null;
    const tag = row?.querySelector<HTMLElement>(".tag");
    const words = agentWords(session);
    if (!age || !doing || !tag || (trail === null) !== (words.trail === "")) return false;
    changes.push([age, waited(new Date(session.last_event_ms).toISOString())], [doing, words.doing]);
    if (trail) changes.push([trail, words.trail]);
    const label = `${agentName(session.key.agent)} · ${sessionLabel(session)}`;
    tag.title = label;
    tag.setAttribute("aria-label", label);
  }
  for (const [node, text] of changes) if (node.textContent !== text) node.textContent = text;
  return true;
}

/** Who works now, for the open island's top line. */
const atWorkNow = (): number => snapshot.sessions.filter((s) => s.state === "working" || s.state === "thinking").length;

/** "● 4 waiting for you · 3 working", or "● all good". */
function statusLine(waiting: Waiting): HTMLElement {
  const node = el("small");
  const count = waiting.lines.length;
  node.append(el("span", `tone-${count > 0 ? waiting.tone : "green"}`, `● ${count > 0 ? t("needs.count", count) : t("needs.none")}`));
  const busy = atWorkNow();
  if (busy > 0) node.append(el("span", undefined, t("side.working", busy)));
  return node;
}

/** The open island (its sidebar, its line, its section); only the section of what is not used is left out: no GitHub, no Atlantis. */
function openNodes(shown: Section, waiting: Waiting): HTMLElement[] {
  const accounts = github?.enabled ? shownAccounts(github.accounts) : [];
  const reviews = reviewsNow();
  const mine = accounts.reduce((n, { summary }) => n + Math.max(summary.mine_total, summary.mine.length), 0);
  const work: SideItem[] = [{ id: "tasks", count: tasksNow().tasks.filter((task) => task.when === "late" || task.when === "today").length }, { id: "agents", count: snapshot.sessions.length }];
  const jira = jiraWaits();
  work.push({ id: "jira", count: jira ? 1 : 0, tone: jira?.state === "asking" ? "amber" : "blue", live: jiraBusy() !== null });
  if (accounts.length > 0) work.push({ id: "prs", count: reviews.count + mine });
  if (atlantisCards().length > 0) atlantisSeen = true;
  if (atlantisSeen) work.push({ id: "atlantis", count: atlantisCards().length });
  // Its section gone (GitHub turned off, say): Home, always there.
  const section = shown === "notices" || shown === "terminal" || shown === "cleanup" || shown === "settings" || (shown === "music" && musicThere()) || work.some((item) => item.id === shown) ? shown : "notices";
  view = section;
  const over: HTMLElement[] = [];
  if (section === "notices") homeAt = Date.now();
  else if (cameFrom && cameFrom !== section) {
    const to = cameFrom;
    over.push(button("main-back", `‹ ${t(`tabs.${to}`)}`, () => pick(to)));
  }
  let body: HTMLElement;
  if (section === "settings") body = settingsNode([...over, ...stoppedLine(), ...reminderStrip()]);
  else {
    body = el("div", `main main--${section}`);
    body.dataset.scroll = `main ${section}`;
    body.append(...over, ...sectionItems(section, accounts, reviews, waiting));
  }
  body.classList.toggle("main--enter", entering);
  entering = false;
  return [
    ...sidebar({
      mascot: mascotNode(),
      touch: poke,
      status: statusLine(waiting),
      home: { id: "notices", count: waiting.lines.length, tone: waiting.tone },
      work,
      tools: [{ id: "terminal", live: shellLive() }, { id: "cleanup", say: cleanupSays() }],
      foot: musicThere() ? musicFoot(section === "music", () => pick("music")) : null,
      shown: section,
      width: sideNow,
      fixed: standing(),
      pick,
      dropped: render,
    }),
    body,
    ...undoToast(),
  ];
}

/** A section's name, and what it shows. */
function sectionHead(section: "agents" | "prs" | "atlantis"): HTMLElement {
  const words = el("div");
  words.append(el("h2", undefined, t(`tabs.${section}`)), el("p", undefined, t(`side.about.${section}`)));
  const head = el("div", "main-head");
  head.append(words);
  if (section === "prs" && github?.enabled && github.accounts.some((a) => a.summary)) head.append(whoButton(render));
  return head;
}

/** An agent stopped on a card, seen from a section that does not show it. */
function stoppedLine(): HTMLElement[] {
  const [first] = snapshot.approvals;
  if (!first) return [];
  const line = button("stopped", "", () => goToCards(first.request_id));
  line.append(...cardLine(first), el("span", "say-act", `${t("needs.answer")} ›`));
  return [line];
}

/** What a notice's box and a pull request's row may do. */
const boxActions: BoxActions = { act: actOn, pull: pullByUrl, mine: ownPull, replier: replierOf, open: openLink };

/** The hidden ones open (#308), and the ones that merged before today, until the island starts again. */
let hiddenShown = false;
let beforeShown = false;

/** The title of a part of PRs behind a click. */
function foldLine(title: string, shown: boolean, key: string, toggle: () => void): HTMLElement {
  const line = el("div", "main-title", `${title} `);
  const show = keepFocus(button("btn-text", `${t(shown ? "prs.hideAgain" : "prs.see")} ${shown ? "▴" : "▾"}`, () => {
    toggle();
    render();
  }), `prs ${key}`);
  show.setAttribute("aria-expanded", String(shown));
  line.append(show);
  return line;
}

/** PRs (#305): what asks for your review, yours, the ones that ended, and what was said on any other. */
function pullItems(accounts: ReturnType<typeof shownAccounts>, reviews: ReturnType<typeof reviewsNow>, waiting: Waiting): HTMLElement[] {
  for (const row of reviews.rows) if (row.fresh) reviewsSeen.add(row.key);
  const stand = activeNotices();
  const actions: PullActions = {
    ...boxActions,
    redraw: render,
    writer: atlantisWriter,
    reader: readerOf,
    reviewer: reviewerOf,
    shown: prOpen,
    toggle: (url) => {
      prOpen = prOpen === url ? null : url;
      scrollToPull = prOpen !== null;
      render();
    },
    notices: (url) => stand.filter((n) => n.github && pullOf(n.github.url) === url),
    done: (url) => {
      const need = waiting.needs.find((n) => n.key === url);
      return need ? () => markDone(need) : null;
    },
    lit: isLit,
  };
  const mine = accounts.reduce((n, { summary }) => n + Math.max(summary.mine_total, summary.mine.length), 0);
  const ended = endedByDay(endedPulls(), Date.now());
  const openBefore = ended.before.some((pull) => pull.url === prOpen);
  // A click from elsewhere may lead to one of them: they stay open after it.
  if (openBefore) beforeShown = true;
  const endedList = (pulls: PullRequest[]): HTMLElement => endedRows(pulls, (pull) => merged.has(pull.url), actions);
  const { listed, hidden } = quietPulls();
  const merged = new Set(accounts.flatMap(({ summary }) => summary.approved_merged.map((p) => p.url)));
  const others = waiting.needs.flatMap((need) => need.notices).filter((n) => n.github && !isAtlantis(n) && !inPulls(n.github.url));
  return [
    ...(github ? whoPanel(accounts.map(({ summary }) => summary), github.people, render) : []),
    el("div", "main-title", t("prs.review", reviews.count)),
    reviewRows(reviews.rows, reviews.more, actions),
    ...(others.length > 0 ? [el("div", "main-title", t("prs.others")), ...others.map((n) => noticeBox(n, boxActions, isLit(n.key)))] : []),
    el("div", "main-title", t("prs.mine", mine)),
    ownRows(accounts, actions),
    ...(ended.today.length > 0 ? [el("div", "main-title", t("prs.endedToday", ended.today.length)), endedList(ended.today)] : []),
    ...(ended.before.length > 0 ? [foldLine(t("prs.endedBefore", ended.before.length), beforeShown, "before", () => {
      beforeShown = !beforeShown;
      if (openBefore) prOpen = null;
    }), ...(beforeShown ? [endedList(ended.before)] : [])] : []),
    ...(listed.length > 0 ? [el("div", "main-title", t("prs.quiet", listed.length)), quietRows(listed, actions)] : []),
    ...(hidden.length > 0 ? [foldLine(t("prs.hidden", hidden.length), hiddenShown, "hidden", () => (hiddenShown = !hiddenShown)), ...(hiddenShown ? [quietRows(hidden, actions)] : [])] : []),
  ];
}

/** What came since you last looked, without what still waits for you. */
const newsNow = (waiting: Waiting): number => newsCount(happenedNow(dayNow().entries, waitingKeys(waiting)), dayNow().seen_ms);
const waitingKeys = (waiting: Waiting): Set<string> => new Set(waiting.needs.flatMap((need) => need.notices.map(dayKey)));

/** Home (#305): what waits for you, then what happened. */
function homeItems(accounts: ReturnType<typeof shownAccounts>, reviews: ReturnType<typeof reviewsNow>, waiting: Waiting): HTMLElement[] {
  const now = Date.now();
  const { entries, seen_ms } = dayNow();
  const told = happenedNow(entries, waitingKeys(waiting));
  return [
    homeHead(entries, now),
    ...(updateAsk ? [updateQuestionBox()] : []),
    ...updatePills(),
    ...(steps ? [firstSteps()] : []),
    glances(glancesNow(accounts, reviews), pick),
    ...waitingRows(waiting.lines),
    ...homeTasks(),
    ...happenedRows(told, seen_ms, newsCount(told, seen_ms), now, {
      go: goToEntry,
      place: (entry) => {
        const place = placeOf(entry);
        return place ? `${t(`tabs.${place}`)} ›` : "GitHub ↗";
      },
      seen: () => {
        sawDay(Date.now());
        render();
      },
      redraw: render,
    }),
  ];
}

/** The other sections at a glance; only the ones the sidebar has. */
function glancesNow(accounts: ReturnType<typeof shownAccounts>, reviews: ReturnType<typeof reviewsNow>): Glance[] {
  const busy = snapshot.sessions.filter((s) => s.state === "working" || s.state === "thinking");
  const folders = [...new Set(busy.map((s) => s.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? s.key.agent))];
  const { tasks } = tasksNow();
  const late = tasks.filter((task) => task.when === "late").length;
  const next = tasks.filter((task) => task.when === "today" && task.time && task.time >= nowHere().slice(11)).sort((a, b) => (a.time ?? "").localeCompare(b.time ?? ""))[0];
  const cards: Glance[] = [{ id: "tasks", say: t("tasks.forToday", tasks.filter((task) => task.when === "today").length), small: late > 0 ? t("tasks.late", late) : next?.time ? t("tasks.nextAt", next.time, next.title) : t("tasks.noNext"), bad: late > 0 }, { id: "agents", say: t("side.working", busy.length), small: folders.join(", ") || t("home.noAgents") }];
  if (accounts.length > 0) {
    const mine = accounts.flatMap(({ summary }) => summary.mine);
    const broken = mine.filter((pull) => pull.checks === "failing").length;
    const count = reviews.count + accounts.reduce((n, { summary }) => n + Math.max(summary.mine_total, summary.mine.length), 0);
    cards.push({ id: "prs", say: t("home.openPulls", count), small: broken > 0 ? t("home.broken", broken) : t("home.noneBroken"), bad: broken > 0 });
  }
  if (atlantisSeen) {
    const first = atlantisNow.find(runsForYou);
    const plan = first?.pull.plan;
    cards.push({
      id: "atlantis",
      say: atlantisRuns > 0 ? t("home.running", atlantisRuns) : t("home.atlantisIdle"),
      small: first && plan ? `#${first.pull.number} · ${plan.stage === "applying" ? "apply" : "plan"}${plan.env ? ` · ${plan.env}` : ""}` : t("home.noPlan"),
    });
  }
  return cards;
}

function sectionItems(section: Exclude<Section, "settings">, accounts: ReturnType<typeof shownAccounts>, reviews: ReturnType<typeof reviewsNow>, waiting: Waiting): HTMLElement[] {
  switch (section) {
    case "agents":
      return [...reminderStrip(), sectionHead(section), ...cardsInView(), ...agentItems(snapshot.sessions.length)];
    case "prs":
      return [...stoppedLine(), ...reminderStrip(), sectionHead(section), ...pullItems(accounts, reviews, waiting)];
    case "tasks":
      return [...stoppedLine(), ...reminderNow(dueTasks()[0] ?? null), ...taskItems(taskActions)];
    case "jira":
      return [...stoppedLine(), ...reminderStrip(), ...jiraItems(requestsView(), jiraActions)];
    case "atlantis": {
      const cards = atlantisCards();
      return [...stoppedLine(), ...reminderStrip(), sectionHead(section), cards.length > 0 ? atlantisList(cards) : sectionEmpty(section, mascot)];
    }
    case "terminal":
      return [...stoppedLine(), ...reminderStrip(), ...shellItems()];
    case "cleanup":
      return [...stoppedLine(), ...reminderStrip(), ...cleanupItems(render)];
    case "music":
      return [...stoppedLine(), ...reminderStrip(), ...musicItems(() => void settingsAt("music"))];
    default:
      return homeItems(accounts, reviews, waiting);
  }
}

/** Agents: the box to start a conversation (#263), over the ones at work now or every conversation on this computer (#262). */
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
  // Failed, and its conversation is over: it has no row, only what it had to say.
  const live = new Set(snapshot.sessions.map(sessionKey));
  top.push(...[...unseen.values()].filter((n) => n.tone === "red" && !live.has(n.key)).map((n) => noticeBox(n, boxActions, isLit(n.key))));
  if (count === 0) return top.length > 2 ? top : [...top, sectionEmpty("agents", mascot)];
  return [
    ...top,
    ...byUrgency(snapshot.sessions, toneOf).map((session) => {
      const tone = toneOf(session);
      const ago = waited(new Date(session.last_event_ms).toISOString());
      // Its words change in place (#316): the click takes the session as it is then.
      const row = agentRow(session, agentTag(session, tone, sessionLabel(session)), tone, ago, () => acknowledgeSession(snapshot.sessions.find((s) => sessionKey(s) === sessionKey(session)) ?? session));
      row.dataset.session = sessionKey(session);
      if (session.key.session_id === just) row.classList.add("agent-just");
      const lights = isLit(sessionKey(session)) ? " lit" : "";
      // Until you click it: its question, where it failed, or what it took.
      const detail = tone === "gray" ? [] : agentDetail(session);
      if (session.helpers.length === 0 && detail.length === 0) {
        row.className += lights;
        return row;
      }
      const group = el("div", `agent-group tone-${tone}${lights}`);
      group.append(row, ...detail, ...(session.helpers.length > 0 ? [helperRows(session, sessionKey(session), mascot, render)] : []));
      return group;
    }),
  ];
}

/** The box, with the folders the agents at work are in to pick from. */
function box(): HTMLElement {
  const folders = [...new Set(snapshot.sessions.map((s) => s.cwd).filter((c): c is string => Boolean(c)))];
  return askBox(requestsView(), folders, [jiraPuck(goToJira)]);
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

/** Atlantis (#173): a card per pull request, one open. */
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
  for (const watched of cards) {
    const card = atlantisCard(watched, watched.pull.url === open, actions);
    card.classList.toggle("lit", isLit(watched.pull.url));
    list.append(card);
  }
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
  height: Math.min(shownSize()[1], Math.ceil(rect.height)),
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
    review: () => {
      void openOnboarding();
    },
    install: (token) => void installHooks(token),
    cancel: () => {
      onboarding = { phase: "closed" };
      render();
    },
    answer: (enabled) => void answerUpdates(enabled),
    settings: (at) => void settingsAt(at),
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
  // Before the first notice: what was marked done stays so, and what comes joins the day (#305).
  await loadDay();
  for (const key of dayNow().done) seenNotices.add(key);
  listenForDrags();
  listenForResizes();
  let awayChanged = false;
  await listen<ReplyTurn>(REPLY_EVENT, ({ payload }) => replyTurn(payload));
  await listen<boolean>(AWAY_EVENT, ({ payload }) => {
    awayChanged = true;
    away = payload;
    // Back to what came meanwhile: a napping mascot wakes for it (#145).
    if (!away && (cardWhileAway || cameAway)) stir();
    if (away) {
      // The notch is drawn once more without the phrase, then waits. An
      // island left open by a click folds: open, every event redraws it (#51).
      quiet();
      awayDrawn = false;
      foldNow();
    } else if (cardWhileAway) {
      cardWhileAway = false;
      // Back with an agent waiting: its card comes first, and rings once (#157).
      if (cardIds().length > 0 && soundReady) playSound("amber");
    }
    // Back: the first steps that waited for somebody to look open now (#264).
    if (!away && stepsOwed && revealed) reveal();
    render();
    // The reminders that came meanwhile (#307).
    if (!away) void tasksTick();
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
  await listen<CleanupView>(CLEANUP_EVENT, ({ payload }) => {
    // Elsewhere, what it tells, and the sidebar's size once it is known.
    const says = (): string => JSON.stringify([cleanupWarned(), payload.measuring ? "" : cleanupSays()]);
    const before = says();
    setCleanup(payload);
    if (view === "cleanup" || says() !== before) render();
  });
  void api.cleanupView().then((now) => {
    setCleanup(now);
    if (cleanupWarned().length > 0) render();
  }).catch(() => { /* Nothing measured yet, then. */ });
  whenMusicChanges(render);
  let musicChanged = false;
  await listen<MusicView>(MUSIC_EVENT, ({ payload }) => {
    musicChanged = true;
    const before = musicKey();
    setMusic(payload, view === "music");
    // Closed, only what its bars say; folded with nobody looking, not even that.
    if (view !== null || drawnMode === "peek" || musicKey() !== before) render();
  });
  void api.musicView().then((now) => {
    if (musicChanged) return;
    setMusic(now);
    if (musicThere()) render();
  }).catch(() => { /* Nothing plays, then. */ });
  let siteChanged = false;
  await listen<MusicSite>(MUSIC_SITE_EVENT, ({ payload }) => {
    siteChanged = true;
    setMusicSite(payload);
    if (view === "music") render();
  });
  void api.musicSite().then((now) => {
    if (!siteChanged) setMusicSite(now);
  }).catch(() => { /* Not signed in, then. */ });
  let jiraChanged = false;
  await listen<JiraItem[]>(JIRA_EVENT, ({ payload }) => {
    jiraChanged = true;
    const ended = setJira(payload);
    if (ended && soundReady && !away && !(modeNow() === "open" && view === "jira")) playSound(ended === "done" ? "bot" : "botSad");
    render();
  });
  void api.jiraView().then((view) => {
    if (jiraChanged || view.length === 0) return;
    setJira(view);
    sawJira();
    render();
  }).catch(() => { /* Nothing asked yet, then. */ });
  let analysesChanged = false;
  await listen<AnalysisView[]>(ANALYSIS_EVENT, ({ payload }) => {
    analysesChanged = true;
    setAnalyses(payload);
    // It comes later than the notice, in silence.
    render();
  });
  void api.analysisView().then((view) => {
    if (analysesChanged) return;
    setAnalyses(view);
    render();
  }).catch(() => { /* The next one's event brings them all. */ });
  let photosChanged = false;
  await listen<Record<string, string>>(GITHUB_PHOTOS_EVENT, (event) => {
    photosChanged = true;
    setPhotos(event.payload);
    render();
  });
  // Settings' Update and restart over the island's conversations: the island asks (#265).
  await listen(UPDATE_ASK_EVENT, askBeforeUpdating);
  // What's new's "See where it is" (#265): open on that section, as a click would, but without the keys.
  await listen<IslandTab>(ISLAND_SHOW_EVENT, ({ payload }) => {
    if (!ISLAND_TABS.includes(payload)) return;
    closeFan();
    // The user's now: the update question or the first steps closing no longer let it go.
    pinnedByItself = false;
    picked = { section: payload, at: Date.now() };
    openOn(payload, false);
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
    if (payload.side !== sideNow) {
      sideNow = payload.side;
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
    setTaskPrefs(payload);
    if (setCleanupPrefs(payload) && view === "cleanup") render();
    if (setMusicPrefs(payload)) render();
    joinNotices = payload.join_notices;
    setLively(payload.lively);
    const relabel = payload.language !== language();
    setLanguage(payload.language);
    if (relabel) {
      // Notices kept from before carry their phrase: made again in this language.
      for (const map of [unseen, requestNotices]) for (const [key, view] of map) map.set(key, view.again());
    }
    const resized = setMascotSize(payload.mascot_size);
    if (!relabel && !resized && mascot === payload.mascot && position === payload.position) return;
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
  // The system's palette, picking a color in Settings, takes it too, and so does Spotify,
  // asked for a song, before it is sent back: not a click elsewhere.
  window.addEventListener("blur", () => {
    if (!settingsPicking() && !musicPicked()) foldAway();
  });
  // Esc puts the fan away (#86), and folds an island a click kept open (#255); the box has its own.
  document.addEventListener("keydown", (event) => {
    if (event.defaultPrevented) return;
    // ↵ and esc answer the card a click went to (#256), before esc folds the island;
    // the box and the fan, open, keep their keys.
    const inView = root.querySelector<HTMLElement>(".permission")?.dataset.card ?? null;
    if (!askOpen() && !fanOpen() && cardKey(event, inView)) return;
    if (view === "notices" && pinned && homeKey(event, root)) {
      event.preventDefault();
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
    if (view === "agents" && agentsView() === "all" && historyOpen()) {
      if (!replyEscape()) closeHistory();
      render();
      return;
    }
    // In All, a question, a "…" open or "Select" goes first.
    if (view === "agents" && agentsView() === "all" && allEscape()) {
      render();
      return;
    }
    // The open task first (#307).
    if (view === "tasks" && closeTask(taskActions)) return;
    if (view === "settings" && settingsEscape()) return;
    if (view === "cleanup" && cleanupEscape()) {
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
    foldNow();
    render();
  });
  // A click that moves about the island (its background, a section, a conversation
  // opened, its older messages, its reply's field) keeps it open until a click outside (#255); one that does
  // something (an answer, a link, the mascot's box) leaves it as it was, and the keyboard where it is.
  root.addEventListener("click", (event) => {
    const control = event.target instanceof Element ? event.target.closest("button, a, input, textarea, select, [role=button], .mascot, .brand-dot") : null;
    const took = !control || control.matches(".side-item, .conv-title, .hist-back, .hist-earlier, .convs-act, .hist-reply .box-field") ? pinByClick() : false;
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
  setShellHooks({
    redraw: render,
    open: () => openOn("terminal"),
    talk: ({ agent, id }) => openConversation(agent === "claude" ? "claude-code" : agent, id),
  });
  setAskHooks(render, (id) => {
    // Sent: the island stays open on the list, the new conversation outlined in it (#263), until a click elsewhere.
    justSent = id;
    staleAll();
    view = "agents";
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
    const before = snapshot;
    snapshot = event.payload;
    // Every step of every agent comes here, and only Agents shows them (#305), in its rows' words (#316).
    if (modeNow() === "open" && drawnMode === "open" && besidesSteps(before) === besidesSteps(snapshot) && (view !== "agents" || stepsInPlace())) return;
    render();
  });
  const [initialSnapshot] = await Promise.all([api.snapshot(), refreshHooksStatus(), api.githubStatus().then((value) => { if (!githubChanged) github = value; }).catch(() => { /* GitHub is optional. */ }), api.githubPhotos().then((urls) => { if (!photosChanged) setPhotos(urls); }).catch(() => { /* Initials meanwhile. */ }), api.updatesStatus().then((value) => { if (!updatesChanged) updates = value; }).catch(() => { /* Without a status the first steps leave updates out until the next event. */ }), api.islandPrefs().then((value) => { if (!islandChanged) { applyLook(value); openSize = value.size ?? OPEN_SIZE; applySize(); setAskLayout(value.box_layout); setWorkingLook(value.working); setMascotSize(value.mascot_size); sideNow = value.side; ({ mascot, position, drags: draggable, join_notices: joinNotices } = value); setSoundPrefs(value); setTaskPrefs(value); setCleanupPrefs(value); setMusicPrefs(value); setLively(value.lively); setLanguage(value.language); } }).catch(() => { /* Keep the island defaults. */ }), api.islandCutout().then((value) => { if (!cutoutChanged) setCutout(value); }).catch(() => { /* Keep the regular layout. */ })]);
  if (!snapshotChanged) snapshot = initialSnapshot;
  render();
  // In the language just read.
  void api.crashLast().then((crash) => {
    if (!crash) return;
    requestNotices.set(CRASH, crashNotice(crash));
    render();
  }).catch(() => { /* Told at the next launch. */ });
  soundReady = true;
  void tasksTick();
  window.setInterval(() => void tasksTick(), TASKS_TICK_MS);
  // What came while Ferlo was closed may be in already (#157).
  if (welcomeOwed || cameAway) render();
}

void start();
