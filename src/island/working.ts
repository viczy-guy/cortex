/**
 * Agents at work on the closed island (#226): who works, and the notices
 * their own icons tell, drawn in the look picked in Settings (an icon in a
 * turning ring, the mascot reading with dots, a light round the edge, or
 * nothing). The island hands in its sessions, their colors and the notices
 * standing, and redraws when a ✓ is due to go.
 */

import { el } from "../shared/dom";
import { t } from "../shared/i18n";
import type { HelperView, SessionView, WorkingLook } from "../shared/ipc";
import type { Mascot } from "../shared/mascots";
import { requestsView } from "./conversations/conversations";
import { busyHelpers, MAX_STICKERS, sticker } from "./helpers/helpers";
import { agentColorClass, agentGlyph, agentName, byStart, sessionKey, type Tone } from "./notch";

interface WorkHooks {
  sessions: () => SessionView[];
  tone: (session: SessionView) => Tone;
  /** The reviewer's notice on this request still stands. */
  reviewStands: (request: string) => boolean;
  redraw: () => void;
  /** The mascot picked: its helpers' stickers are drawn with it (#257). */
  mascot: () => Mascot;
}

let hooks: WorkHooks = { sessions: () => [], tone: () => "gray", reviewStands: () => false, redraw: () => {}, mascot: () => "none" };

export function setWorkHooks(next: WorkHooks): void {
  hooks = next;
}

/** How the closed island shows an agent at work. */
let working: WorkingLook = "ring";
export const workingLook = (): WorkingLook => working;
export function setWorkingLook(look: WorkingLook): void {
  working = look;
}
/** A finished agent's icon shows its ✓ this long, then goes behind the mascot. */
const DONE_SHOWN_MS = 5000;
/** Icons drawn, then "+N". */
const MAX_SIGNS = 3;
type SignState = "working" | "reviewing" | "done" | "found" | "waiting" | "failed";
interface Sign {
  key: string;
  agent: string;
  state: SignState;
  /** The reviewer's points, once it found some. */
  count?: number;
  /** Its helpers at work, stuck to its icon (#257). */
  helpers?: HelperView[];
}
const SIGN_ORDER: Record<SignState, number> = { failed: 0, waiting: 1, found: 2, done: 3, reviewing: 4, working: 5 };
/** The signs as last drawn, and each one's state: a sign jumps or shakes once, not on every redraw. */
let signsNow: Sign[] = [];
let signsDrawn = new Set<string>();
let signTimer: number | undefined;

/** Who works, and the notices their own icons tell (#226), the most urgent first: a session working, waiting for you, failed or just done; the reviewer reading, or what it found until you see it. */
function workSigns(now: number): Sign[] {
  const signs: Sign[] = [];
  let doneUntil = Infinity;
  for (const session of byStart(hooks.sessions())) {
    const key = sessionKey(session);
    const agent = session.key.agent;
    const shade = hooks.tone(session);
    const helpers = busyHelpers(session);
    if (session.state === "working" || session.state === "thinking") signs.push({ key, agent, state: "working", helpers });
    else if (shade === "amber") signs.push({ key, agent, state: "waiting", helpers });
    else if (shade === "red") signs.push({ key, agent, state: "failed", helpers });
    else if (shade === "green" && now - session.last_event_ms < DONE_SHOWN_MS) {
      signs.push({ key, agent, state: "done", helpers });
      doneUntil = Math.min(doneUntil, session.last_event_ms + DONE_SHOWN_MS);
    }
  }
  for (const record of requestsView()?.records ?? []) {
    const review = record.review;
    if (!review || review.dismissed) continue;
    const key = `review:${record.id}`;
    if (review.state === "running") signs.push({ key, agent: record.agent, state: "reviewing" });
    else if (review.state === "done" && review.points.length > 0 && hooks.reviewStands(record.id)) {
      signs.push({ key, agent: record.agent, state: "found", count: review.points.length });
    }
  }
  // A ✓ goes after a while: drawn again then.
  window.clearTimeout(signTimer);
  if (doneUntil !== Infinity) signTimer = window.setTimeout(hooks.redraw, doneUntil - now + 50);
  return signs.sort((a, b) => SIGN_ORDER[a.state] - SIGN_ORDER[b.state]);
}

/** An agent or the reviewer at work: the mascot and the light show only this. */
const atWork = (signs: Sign[]): Sign[] => signs.filter((s) => s.state === "working" || s.state === "reviewing");
/** The mascot reads while one works; the light runs round the island, or round the pill at the side. */
export const readingNow = (): boolean => working === "mascot" && atWork(signsNow).length > 0;
export const litNow = (): boolean => working === "light" && atWork(signsNow).length > 0;

