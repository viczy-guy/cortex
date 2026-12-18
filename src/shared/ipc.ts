/**
 * Typed contract with the Rust core. The interfaces mirror the `Serialize`
 * shapes in `cortex-core` / `cortex-app`, and `api` is the only place the UI
 * calls into Rust — if a command or field changes, `npm run check` fails here
 * instead of the UI silently breaking.
 */

import { Channel, invoke } from "@tauri-apps/api/core";

import type { Mascot } from "./mascots";

export type SessionState =
  | "idle"
  | "thinking"
  | "working"
  | "waiting_approval"
  | "waiting_input"
  | "finished"
  | "error";

/** Where a conversation began (#262): the island's are the ones it asked. */
export type ConversationOrigin = "vscode" | "app" | "terminal" | "island" | "other";

/** A conversation Claude Code or the Codex keeps on this computer (#262). */
export interface ConversationListed {
  agent: "claude" | "codex";
  /** The agent's own id: Claude Code's session, the Codex's thread. */
  id: string;
  /** Its title, else its first message, cut; empty with neither. */
  title: string;
  folder: string;
  origin: ConversationOrigin;
  /** When it began and when it last moved, as the agent wrote them (ISO). */
  started: string;
  updated: string;
  /** Your messages and its answers. */
  messages: number;
  /** Its helpers' own conversations. */
  helpers: number;
  pull: { repo: string; number: number; url: string } | null;
  /** Its first message: for the search only. */
  first: string;
  /** Hidden from Ferlo's list: its file stays as it is. */
  hidden: boolean;
}

/** What became of a conversation sent to the Trash (#262): Rust moves only a stopped one. */
export interface TrashedOne {
  agent: ConversationListed["agent"];
  id: string;
  result: "moved" | "running" | "gone" | "failed";
}

/** A command it ran or a file it touched, on one line (#262). */
export type HistoryDid = "ran" | "read" | "edited" | "created" | "deleted" | "searched" | "fetched" | "used";

/** One thing in a conversation's history (#262), in the order it happened. */
export type HistoryEntry =
  | { kind: "you"; text: string; image: boolean }
  | { kind: "agent"; text: string }
  | {
      kind: "tool";
      did: HistoryDid;
      what: string;
      /** Done, failed, or no answer yet. */
      ok: boolean | null;
      added: number;
      removed: number;
      /** You allowed it, or refused it, on its card. */
      asked: boolean | null;
      error: string | null;
    }
  | { kind: "helper"; name: string; ask: string; steps: number | null; ok: boolean | null }
  | { kind: "pull"; repo: string; number: number; url: string }
  | { kind: "error"; text: string };

/** A conversation's last messages, read only when it is opened (#262). */
export interface ConversationHistory {
  entries: HistoryEntry[];
  /** Messages before the first shown. */
  earlier: number;
  folder: string;
  /** What continues it in a terminal, for "Copy the command"; `null` when it cannot. */
  command: string | null;
}

export interface SessionKey {
  agent: string;
  session_id: string;
}

export interface Step {
  at_ms: number;
  label: string;
}

export interface FileChange {
  path: string;
  added: number;
  removed: number;
}

export interface SessionView {
  key: SessionKey;
  state: SessionState;
  prompt: string | null;
  /** What it runs in this turn; at a failure, the last step before it. */
  current: string | null;
  ticker: Step[];
  changes: FileChange[];
  cwd: string | null;
  started_at_ms: number;
  last_event_ms: number;
  /** What its last notification said: the question it waits on (#255). */
  notification: string | null;
  /** Its last request's, once it stopped. */
  receipt: Receipt | null;
  /** Asked from the island (ADR 0006): the request it runs for. */
  request: string | null;
  /** Its helpers (#257), in the order they started. */
  helpers: HelperView[];
  /** It stopped while helpers still worked: it waits on them. */
  stopped: boolean;
}

/** A helper the conversation called (#257): one of Claude Code's own, or one of the user's agents. */
export interface HelperView {
  id: string;
  /** Its kind: "Explore", "aws-security-auditor"; empty when not given. */
  name: string;
  /** What it was asked, when its call said. */
  asked: string | null;
  /** What it runs now; `null` while it thinks. */
  doing: string | null;
  started_ms: number;
  /** Once it stopped; it goes a minute later. */
  finished_ms: number | null;
}

/** What a request took, written as its agent stops (#255): "4 min · 3 files · +40 −12". */
export interface Receipt {
  /** When it stopped, and how long after its prompt. */
  at_ms: number;
  took_ms: number;
  files: number;
  added: number;
  removed: number;
}

export interface QuestionOption {
  label: string;
  description: string;
}

export interface Question {
  question: string;
  header: string;
  options: QuestionOption[];
  multi_select: boolean;
}

/** A card waiting for the user: an approval, or a question when `questions` is not empty. */
export interface PendingApproval {
  request_id: string;
  session: SessionKey;
  tool_name: string;
  detail: string;
  questions: Question[];
  /** The exact change of an Edit, or the whole content of a Write. */
  diff: DiffLine[];
  /** Diff lines left out for size. */
  diff_hidden: number;
  /** What "Always" would remember; `null` when no safe rule exists. */
  always_rule: AlwaysRule | null;
  /** The folder its agent works in: its project's, else where it stands. */
  folder: string | null;
  /** Risks the card names, each a fact Rust found (#256). */
  outside_project: boolean;
  outside_sandbox: boolean;
  created_ms: number;
  /** Asked from the island (ADR 0006): the request it belongs to. Waits 9 minutes; no terminal to answer in. */
  request: string | null;
  /** The helper that asks (#257), by its kind; `null` for the conversation itself. */
  helper: string | null;
}

/** An "Always allow" rule: for Bash, `pattern` is the program name. */
export interface AlwaysRule {
  tool_name: string;
  pattern: string;
}

export interface Snapshot {
  sessions: SessionView[];
  approvals: PendingApproval[];
}

/** Decisions the UI can send for a pending approval. */
export type UiDecision = "allow" | "deny" | "always" | "ask";

/** Question text → chosen label (multi-select: labels joined by ", "). */
export type Answers = Record<string, string>;

export interface DiffLine {
  kind: "same" | "added" | "removed";
  text: string;
}

export interface HooksStatus {
  installed: boolean;
  outdated: boolean;
  settings_path: string;
}

export interface HooksPreview {
  diff: DiffLine[];
  token: string;
  settings_path: string;
  changes: boolean;
}

export interface HooksInstalled {
  backup_path: string | null;
}

/** When Ferlo stopped by itself, which version and where in its code (#305). */
export interface Crash {
  at_ms: number;
  version: string;
  place: string;
}

export const RULES_EVENT = "cortex://rules";
export const HOOKS_EVENT = "cortex://hooks";

/** Pointer entered (`true`) or left (`false`) the island — macOS only. */
export const HOVER_EVENT = "cortex://hover";

/** A click in another app while a card waits — macOS only. */
export const OUTSIDE_CLICK_EVENT = "cortex://outside-click";

/** Name of the state event emitted by the Rust side. */
export const STATE_EVENT = "cortex://state";

export type IslandPosition = "top" | "left" | "right" | "bottom-left" | "bottom-right";

export interface IslandCutout {
  width: number;
  height: number;
}

export const ISLAND_CUTOUT_EVENT = "cortex://island-cutout";

export interface IslandScreen {
  name: string;
  primary: boolean;
  width: number;
  height: number;
}

/** How the island looks and where it sits; sent when Settings changes it. */
export interface IslandPrefs {
  mascot: Mascot;
  position: IslandPosition;
  /** Where it was dragged along its edge, 0 to 1 (#184); `null` is the middle. */
  offset: number | null;
  /** Whether it can be dragged there (#184). */
  drags: boolean;
  screen: string | null;
  sound: boolean;
  /** The lively mascot (#145). */
  lively: boolean;
  /** The language shown (#154): the one picked, else the system's. */
  language: "en" | "pt";
  /** The one picked in Settings; `null` follows the system. */
  language_choice: "en" | "pt" | null;
  /** Personalization (#194): each color as picked, or the app's own, "#rrggbb". */
  color_main: string;
  color_body: string;
  color_bandana: string;
  /** The body as drawn: black or white when the eyes would vanish into the pick. */
  body_shown: string;
  body_fallback: "black" | "white" | null;
  main_picked: boolean;
  /** The app's own colors: the first of each row in Personalization. */
  own_colors: Record<LookColor, string>;
  /** The opening's animation and its sound. */
  opening: boolean;
  opening_sound: boolean;
  /** How the box appears (#86). */
  box_layout: BoxLayout;
  /** The open island's size dragged by its grip (#221); `null` is as it comes. */
  size: [number, number] | null;
  /** The open island's sidebar, in points. */
  side: number;
  /** How the closed island shows an agent at work (#226). */
  working: WorkingLook;
  /** The mascot's size on the island (#254). */
  mascot_size: MascotSize;
  /** Notices alike join until you look (#258). */
  join_notices: boolean;
  /** The notices' sounds (#259): the family, the volume (0 to 100), which notices ring and the quiet hours. */
  sound_family: SoundFamily;
  sound_volume: number;
  sound_for: SoundScope;
  quiet_hours: boolean;
  /** Tasks (#307): minutes before a meeting, minutes between an urgent reminder's sounds, and whether it sounds in the quiet hours. */
  task_lead: number;
  task_again: number;
  task_quiet: boolean;
  /** Cleanup's warnings (#312), and under how many GB free the disk is told. */
  warn_memory: boolean;
  warn_disk: boolean;
  warn_left: boolean;
  warn_disk_under: number;
  /** The music (#314): on the island, its bars on the closed one, Spotify opened with its window, and closed after ten minutes paused. */
  music: boolean;
  music_bars: boolean;
  music_window: boolean;
  music_closes: boolean;
}
/** As `cortex_core::prefs::SOUND_FAMILIES` (#259): glass, wood, or today's notes once. */
export type SoundFamily = "glass" | "wood" | "once";
export const SOUND_FAMILIES: readonly SoundFamily[] = ["glass", "wood", "once"];
/** As `cortex_core::prefs::SOUND_SCOPES` (#259): every notice, amber and red only, or none. */
export type SoundScope = "all" | "needs" | "none";
export const SOUND_SCOPES: readonly SoundScope[] = ["all", "needs", "none"];
/** As `cortex_core::notices::NOTICE_SWITCHES` (#260): GitHub's notices Settings can turn off. */
export type NoticeSwitch = "mention" | "comment" | "changes_requested" | "assigned" | "merged";
export const NOTICE_SWITCHES: readonly NoticeSwitch[] = ["mention", "comment", "changes_requested", "assigned", "merged"];
/** Which switch turns each of GitHub's notices off, as `NoticeKind::switch`; the rest have none. */
export const NOTICE_SWITCH: Partial<Record<GithubNotice["kind"], NoticeSwitch>> = {
  mention: "mention",
  comment: "comment",
  changes_requested: "changes_requested",
  assigned: "assigned",
  merged: "merged",
  merged_unapplied: "merged",
};
/** The open island's sections What's new can point at, as `cortex_core::prefs::ISLAND_TABS`; "notices" is Home. */
export type IslandTab = "notices" | "agents" | "prs" | "atlantis";
/** Settings' parts: each one a place to open Settings at (`SETTINGS_PLACES`). Its cards hold them (`CARDS`, src/settings/parts.ts). */
export const SETTINGS_PAGES = ["overview", "notices", "island", "look", "general", "skills", "about", "tasks", "agents", "reviewer", "github", "cleanup", "music", "suggestion"] as const;
export type SettingsPage = (typeof SETTINGS_PAGES)[number];
export const ISLAND_TABS: readonly IslandTab[] = ["notices", "agents", "prs", "atlantis"];
/** What an agent has installed (#227), by name and what for: only shown. */
export interface ExtensionItem {
  name: string;
  about: string;
}
export interface ExtensionPlugin {
  name: string;
  about: string;
  /** Its skills' names. */
  skills: string[];
}
export interface AgentExtensions {
  plugins: ExtensionPlugin[];
  skills: ExtensionItem[];
  agents: ExtensionItem[];
  /** The commands that come with it (Claude Code's). */
  builtin: string[];
}
export interface ExtensionsView {
  /** `null` while Claude Code's answer has not come. */
  claude: AgentExtensions | null;
  claude_found: boolean;
  /** Its answer is on the way; `false` with no answer: it could not be read. */
  claude_pending: boolean;
  codex: AgentExtensions;
  codex_found: boolean;
}
/** The agent's icon in a turning ring, the mascot at work, a light round the edge, or only the notices. */
export const WORKING_LOOKS = ["ring", "mascot", "light", "quiet"] as const;
export type WorkingLook = (typeof WORKING_LOOKS)[number];
export const MASCOT_SIZES = ["small", "medium", "large"] as const;
export type MascotSize = (typeof MASCOT_SIZES)[number];
/** The mascot's width on the island and the folded island's height (#254): 18, 24 or 30 points tall. */
export const MASCOT_SIZE: Record<MascotSize, { width: number; notch: number }> = {
  small: { width: 30, notch: 30 },
  medium: { width: 40, notch: 36 },
  large: { width: 50, notch: 44 },
};
export type LookColor = "main" | "body" | "bandana";
export type OpeningSwitch = "animation" | "sound";
/** The row of icons over the box, one field alone, or a fan out of the island. */
export type BoxLayout = "row" | "field" | "fan";
export const ISLAND_PREFS_EVENT = "cortex://island-prefs";
/** An open Settings window goes to a place ("reviewer"). */
export const SETTINGS_AT_EVENT = "cortex://settings-at";

/** Where the lively mascot looks (#145): sent when it changes, and once a minute while the mouse moves. */
export interface Gaze {
  /** -1 (left) to 1 (right). */
  x: number;
  /** -1 (up) to 1 (down). */
  y: number;
  near: boolean;
  /** `false` while the screen is locked: nothing may repaint (#51). */
  awake: boolean;
}
export const GAZE_EVENT = "cortex://gaze";
export const ISLAND_SCREENS_EVENT = "cortex://island-screens";

export interface AutostartStatus {
  enabled: boolean;
  /** `false` for a dev build or an app still on its disk image. */
  available: boolean;
}

export interface UpdateStatus {
  /** `null` until the user answers the first-run question. */
  enabled: boolean | null;
  state: "unsupported" | "off" | "idle" | "checking" | "downloading" | "ready" | "error";
  /** The new version, while it downloads and once it is ready. */
  version: string | null;
  message: string | null;
  /** "When they finish" (#265): it starts by itself once the island's conversations end. */
  waiting: boolean;
}

/** The last install that failed (#265): what "Report the problem" writes in the suggestion. */
export interface UpdateFailure {
  from: string;
  to: string;
  message: string;
}