/** The color of a sign: the agent's, or the reviewer's while it reads or after it found something. */
function signColor(sign: Sign): string {
  if (sign.state === "reviewing" || sign.state === "found") return requestsView()?.reviewer.color ?? "var(--brand)";
  const kind = agentColorClass(sign.agent);
  const palette = /^agent-c(\d)$/.exec(kind);
  return palette ? `var(--agent-${Number(palette[1]) + 1})` : `var(--${kind})`;
}

/** What the closed island draws for the agents at work, in the look picked. */
export function workNodes(signs: Sign[] = signsNow): Element[] {
  if (working === "ring") {
    const shown = signs.slice(0, MAX_SIGNS);
    const nodes: Element[] = shown.map(signNode);
    signsDrawn = new Set(shown.map((s) => `${s.key}:${s.state}`));
    if (signs.length > shown.length) nodes.push(el("span", "work-more", `+${signs.length - shown.length}`));
    return nodes;
  }
  const busy = atWork(signs);
  if (working !== "mascot" || busy.length === 0) return [];
  const dots = el("span", "work-dots");
  for (let i = 0; i < 3; i++) {
    const dot = el("i");
    dot.style.setProperty("--c", signColor(busy[i % busy.length] ?? busy[0]!));
    dots.append(dot);
  }
  return [dots];
}

function signNode(sign: Sign): HTMLElement {
  const fresh = !signsDrawn.has(`${sign.key}:${sign.state}`);
  const node = el("span", `work-sign ${agentColorClass(sign.agent)} work-${sign.state}${fresh ? " work-new" : ""}`);
  node.style.setProperty("--ring", signColor(sign));
  const reviewer = requestsView()?.reviewer.name ?? "";
  const name = agentName(sign.agent);
  const helpers = sign.helpers ?? [];
  const label =
    sign.state === "reviewing" ? t("req.review.reading", reviewer)
    : sign.state === "found" ? t("req.review.found", reviewer, sign.count ?? 0)
    : sign.state === "working" && helpers.length > 0 ? t("work.helpers", name, helpers.length)
    : t(`work.${sign.state}`, name);
  node.title = label;
  node.setAttribute("role", "img");
  node.setAttribute("aria-label", label);
  node.append(el("span", "work-ring"), agentGlyph(sign.agent));
  const badge = sign.state === "done" ? "✓" : sign.state === "waiting" ? "!" : sign.state === "failed" ? "×" : sign.state === "found" ? String(sign.count ?? "") : sign.state === "reviewing" ? "⌕" : "";
  if (badge) node.append(el("span", "work-badge", badge));
  if (helpers.length > 0) {
    const stack = el("span", "work-helpers");
    for (const helper of helpers.slice(0, MAX_STICKERS)) stack.append(sticker(helper.name, hooks.mascot()));
    if (helpers.length > MAX_STICKERS) stack.append(el("span", "work-helpers-more", `+${helpers.length - MAX_STICKERS}`));
    node.append(stack);
    node.classList.add("work-sign--helpers");
    node.style.setProperty("--helpers", String(stack.childElementCount));
  }
  return node;
}

/** Worked out once per draw of the closed island. */
export function refreshSigns(now: number): void {
  signsNow = working === "quiet" ? [] : workSigns(now);
}

/** What is drawn, for the closed island's key: the icons shown and how many
 *  more, or for the mascot and the light only their colors; the reviewer's
 *  look when it shows. */
export function signsKey(): string {
  const shown = working === "ring" ? signsNow.slice(0, MAX_SIGNS) : atWork(signsNow);
  const more = working === "ring" ? Math.max(0, signsNow.length - MAX_SIGNS) : 0;
  const reviewer = shown.some((s) => s.state === "reviewing" || s.state === "found") ? `${requestsView()?.reviewer.name}${requestsView()?.reviewer.color}` : "";
  const drawn = working === "ring" ? shown.map((s) => `${s.key}=${s.state}${s.count ?? ""}:${JSON.stringify((s.helpers ?? []).map((h) => h.id))}`) : shown.map(signColor);
  return `${working}:${drawn.join()}+${more}${reviewer}`;
}

/** The light's two colors: the first and the last of who works. */
export function litColors(): [string, string] {
  const lit = atWork(signsNow);
  return [signColor(lit[0]!), signColor(lit[lit.length - 1]!)];
}