export const UPDATES_EVENT = "cortex://updates";
/** Updating now would stop the island's conversations: the island asks first (#265). */
export const UPDATE_ASK_EVENT = "cortex://update-ask";
/** The island opens on this tab (`island_show`, #265). */
export const ISLAND_SHOW_EVENT = "cortex://island-show";
/** The install's refusals (`updates::STARTED`, `CARDS`, `GONE`): something of the island's started while the update screen showed, a card waits for an answer, the package went. */
export const UPDATE_STARTED = "started";
export const UPDATE_CARDS = "cards";
export const UPDATE_GONE = "gone";
export const OPENING_CLOSED_EVENT = "cortex://opening-closed";
/** Nobody is looking (`true`: locked, idle ten minutes, asleep) or somebody is back (#157). */
export const AWAY_EVENT = "cortex://away";
/** Where a reply is (#261): held, Undo open until `until_ms` (the clock's time); sending, Undo too late. */
export const REPLY_EVENT = "cortex://reply";
export interface ReplyTurn {
  ticket: number;
  phase: "held" | "sending";
  until_ms: number;
}

/** Requests asked from the island (#86, ADR 0006). */
export type RequestAgent = "claude-code" | "codex";
/** How much the agent does without asking (#219); the Codex has no "manual". */
export type RequestMode = "manual" | "edits" | "plan" | "auto";
export type RunState = "waiting" | "running" | "done" | "failed" | "stopped";
export interface RequestRecord {
  id: string;
  agent: RequestAgent;
  /** "" is the agent's own default. */
  model: string;
  /** `null` for a request from before there was a choice. */
  mode: RequestMode | null;
  folder: string;
  prompt: string;
  started_ms: number;
  ended_ms: number | null;
  state: RunState;
  answer: string;
  /** The agent's conversation, to go on with it. */
  session: string | null;
  /** The conversation it belongs to (#225): the first request's id; `null` for a first request. */
  chat: string | null;
  files: string[];
  refused: number;
  unanswered: number;
  /** A code from Ferlo (`missing-agent`, `missing-relay`, `folder-changed`) or the CLI's own words. */
  error: string | null;
  current: string | null;
  /** The mini reviewer was on when it was asked (Claude Code only). */
  reviewer: boolean;
  review: RequestReview | null;
}
export interface ReviewPoint {
  file: string;
  line: number | null;
  text: string;
}
/** What the mini reviewer found on a request. */
export interface RequestReview {
  state: "running" | "done" | "failed";
  points: ReviewPoint[];
  error: string | null;
  dismissed: boolean;
}
export type ReviewLook = "logic" | "security" | "tests" | "clarity" | "performance";
/** The mini reviewer (ADR 0006, 12): experimental, off by default, only reads. */
export interface Reviewer {
  on: boolean;
  name: string;
  color: string;
  looks: ReviewLook[];
  strictness: "light" | "normal" | "strict";
  model: "same" | "fast";
  /** Up to 300 characters: changes what it comments on, never what it may do. */
  instruction: string;
  /** It reads the pull requests that ask for your review (#305); `null`: not answered yet, so off. */
  pulls: boolean | null;
  pulls_model: "same" | "fast";
}
/** What Claude said of a pull request (#305): an opinion, and never whether to approve. */
export interface Analysis {
  risk: "low" | "medium" | "high";
  why: string;
  summary: string;
  points: { file: string; line: number | null; text: string }[];
  /** It has a text speaking to an AI: the risk is high. */
  talks_to_ai: boolean;
  /** How many of its files were read, of how many. */
  read: number;
  files: number;
}
export type AnalysisView = { url: string } & ({ state: "reading" } | { state: "done"; analysis: Analysis } | { state: "failed"; error: string });
/** A model as the agent's own CLI lists it (#219): `id` "" is its default. */
export interface ModelInfo {
  id: string;
  name: string;
  about: string;
  /** The efforts it takes, lowest first; none: no choice. */
  efforts: string[];
}
export interface RequestAgentView {
  id: RequestAgent;
  /** Where Ferlo found its CLI; `null`: not installed. */
  path: string | null;
  /** Its default first. */
  models: ModelInfo[];
  /** Its modes, its default first (#219). */
  modes: RequestMode[];
  /** Claude Code says Ultracode can be turned on. */
  ultracode: boolean;
}
/** A conversation (#225): requests that went on with each other. */
export interface RequestChat {
  id: string;
  /** Yours, or its first message's first line. */
  name: string;
  named: boolean;
  agent: RequestAgent;
  folder: string;
  /** Its requests' ids, oldest first. */
  records: string[];
  /** One of its requests is still waiting or running: one message at a time. */
  busy: boolean;
  /** The session to go on with: the newest request's that has one. */
  session: string | null;
}
export interface RequestsView {
  /** The requests of the conversations shown, newest first. */
  records: RequestRecord[];
  /** The last conversations, newest first (#225). */
  chats: RequestChat[];
  agents: RequestAgentView[];
  /** Each agent's last choices; `null` and "" are the agent's own. */
  last: {
    agent: RequestAgent | null;
    claude_model: string;
    codex_model: string;
    claude_mode: RequestMode | null;
    codex_mode: RequestMode | null;
    claude_effort: string;
    codex_effort: string;
    folder: string | null;
  };
  folders: string[];
  running: number;
  reviewer: Reviewer;
}
export const REQUESTS_EVENT = "cortex://requests";
/** Where each analysis of a pull request is (#305). */
export const ANALYSIS_EVENT = "analysis";
export const REQUEST_REVIEW_EVENT = "cortex://request-review";
export const REQUEST_DONE_EVENT = "cortex://request-done";
export const REQUEST_UNANSWERED_EVENT = "cortex://request-unanswered";
/** One thing that happened (#305): its title, its time and where it leads; never a conversation's words. */
export interface DayEntry {
  key: string;
  at_ms: number;
  /** When Ferlo knew of it: new is by this. */
  came_ms: number;
  area: "agents" | "prs" | "infra";
  tone: "green" | "blue" | "atlantis" | "amber" | "red";
  say: string;
  place: string;
  agent?: string;
  session?: string;
  url?: string;
}
/** What Home keeps on disk, for two days at most. */
export interface Day {
  entries: DayEntry[];
  /** What came after it is new. */
  seen_ms: number;
  /** The notices marked done, by their keys. */
  done: string[];
}
/** A task (#307), as `cortex_core::tasks` keeps it: its days "2026-12-16", its hours "14:05", its moments "2026-12-16T14:05", where you are. */
export interface Task {
  id: string;
  title: string;
  note: string;
  steps: { text: string; done: boolean }[];
  links: TaskLink[];
  priority: "normal" | "important" | "urgent";
  day: string | null;
  time: string | null;
  /** Minutes before it the island tells. */
  lead: number;
  repeat: "daily" | "weekdays" | "weekly" | null;
  done: string | null;
  later: string | null;
  told: string | null;
}
/** What a task is tied to: a pull request's address, or a conversation's agent and id. */
export interface TaskLink {
  kind: "pr" | "plan" | "session";
  to: string;
  label: string;
}
export type TaskWhen = "late" | "today" | "tomorrow" | "soon" | "none" | "done";
export interface TasksView {
  tasks: (Task & { when: TaskWhen })[];
  /** The reminders not answered yet, by their ids, the most urgent first. */
  due: string[];
  agenda: { day: string; ids: string[] }[];
  /** When any of it changes by itself. */
  next: string;
  added: { id: string; moved: boolean } | null;
}
/** The Jira bot's conversation (#309), as `cortex_core::jira` keeps it. */
export interface JiraStep {
  did: "card" | "cards" | "comments" | "moves" | "projects" | "page" | "pages";
  /** The card's key, or the words it looked for; empty when neither. */
  what: string;
  /** `null` while it runs. */
  ok: boolean | null;
}
export interface JiraLine {
  /** An item of a list. */
  item: boolean;
  /** `url`: a page on a site of yours. */
  pieces: { text: string; strong: boolean; code: boolean; url: string | null }[];
}
export interface JiraChange {
  kind: "comment" | "move" | "edit" | "create";
  /** The card, or a new one's project. */
  key: string;
  /** The site it goes to, when you have more than one. */
  site: string | null;
  /** Its name; empty when it was not read. */
  title: string;
  url: string | null;
  /** The comment, or a new card's description. */
  text: string | null;
  /** `name` empty: where the card stands. `before` `null`: not read. */
  rows: { name: string; before: string | null; after: string }[];
  made: boolean | null;
}
export interface JiraItem {
  id: number;
  ask: string;
  state: "reading" | "asking" | "changing" | "done" | "refused" | "stopped" | "failed";
  steps: JiraStep[];
  answer: JiraLine[];
  changes: JiraChange[];
  /** What it said once they were made. */
  after: JiraLine[];
  error: string | null;
}
export const JIRA_EVENT = "cortex://jira";
/** A folder that could go to the Trash (#310), as `cortex_core::cleanup::Folder`. */
export interface CleanupFolder {
  kind: "xcode" | "rust" | "node" | "downloaded" | "apps";
  path: string;
  name: string;
  place: string;
  bytes: number;
  used_ms: number | null;
  busy: boolean;
  marked: boolean;
}
/** Something an agent left running. */
export interface CleanupLeft {
  pid: number;
  name: string;
  folder: string | null;
  agent: "claude" | "codex";
  open: boolean;
  since_ms: number;
  bytes: number;
}
export interface CleanupView {
  /** Grows with each change. */
  turn: number;
  mac: boolean;
  measuring: boolean;
  measured: boolean;
  disk: { total: number; free: number } | null;
  memory: { total: number; used: number; pressure: "normal" | "high" | "critical" } | null;
  left: CleanupLeft[];
  /** The open ones, the one that takes the most first; `stays`: not offered to quit. */
  apps: { pid: number; name: string; bytes: number; stays: "ferlo" | "mac" | null }[];
  folders: CleanupFolder[];
  /** Why none is listed: the folders you chose could not be read. */
  unread: string | null;
  docker: number | null;
  trash: number | null;
  downloads: { count: number; bytes: number } | null;
  /** What it tells by itself (#312), until it is over or put away; `left`, by its pid. */
  warnings: { memory: boolean; disk: boolean; left: number[] };
}
/** One of Cleanup's warnings, as `cortex_core::cleanup::warn::About`. */
export type CleanupWarning = keyof CleanupView["warnings"];
/** As `cortex_core::cleanup::warn::DISK_UNDER`, in GB. */
export const DISK_UNDER = [10, 20, 50] as const;
/** What became of what you confirmed; `docker` and `trash`, null when not asked for. */
export interface Cleaned {
  count: number;
  bytes: number;
  busy: string[];
  failed: string[];
  docker: boolean | null;
  trash: boolean | null;
}
export const CLEANUP_EVENT = "cortex://cleanup";

export const MUSIC_EVENT = "cortex://music";
export interface MusicTrack {
  id: string;
  name: string;
  artist: string;
  album: string;
  /** 0 when Spotify did not say. */
  ms: number;
  /** Where its small cover is: `musicCovers` brings it. */
  cover: string | null;
}
/** As `cortex_core::music::Repeat`. */
export const REPEATS = ["off", "list", "one"] as const;
export type MusicRepeat = (typeof REPEATS)[number];
/** As `MusicView` in src-tauri's music.rs (#314). */
export interface MusicView {
  installed: boolean;
  running: boolean;
  /** Whether the Mac lets Ferlo ask things of Spotify. */
  access: "allowed" | "ask" | "asking" | "denied";
  /** The last thing asked of it had no answer. */
  silent: boolean;
  opening: boolean;
  /** As of `at`. */
  now: { playing: boolean; track: MusicTrack | null; position: number; at: number };
  /** `null` until it was asked. */
  volume: number | null;
  shuffle: boolean | null;
  repeat: MusicRepeat;
  cover: string | null;
  /** The song it is of, once it came or there is none. */
  cover_of: string | null;
  played: MusicTrack[];
  /** Of those, the ones a skip went over (#316). */
  skipped: string[];
  bytes: number | null;
}
export type MusicAsk =
  | { do: "play" | "pause" | "next" | "previous" }
  | { do: "seek"; ms: number }
  | { do: "volume"; level: number }
  | { do: "repeat"; mode: MusicRepeat }
  | { do: "shuffle"; on: boolean }
  /** One that played; or one of `list`, which goes on from it. */
  | { do: "track"; id: string; list?: string }
  /** On to a song `by` places ahead, `past` times the same one on the way. */
  | { do: "skip"; to: string; by: number; past: number };
export type MusicChoice = "shown" | "bars" | "window" | "closes";

export const MUSIC_SITE_EVENT = "cortex://music-site";
/** Where Spotify's site sends you back to: what you register with your app there. `back` in cortex-core's music/site.rs. */
export const MUSIC_BACK = "http://127.0.0.1:8888/callback";
/** As `List` in cortex-core's music/site.rs. */
export interface MusicList {
  uri: string;
  kind: "playlist" | "album" | "liked";
  name: string | null;
  total: number;
  read: number;
}
/**
 * As `Song` in cortex-core's music/roll.rs: asked for in its list, gone on to,
 * or asked for alone. With no `id`, a file of yours: nobody else can ask for it.
 */
export interface RollSong extends MusicTrack {
  by: "list" | "skip" | "alone";
}
/** What played, the song on (`at`) and what comes next. */
export interface MusicRoll {
  songs: RollSong[];
  at: number | null;
}
/** As `SiteView` in src-tauri's music/site.rs (#315). */
export interface MusicSite {
  /** Your app there; not a secret. */
  client: string | null;
  link: "off" | "entering" | "on";
  list: MusicList | null;
  roll: MusicRoll;
  /** You signed in before Ferlo asked to read what comes next. */
  again: boolean;
  loading: boolean;
  problem: "single" | "own" | "refused" | "busy" | "offline" | "locked" | "over" | null;
  /** What Spotify's site said of a refusal, in its words. */
  said: string | null;
}
/** The folders you chose for Cleanup (#311), each from your home ("~/code"). */
export interface CleanupFolders {
  look: string[];
  never: string[];
}
export type CleanupList = keyof CleanupFolders;
/** What a click does to the tasks, as `cortex_core::tasks::Change` reads it. */
export type TaskChange =
  | { do: "add"; text: string }
  | { do: "add_at"; text: string; day: string; time: string }
  | { do: "edit" | "restore"; task: Task }
  | { do: "when"; id: string; text: string }
  | { do: "done"; id: string; done: boolean }
  | { do: "later"; id: string; minutes: number }
  | { do: "tomorrow" | "told" | "delete"; id: string };
/** Settings' choices, as `MEETING_LEADS` and `URGENT_AGAIN` in cortex-core. */
export const MEETING_LEADS = [0, 10, 30] as const;
export const URGENT_AGAIN = [5, 10, 15] as const;
/** A suggestion's kind (#250), as `cortex_core::suggestion::Kind` reads it. */
export type SuggestionKind = "idea" | "broken" | "other";

export const api = {
  updatesStatus: () => invoke<UpdateStatus>("updates_status"),
  updatesSetEnabled: (enabled: boolean) => invoke<void>("updates_set_enabled", { enabled }),
  /** Shows the update screen, which then installs; with the island's conversations running, the island asks first, unless `now` (#265). */
  updatesStart: (now = false) => invoke<void>("updates_start", { now }),
  /** "When they finish", or its × (#265). */
  updatesWait: (on: boolean) => invoke<void>("updates_wait", { on }),
  /** The update screen only: install; Rust restarts once the car has left (#265). Rejects with why it failed. */
  updatesInstall: () => invoke<void>("updates_install"),
  /** Settings only: the last install that failed, for "Report the problem" (#265). */
  updatesFailure: () => invoke<UpdateFailure | null>("updates_failure"),
  /** The last time Ferlo stopped by itself, until it is seen (#305). */
  crashLast: () => invoke<Crash | null>("crash_last"),
  crashSeen: () => invoke<void>("crash_seen"),
  githubStatus: () => invoke<GithubStatus>("github_status"),
  /** The people's photos as `data:` URLs, by login in lower case (#90). */
  githubPhotos: () => invoke<Record<string, string>>("github_photos"),
  /** Whether someone's pull requests tell you (#308), and whoever is new. */
  githubTell: (person: Person) => invoke<void>("github_tell", { person }),
  githubTellNew: (bots: boolean, tell: Tell) => invoke<void>("github_tell_new", { bots, tell }),
  /** People by name or login, in the repositories of the pull requests in sight. */
  githubFindPeople: (query: string) => invoke<{ login: string; name?: string }[]>("github_find_people", { query }),
  /** What a robot wrote on a pull request, read now as `login`. */
  githubRobotComments: (login: string, url: string, robot: string) => invoke<RobotComment[]>("github_robot_comments", { login, url, robot }),
  /** Approves the pull request asking `login` for its review, or asks for changes with `text` (#91): only on a click (ADR 0007). */
  githubReview: (login: string, url: string, id: string, verdict: "approve" | "request_changes", text: string) =>
    invoke<void>("github_review", { login, url, id, verdict, text }),
  /**
   * Replies with `text`, as `login`, beside the comment the box of notice `key` showed (`url`) (#261): only
   * on a click (ADR 0007). It resolves once sent, after its 5 s to undo; `ticket` is what undoing names it by.
   */
  githubReply: (login: string, key: string, url: string, text: string, ticket: number) =>
    invoke<void>("github_reply", { login, key, url, text, ticket }),
  /**
   * Asks Atlantis for a plan or an apply on the pull request at `url`, as `login` (#163): a comment Rust words,
   * only on a click, for the plan the island showed (`plannedAt`), all of it or one project (Atlantis's id).
   */
  githubAtlantis: (login: string, url: string, plannedAt: string, ask: "plan" | "apply", project: string | null) =>
    invoke<void>("github_atlantis", { login, url, plannedAt, ask, project }),
  /** Whether the reply was still in its 5 s to undo: then it never goes. */
  githubReplyUndo: (ticket: number) => invoke<boolean>("github_reply_undo", { ticket }),
  githubSetEnabled: (enabled: boolean) => invoke<void>("github_set_enabled", { enabled }),
  githubSetAccountShown: (login: string, shown: boolean) => invoke<void>("github_set_account_shown", { login, shown }),
  githubSignIn: () => invoke<void>("github_sign_in"),
  githubInstall: () => invoke<void>("github_install"),
  githubCancelTask: () => invoke<void>("github_cancel_task"),
  githubRefresh: () => invoke<void>("github_refresh"),
  githubSetNotice: (kind: NoticeSwitch, enabled: boolean) => invoke<void>("github_set_notice", { kind, enabled }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  suggestionAbout: () => invoke<string>("suggestion_about"),
  /** The issue's number. */
  suggestionSend: (login: string, kind: SuggestionKind, text: string) => invoke<number>("suggestion_send", { login, kind, text }),
  /** Whether the text went in the form: one too long for the address does not. */
  suggestionBrowser: (kind: SuggestionKind, text: string) => invoke<boolean>("suggestion_browser", { kind, text }),
  suggestionOpen: (number: number) => invoke<void>("suggestion_open", { number }),
  rulesList: () => invoke<AlwaysRule[]>("rules_list"),
  ruleRemove: (rule: AlwaysRule) => invoke<void>("rule_remove", { rule }),
  rulesClear: () => invoke<void>("rules_clear"),
  islandFit: (width: number, height: number) => invoke<void>("island_fit", { width, height }),
  /** The grip let go (#221); `null` puts the size as it comes back. */
  islandSetSize: (size: [number, number] | null) => invoke<void>("island_set_size", { size }),
  /** The sidebar's line let go. */
  islandSetSide: (width: number) => invoke<void>("island_set_side", { width }),
  /** Opened by a click, the island stays open until a click outside (#173). */
  islandPin: (pinned: boolean) => invoke<void>("island_pin", { pinned }),
  islandCutout: () => invoke<IslandCutout | null>("island_cutout"),
  islandPrefs: () => invoke<IslandPrefs>("island_prefs"),
  islandSetMascot: (mascot: Mascot) => invoke<void>("island_set_mascot", { mascot }),
  /** `null`: the app's own color again (#194). */
  lookSetColor: (which: LookColor, color: string | null) => invoke<void>("look_set_color", { which, color }),
  lookSetOpening: (which: OpeningSwitch, enabled: boolean) => invoke<void>("look_set_opening", { which, enabled }),
  lookSetBoxLayout: (layout: BoxLayout) => invoke<void>("look_set_box_layout", { layout }),
  lookSetWorking: (look: WorkingLook) => invoke<void>("look_set_working", { look }),
  islandSetMascotSize: (size: MascotSize) => invoke<void>("island_set_mascot_size", { size }),
  /** Settings → Skills and plugins (#227). */
  /** `ask`: ask Claude Code again if it has not answered (the page shown). */
  agentsExtensions: (ask: boolean) => invoke<ExtensionsView>("agents_extensions", { ask }),
  /** Every conversation on this computer, the newest first (#262): read only when asked. */
  conversationsAll: () => invoke<ConversationListed[]>("conversations_all"),
  /** Its last `messages` messages; refused with `gone` or `failed`. */
  conversationHistory: (agent: ConversationListed["agent"], id: string, messages: number) =>
    invoke<ConversationHistory>("conversation_history", { agent, id, messages }),
  /** Its folder, in the system's file manager; refused with `gone` or `no-folder`. */
  conversationFolder: (agent: ConversationListed["agent"], id: string) => invoke<void>("conversation_folder", { agent, id }),
  /** Hidden from Ferlo's list, or shown in it again (#262): their files stay as they are. */
  conversationsHide: (items: Pick<ConversationListed, "agent" | "id">[], hidden: boolean) => invoke<void>("conversations_hide", { items, hidden }),
  /** To the system's Trash, each only when stopped (#262): Rust finds them by their ids. */
  conversationsTrash: (items: Pick<ConversationListed, "agent" | "id">[]) => invoke<TrashedOne[]>("conversations_trash", { items }),
  /** What happened, and what was marked done (#305), as Ferlo's own file keeps it. */
  dayLoad: () => invoke<Day>("day_load"),
  daySave: (day: Day) => invoke<void>("day_save", { day }),
  /** `now`: the moment where you are, for Rust keeps no time zone. */
  tasksView: (now: string) => invoke<TasksView>("tasks_view", { now }),
  tasksChange: (change: TaskChange, now: string) => invoke<TasksView>("tasks_change", { change, now }),
  tasksShowFile: () => invoke<void>("tasks_show_file"),
  tasksSetLead: (minutes: number) => invoke<void>("tasks_set_lead", { minutes }),
  tasksSetAgain: (minutes: number) => invoke<void>("tasks_set_again", { minutes }),
  tasksSetQuiet: (enabled: boolean) => invoke<void>("tasks_set_quiet", { enabled }),
  cleanupView: () => invoke<CleanupView>("cleanup_view"),
  /** `again`: the folders too, however lately they were measured. */
  cleanupLook: (again: boolean) => invoke<void>("cleanup_look", { again }),
  cleanupClean: (paths: string[], docker: boolean, trash: boolean) => invoke<Cleaned>("cleanup_clean", { paths, docker, trash }),
  /** Whether it ended. */
  cleanupStop: (pid: number, name: string) => invoke<boolean>("cleanup_stop", { pid, name }),
  cleanupQuit: (pid: number, name: string) => invoke<boolean>("cleanup_quit", { pid, name }),
  /** "trash", "downloads", or a folder that is listed. */
  cleanupShow: (what: string) => invoke<void>("cleanup_show", { what }),
  cleanupDownloads: () => invoke<void>("cleanup_downloads"),
  /** Puts a warning away. */
  cleanupWarned: (about: CleanupWarning) => invoke<void>("cleanup_warned", { about }),
  cleanupWarn: (about: CleanupWarning, enabled: boolean) => invoke<void>("cleanup_warn", { about, enabled }),
  cleanupWarnUnder: (gb: number) => invoke<void>("cleanup_warn_under", { gb }),
  cleanupFolders: () => invoke<CleanupFolders>("cleanup_folders"),
  /** In the system's own window; `null` when it was closed. */
  cleanupFolderPick: (list: CleanupList) => invoke<CleanupFolders | null>("cleanup_folder_pick", { list }),
  /** Out of "never", the system asks first: `null` on a no. */
  cleanupFolderDrop: (list: CleanupList, folder: string) => invoke<CleanupFolders | null>("cleanup_folder_drop", { list, folder }),
  musicView: () => invoke<MusicView>("music_view"),
  /** Its section opened: how everything is, and its memory. */
  musicLook: () => invoke<void>("music_look"),
  musicDo: (ask: MusicAsk) => invoke<void>("music_do", { ask }),
  /** "allow": the Mac asks you, or its settings open when you said no before. */
  musicApp: (what: "open" | "quit" | "allow" | "list" | "site") => invoke<void>("music_app", { what }),
  musicSet: (what: MusicChoice, on: boolean) => invoke<void>("music_set", { what, on }),
  musicSite: () => invoke<MusicSite>("music_site"),
  /** Your browser opens on Spotify's page; it ends once you answered there, or gave up. */
  musicEnter: (client: string) => invoke<void>("music_enter", { client }),
  musicLeave: () => invoke<void>("music_leave"),
  /** The list that plays, read again if it changed; or `more` of it. */
  musicList: (more: boolean) => invoke<void>("music_list", { more }),
  /** The small covers at these addresses, 24 at most, in their order. */
  musicCovers: (urls: string[]) => invoke<Array<string | null>>("music_covers", { urls }),
  jiraView: () => invoke<JiraItem[]>("jira_view"),
  /** `today`: where you are, as YYYY-MM-DD. `insteadOf`: the question you rewrote. */
  jiraAsk: (text: string, model: string, today: string, insteadOf: number | null) => invoke<void>("jira_ask", { text, model, today, insteadOf }),
  /** `texts`: the comments you changed, one per change. */
  jiraAnswer: (id: number, allow: boolean, texts: (string | null)[]) => invoke<void>("jira_answer", { id, allow, texts }),
  jiraStop: (id: number) => invoke<void>("jira_stop", { id }),
  jiraClear: () => invoke<void>("jira_clear"),
  jiraOpen: (url: string) => invoke<void>("jira_open", { url }),
  islandScreens: () => invoke<IslandScreen[]>("island_screens"),
  islandSetPosition: (position: IslandPosition) => invoke<void>("island_set_position", { position }),
  islandCenter: () => invoke<void>("island_center"),
  /** A drag along the edge (#184), in points from where it started; Rust moves the window. */
  islandDrag: (phase: "start" | "move" | "end", dx: number, dy: number) => invoke<void>("island_drag", { phase, dx, dy }),
  islandSetScreen: (screen: string | null) => invoke<void>("island_set_screen", { screen }),
  islandSetSound: (enabled: boolean) => invoke<void>("island_set_sound", { enabled }),
  islandSetJoinNotices: (enabled: boolean) => invoke<void>("island_set_join_notices", { enabled }),
  islandSetSoundFamily: (family: SoundFamily) => invoke<void>("island_set_sound_family", { family }),
  islandSetSoundVolume: (volume: number) => invoke<void>("island_set_sound_volume", { volume }),
  islandSetSoundFor: (scope: SoundScope) => invoke<void>("island_set_sound_for", { scope }),
  islandSetQuietHours: (enabled: boolean) => invoke<void>("island_set_quiet_hours", { enabled }),
  islandSetLively: (enabled: boolean) => invoke<void>("island_set_lively", { enabled }),
  islandGazeOrigin: (x: number, y: number) => invoke<void>("island_gaze_origin", { x, y }),
  autostartStatus: () => invoke<AutostartStatus>("autostart_status"),
  autostartSet: (enabled: boolean) => invoke<AutostartStatus>("autostart_set", { enabled }),
  /** `landed`: the opening's own way out ran (the assembly shrank, the arrival's car drove off), and the island lands (#192, #265). */
  splashDone: (landed = false) => invoke<void>("splash_done", { landed }),
  /** The opening drew and waits for a click (#192). */
  splashWaits: () => invoke<void>("splash_waits"),
  /** What's new (#180): the screen grows and stays until its buttons; the island appears. */
  splashNews: (height: number) => invoke<void>("splash_news", { height }),
  /** Settings → About → What's new (#180). */
  newsOpen: () => invoke<void>("news_open"),
  /** The launch's opening screen is still up: the island waits (#152); `first`, a new install's first launch (#264). */
  openingShown: () => invoke<{ shown: boolean; first: boolean }>("opening_shown"),
  languageSet: (language: "en" | "pt" | null) => invoke<void>("language_set", { language }),
  awayNow: () => invoke<boolean>("away_now"),
  /** Settings in its window, `at` a part of it; the island has the same pages inside (#311). */
  openSettings: (at?: "problem" | "crash" | SettingsPage) => invoke<void>("open_settings", { at: at ?? null }),
  /** The splash only: the island opens on a tab, as a click would (What's new's "See where it is", #265). */
  islandShow: (tab: IslandTab) => invoke<void>("island_show", { tab }),
  /** The system asks first (#311): it is back here on a no. */
  quit: () => invoke<void>("quit"),
  snapshot: () => invoke<Snapshot>("snapshot"),
  /** `true` once answered and, for Always, its rule written down (#256). */
  respond: (requestId: string, decision: UiDecision) =>
    invoke<boolean>("respond", { requestId, decision }),
  answer: (requestId: string, answers: Answers) =>
    invoke<void>("answer", { requestId, answers }),
  hooksStatus: () => invoke<HooksStatus>("hooks_status"),
  hooksPreview: () => invoke<HooksPreview>("hooks_preview"),
  hooksUninstallPreview: () => invoke<HooksPreview>("hooks_uninstall_preview"),
  /** The system asks first (#311): `null` on a no. */
  hooksUninstall: (token: string) =>
    invoke<HooksInstalled | null>("hooks_uninstall", { token }),
  hooksInstall: (token: string) => invoke<HooksInstalled>("hooks_install", { token }),
  requestsView: () => invoke<RequestsView>("requests_view"),
  /** Answers the request's id; refused with a code: `untrusted:<folder>`, `missing-agent`, `busy`, `chat-busy`, `closing`, `invalid`. */
  requestsStart: (start: { agent: RequestAgent; model: string; mode: RequestMode; effort: string; ultracode: boolean; folder: string; prompt: string; resume: string | null }) =>
    invoke<string>("requests_start", start),
  requestsTrust: (folder: string) => invoke<string>("requests_trust", { folder }),
  requestsStop: (id: string) => invoke<boolean>("requests_stop", { id }),
  requestsPickFolder: () => invoke<string | null>("requests_pick_folder"),
  requestsReviewer: () => invoke<Reviewer>("requests_reviewer"),
  /** Everything but its switch, which is `requestsReviewerOn`. */
  requestsSetReviewer: (reviewer: Reviewer) => invoke<Reviewer>("requests_set_reviewer", { reviewer }),
  requestsReviewerOn: (on: boolean) => invoke<Reviewer>("requests_reviewer_on", { on }),
  requestsDismissReview: (id: string) => invoke<boolean>("requests_dismiss_review", { id }),
  analysisView: () => invoke<AnalysisView[]>("analysis_view"),
  /** Only for one that failed: a commit is read once. */
  analysisAgain: (url: string) => invoke<void>("analysis_again", { url }),
  analysisTurn: (on: boolean) => invoke<Reviewer>("analysis_turn", { on }),
  /** "Explain" under a plan (#162), the run the card shows: refused with a code (`gone`, `busy`, `missing-agent`, `timeout`, `closing`) or the CLI's words. */
  explainPlan: (url: string, plannedAt: string) => invoke<Explanation>("explain_plan", { url, plannedAt }),
  /** The terminal (#86, ADR 0006, 13): your shell starts, or the agent going on with `resume` (#262; refused with `gone`, `no-folder` or `no-agent`); what it prints comes as bytes, its end as `{ exit }`. */
  terminalOpen: (cols: number, rows: number, onOutput: (message: TerminalOutput) => void, resume: TerminalResume | null) => {
    const output = new Channel<TerminalOutput>();
    output.onmessage = onOutput;
    return invoke<number>("terminal_open", { cols, rows, output, resume });
  },
  /** Refused with `not-open`, `full` (the shell is not reading) or `invalid`. */
  terminalWrite: (id: number, data: string) => invoke<void>("terminal_write", { id, data }),
  /** `bytes` more of what the shell printed are on screen: it waits when too many are not. */
  terminalDrawn: (id: number, bytes: number) => invoke<void>("terminal_drawn", { id, bytes }),
  terminalResize: (id: number, cols: number, rows: number) => invoke<void>("terminal_resize", { id, cols, rows }),
  terminalClose: (id: number) => invoke<boolean>("terminal_close", { id }),
  /** The island (re)started: a terminal it no longer shows ends. */
  terminalReset: () => invoke<void>("terminal_reset"),
  /** The box or terminal is open: the island may take the keyboard (ADR 0006). */
  islandKeys: (on: boolean) => invoke<void>("island_keys", { on }),
};

export type Checks = "passing" | "failing" | "pending" | "none";
export type Review = "approved" | "changes_requested" | "required" | "none";
/** What a plan does to a resource, the most dangerous first (#161). */
export type PlanOp = "destroy" | "replace" | "change" | "add";
export interface PlanGroup {
  /** The project, when the plan has several with changes: "production · data/rds". */
  project: string | null;
  op: PlanOp;
  /** The resource type: "aws_instance". */
  kind: string;
  count: number;
  /** The first resource's address, shown when it is alone. */
  address: string;
}
/** A project of the run shown (#173): the plan's, or the apply's once it applies. */
export interface AtlantisRun {
  name: string;
  /** The folders after the region: "data/rds", else the name. */
  label: string;
  env: string | null;
  state: "running" | "failed" | "queued" | "done" | "skipped";
  /** Its plan's counts, once planned. */
  add: number;
  change: number;
  destroy: number;
  /** Its log on the Atlantis server, live while it runs. */
  url: string | null;
}
/** What runs now in a plan or an apply (#173). */
export interface AtlantisLive {
  /** Atlantis prepares (its pre-workflow hooks), before the first project. */
  preparing: boolean;
  project: string | null;
  /** Since when, as GitHub writes it (ISO 8601). */
  since: string;
  url: string | null;
}
/** A conversation the terminal goes on with (#262): Rust finds its folder. */
export interface TerminalResume {
  agent: ConversationListed["agent"];
  id: string;
}

/** What the terminal sends: what the shell printed (bytes; a large piece may come as a list of numbers), or that it ended. */
export type TerminalOutput = ArrayBuffer | number[] | { exit: number };
/** Claude Code's three answers about a plan (#162), from `cortex_core::explain`. */
export interface Explanation {
  changes: string;
  risks: string;
  undo: string;
}
/** A pull request's latest Atlantis run (#161), from `cortex_core::atlantis`. */
export interface Plan {
  stage: "planning" | "planned" | "plan_failed" | "locked" | "applying" | "applied" | "apply_failed";
  add: number;
  change: number;
  replace: number;
  destroy: number;
  /** Projects planned so far, and those of them without changes. */
  projects: number;
  unchanged: number;
  env: string | null;
  production: boolean;
  /** Resource types whose data a destroy or a replace loses. */
  data: string[];
  /** What deserves care, the most serious first. */
  alerts: ("data" | "production" | "drift" | "partial" | "no_detail")[];
  groups: PlanGroup[];
  /** The list shows part of the plan, or none of it. */
  partial: boolean;
  error: string | null;
  locked_by: number | null;
  comment_url: string | null;
  /** When its plan ran, as GitHub writes it: an explanation is kept by it. */
  planned_at: string;
  /** Every account its projects are in (the folder before the region), production first (#173). */
  envs: { name: string; production: boolean }[];
  /** While a plan or an apply runs: what runs now. */
  live: AtlantisLive | null;
  /** The projects of the run shown: running, failed, queued, done, skipped. */
  runs: AtlantisRun[];
  /** Projects left out of `runs` for size. */
  runs_hidden: number;
  /** Of the run shown, the projects done and those it runs, counted before `runs` is cut. */
  runs_done: number;
  runs_total: number;
  /** Once applied: what its applies did, by Terraform's own lines; null until every project's was read (#248). */
  applied: { add: number; change: number; destroy: number } | null;
  /** With several projects changing, each one, to apply alone (#163). */
  targets: PlanTarget[];
  /** An apply Atlantis refused to run: its plan stands, to apply once that is met (#163). */
  refused: "approval" | "mergeable" | "diverged" | "policies" | "locked" | "other" | null;
  /** What Atlantis may be asked now, as Rust allows it (#163): Apply… only on a plan its own account wrote. */
  can_plan: boolean;
  can_apply: boolean;
  /** When this run's stage began, as GitHub writes it: a new run, another time. */
  at: string;
}
/** One project of a plan that changes several (#163): the Resumo's heading for it, Atlantis's id, the comment that applies it alone. */
export interface PlanTarget {
  label: string;
  id: string;
  command: string;
  add: number;
  change: number;
  destroy: number;
  env: string | null;
  production: boolean;
  /** Applied since the plan, alone. */
  applied: boolean;
}
export interface PullRequest {
  repo: string;
  number: number;
  title: string;
  url: string;
  draft: boolean;
  author: string | null;
  checks: Checks;
  review: Review;
  plan: Plan | null;
  /** On a review request: when the user's review was asked for (ISO 8601), when GitHub tells (#179). */
  requested_at?: string;
  /** And who asked for it. */
  requested_by?: string;
  /** On a review request or one of yours: GitHub's own id for it, which a review from the island names (#91). */
  node_id?: string;
  /** Its size (#255): lines added and removed, and files changed. */
  additions: number;
  deletions: number;
  files: number;
  /** Its checks by name, each once, the failing first; left out without any. */
  check_runs?: { name: string; state: Checks }[];
  /** Who approved it, and when the last of them did (ISO 8601). */
  approved_by?: string[];
  approved_at?: string;
  /** One merged: when (ISO 8601). */
  merged_at?: string;
  /** One you approved, merged (#260): the branch it went into. */
  base?: string;
  /** Who opened it (#308): their name, and whether GitHub says it is a robot. */
  author_name?: string;
  author_bot?: boolean;
  /** When it last changed on GitHub (ISO 8601). */
  updated_at: string;
  /** Whether it tells you, by what you chose of its author (#308). */
  tell: Tell;
  /** The robots at work on it, and the ones that wrote (#308). */
  robots?: Robot[];
}
/** Whether someone's pull requests tell you, only stand in PRs, or hide (#308). */
export type Tell = "notify" | "list" | "hide";
export interface Person {
  login: string;
  name?: string;
  bot: boolean;
  tell: Tell;
}
/** Who may tell you (#308): whoever is not chosen yet follows the choice for new ones. */
export interface People {
  new_people: Tell;
  new_bots: Tell;
  chosen: Person[];
}
/** A robot on a pull request (#308): an app whose checks run on it, or that only wrote. */
export interface Robot {
  /** Its login. */
  id: string;
  name: string;
  state: "running" | "failed" | "open" | "done" | "said";
  /** Its checks that ended, of how many. */
  done: number;
  total: number;
  /** When the first one still running started (ISO 8601). */
  since?: string;
  /** By name, the failing first, the first ones only. */
  runs?: { name: string; state: Checks }[];
  /** Its comments on the code: open, and resolved; when it last wrote (ISO 8601). */
  open: number;
  resolved: number;
  said_at?: string;
}
/** A robot's comment, as plain text (#308). */
export interface RobotComment {
  title?: string;
  severity?: "high" | "medium" | "low";
  text: string;
  file?: string;
  line?: number;
  /** The code up to the line it is about, which is the last. */
  code?: string[];
  url: string;
  at?: string;
  resolved: boolean;
}
/** Something on GitHub worth a notice (#131), most urgent first. */
export interface GithubNotice {
  /** The same while the notice stands; a new failure or plan gets a new one. */
  key: string;
  kind:
    | "review"
    | "approved"
    | "failed"
    | "plan_ready"
    | "plan_destroys"
    | "plan_failed"
    | "applied"
    | "apply_failed"
    | "action"
    | "mention"
    | "comment"
    | "assigned"
    | "changes_requested"
    | "merged"
    | "merged_unapplied";
  /** Where it happened: "cortex #128 · checks". */
  detail: string;
  url: string;
  /** The pull request's number and short title (0 and "" for a failed action); "approved" names them in its phrase. */
  number: number;
  title: string;
  /** The Atlantis run it tells about; on a review request, its plan when that destroys nothing. */
  plan?: Plan;
  /** Who did it, when GitHub tells (#260): who mentioned or commented, asks for changes, merged. */
  by?: string;
  /** Their words, on one line, cut. */
  quote?: string;
  /** When it happened (ISO 8601). */
  at?: string;
  /** A comment on a line of code: the file and the line. */
  file?: string;
  line?: number;
  /** A comment's or a mention's words: where a reply from its box goes (#261); where exactly, only Rust knows. */
  reply?: { on: "line" | "pull" | "issue" };
}
/** A pull request in the island's Atlantis tab (#173). */
export interface Watched {
  pull: PullRequest;
  /** The user's own; else it asks for their review. */
  own: boolean;
  merged: boolean;
  /** 0 while its run goes, 1 locked, 2 moved in the last hour; `at`, when it moved (ISO 8601). */
  order: number;
  at: string;
}
export interface GithubSummary {
  login: string;
  mine: PullRequest[];
  mine_total: number;
  review_requests: PullRequest[];
  review_requests_total: number;
  fetched_at_ms: number;
  /** Others' pull requests the user approved, lately merged (#260). */
  approved_merged: PullRequest[];
  /** The ones that ask for your review, of whoever you hid (#308). */
  hidden?: PullRequest[];
  notices: GithubNotice[];
  /** The notices your choices keep quiet (#308): told again, they are no news. */
  hushed?: string[];
  /** Runs going first, then locked plans, then what moved in the last hour (#173). */
  atlantis: Watched[];
  /** The notices turned off when it was read (#260). */
  off?: NoticeSwitch[];
}
export interface AccountStatus {
  login: string;
  active: boolean;
  shown: boolean;
  state: "ok" | "error" | "signed_out" | "hidden";
  message: string | null;
  summary: GithubSummary | null;
  /** On the first answer after launch only: the notices that came while Cortex was closed (#157). */
  new_since_last_run?: string[];
}
export type GithubTask =
  | { kind: "idle" }
  | { kind: "installing" }
  | { kind: "signing_in"; code: string | null }
  | { kind: "failed"; message: string };
export interface GithubStatus {
  enabled: boolean;
  state: "off" | "checking" | "ok" | "no_gh" | "signed_out" | "error";
  message: string | null;
  accounts: AccountStatus[];
  installer: "brew" | "winget" | null;
  task: GithubTask;
  /** The notices turned off in Settings (#260). */
  notices_off: NoticeSwitch[];
  /** Who may tell you (#308). */
  people: People;
}
export const GITHUB_DEVICE_URL = "https://github.com/login/device";
export const GITHUB_CLI_URL = "https://cli.github.com/";
/** Must match `release_notes_url` in cortex-core: `open_url` accepts only that page. */
export const releaseNotesUrl = (version: string): string => `https://github.com/viczy-guy/cortex/releases/tag/v${version}`;
export const GITHUB_EVENT = "cortex://github";
/** Every photo, whenever one arrives (#90). */
export const GITHUB_PHOTOS_EVENT = "cortex://github-photos";
/** A status as drawn: `fetched_at_ms` changes on every check (5 s) but is never shown. */
export const githubShown = (status: GithubStatus | null): string =>
  JSON.stringify(status, (key, value: unknown) => (key === "fetched_at_ms" ? undefined : value));
