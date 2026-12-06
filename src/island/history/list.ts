/**
 * Every conversation on this computer (#262): the Agents tab's "All",
 * beside "Now". Rust reads Claude Code's and the Codex's own files only
 * while this list is shown; the search looks at the title, the folder and
 * the first message, never the rest. One can be hidden from this list (its
 * file stays) or, once stopped, moved to the Trash: 5 s to undo first, and
 * only then Rust moves it.
 */

import { button, el } from "../../shared/dom";
import { language, t } from "../../shared/i18n";
import { api, type ConversationListed, type ConversationOrigin, type TrashedOne } from "../../shared/ipc";
import { shortFolder } from "../box/ask";
import { agentIcon, agentName, type Tone } from "../notch";
import { fieldText, textField } from "../notices/field";
import { focusOnDraw, historyOpen, keepFocus, openHistory } from "./history";

/** Read again, while shown, at most this often: Rust reads only what the agents added since. */
const FRESH_MS = 15_000;
/** Rows drawn at first, and more each time. */
const PAGE = 50;
const SEARCH = "conversations-search";
const MAX_SEARCH = 200;
const ORIGINS: readonly ConversationOrigin[] = ["vscode", "app", "terminal", "island", "other"];
const AGENTS: readonly ConversationListed["agent"][] = ["claude", "codex"];
const SECTIONS = { today: "convs.today", yesterday: "convs.yesterday", week: "convs.week", older: "convs.older" } as const;
type Day = keyof typeof SECTIONS;
/** Moved to the Trash only this long after it was confirmed: Undo until then. */
const UNDO_MS = 5000;
/** Sent to Rust this many at a time, as it takes them (`cortex_core::transcripts::tidy::MAX_TRASHED`). */
const MAX_TRASHED = 100;
type Named = Pick<ConversationListed, "agent" | "id">;

export type AgentsView = "now" | "all";

let view: AgentsView = "now";
/** `null` until first read. */
let listed: ConversationListed[] | null = null;
let reading = false;
let failed = false;
let readAt = 0;
/** The box started a conversation while a reading was under way (#263). */
let missed = false;
let agent: ConversationListed["agent"] | null = null;
let origin: ConversationOrigin | null = null;
let shown = PAGE;
/** Each conversation's searched words, folded once. */
const folded = new WeakMap<ConversationListed, string>();
/** The row whose "…" is open, and whether it asks "Delete?". */
let menu: { key: string; asking: boolean } | null = null;
/** "Select": the ones picked, by key; `null` when not selecting. */
let picked: Set<string> | null = null;
/** "Delete N…" asks, for the ones picked. */
let askingMany = false;
let showHidden = false;
/** Out of the list on their way to the Trash: back with Undo until `until`, then moved. */
let leaving: { conversations: ConversationListed[]; until: number; timer: number } | null = null;
/** Past their time to undo, while Rust moves them: still out of the list. */
const moving = new Set<string>();
/** What the last move or hiding said, when not all of them went. */
let note: string | null = null;
/** Each hide or move: a reading asked before one may not know it. */
let changes = 0;
let countdown: number | undefined;

/** As Rust writes a hidden one down (`conversation_key`). */
const keyOf = (c: Named): string => `${c.agent} ${c.id}`;
const named = ({ agent, id }: Named): Named => ({ agent, id });

export const agentsView = (): AgentsView => view;

/** The conversation a request's notice opens (#263), once All lists it. */
let waiting: { agent: ConversationListed["agent"]; id: string; at: number } | null = null;

/** "See it in Now", from a history. */
export function showNow(): void {
  view = "now";
  waiting = null;
}

/** A request's notice clicked (#263): All, and its conversation's history once listed; one with none (it failed first), All alone. */
export function openListed(conversation: Named | null): void {
  view = "all";
  waiting = conversation && { ...conversation, at: Date.now() };
  if (waiting) staleAll();
}

/** Before All draws: the history a notice waits for opens once listed; one a reading since did not find is let go, and All shows. Gone on meanwhile (another history, the box): it waits no more. */
export function openWaiting(redraw: () => void, boxOpen: boolean): void {
  if (waiting && (boxOpen || historyOpen())) waiting = null;
  if (!waiting || !listed) return;
  const { agent, id, at } = waiting;
  const found = listed.find((c) => c.agent === agent && c.id === id);
  if (found) openHistory(found, redraw);
  if (found || readAt >= at) waiting = null;
}

/** "Now 3 · All 200": the two views, the one shown pressed. */
export function viewSwitch(now: number, redraw: () => void): HTMLElement {
  const node = el("div", "convs-views");
  node.setAttribute("role", "group");
  node.setAttribute("aria-label", t("convs.views"));
  const views: [AgentsView, string, number | null][] = [
    ["now", t("convs.now"), now],
    ["all", t("convs.all"), listed === null ? null : inList().filter((c) => !c.hidden).length],
  ];
  for (const [which, label, count] of views) {
    const pick = keepFocus(button(`convs-view${view === which ? " on" : ""}`, label, () => {
      view = which;
      waiting = null;
      redraw();
    }), `convs ${which}`);
    pick.setAttribute("aria-pressed", String(view === which));
    if (count !== null) pick.append(el("span", "convs-n", String(count)));
    node.append(pick);
  }
  return node;
}

/** One of the agents' at work now (Now's): its color and what it does. */
export interface Live {
  tone: Tone;
  label: string;
}

/** The list: its search and filters, then a section per day. `live`: Now's, by their ids; `just`, the one the box just started (#263). */
export function allItems(live: ReadonlyMap<string, Live>, redraw: () => void, just: string | null = null): HTMLElement[] {
  if (!reading && Date.now() - readAt > FRESH_MS) void read(redraw);
  const field = textField(SEARCH, {
    placeholder: t("convs.search"),
    label: t("convs.searchLabel"),
    max: MAX_SEARCH,
    line: true,
    onInput: () => {
      shown = PAGE;
      redraw();
    },
    onSubmit: () => undefined,
    // Esc empties the search, then lets the keys go.
    onEscape: () => {
      if (field.value === "") {
        field.blur();
        return;
      }
      field.value = "";
      shown = PAGE;
      redraw();
    },
  });
  const head = el("div", "convs-head");
  head.append(field, filters(redraw));
  const items: HTMLElement[] = [head];
  if (listed === null) return [...items, el("p", "tab-none", t(failed ? "convs.failed" : "convs.reading"))];
  const kept = inList();
  const hidden = kept.filter((c) => c.hidden).length;
  if (hidden === 0) showHidden = false;
  if (picked) {
    // One picked that left the list (moved, deleted elsewhere) is let go.
    const there = new Set(kept.map(keyOf));
    for (const key of picked) if (!there.has(key)) picked.delete(key);
  }
  const words = fold(fieldText(SEARCH)).split(/\s+/).filter(Boolean);
  const found = kept.filter((c) => (showHidden || !c.hidden) && (agent === null || c.agent === agent) && (origin === null || c.origin === origin) && matches(c, words));
  const filtered = words.length > 0 || agent !== null || origin !== null;
  if (kept.length === 0) items.push(el("p", "tab-none", t("convs.none")));
  else if (found.length === 0) items.push(el("p", "tab-none", t(!filtered && !showHidden && hidden > 0 ? "convs.allHidden" : "convs.noMatch")));
  const now = new Date();
  let section: Day | null = null;
  for (const conversation of found.slice(0, shown)) {
    const when = dayOf(conversation.updated, now);
    if (when !== section) {
      items.push(el("div", "tab-section", t(SECTIONS[when])));
      section = when;
    }
    items.push(row(conversation, live.get(conversation.id), stamp(conversation.updated, when, now), redraw, conversation.id === just));
  }
  const left = found.length - shown;
  if (left > 0) {
    items.push(keepFocus(button("btn-neutral convs-more", t("convs.more", Math.min(PAGE, left)), () => {
      shown += PAGE;
      redraw();
    }), "convs more"));
  }
  const end = foot(found.slice(0, shown), hidden, live, redraw);
  if (end) items.push(end);
  return items;
}

/** A conversation the box just started: read again on the next draw, until it is listed (#263). */
export function staleAll(): void {
  readAt = 0;
  // One under way may have looked before the conversation was written: its answer is not fresh.
  if (reading) missed = true;
}

export const isListed = (id: string): boolean => listed?.some((c) => c.id === id) ?? false;

/** In the list: not on their way to the Trash (the hidden ones included). */
function inList(): ConversationListed[] {
  const away = new Set([...moving, ...(leaving?.conversations.map(keyOf) ?? [])]);
  return (listed ?? []).filter((c) => !away.has(keyOf(c)));
}

/** Esc in All: the question, the "…" open, then "Select" go first; true when one did. */
export function allEscape(): boolean {
  if (askingMany) {
    askingMany = false;
    focusOnDraw("convs pick delete");
  } else if (picked) {
    picked = null;
    focusOnDraw("convs select");
  } else if (menu?.asking) {
    focusOnDraw(`conv delete ${menu.key}`);
    menu = { key: menu.key, asking: false };
  } else if (menu) {
    focusOnDraw(`conv menu ${menu.key}`);
    menu = null;
  } else {
    return false;
  }
  return true;
}

async function read(redraw: () => void): Promise<void> {
  reading = true;
  missed = false;
  const asked = changes;
  try {
    const got = await api.conversationsAll();
    // A hide or a move since it was asked: its answer may not know it, so it is read again.
    if (asked === changes) {
      listed = got;
      failed = false;
      readAt = missed ? 0 : Date.now();
    }
  } catch {
    // The list read before stays; the next drawing past FRESH_MS tries again (at once after a change).
    failed = true;
    if (asked === changes) readAt = missed ? 0 : Date.now();
  } finally {
    reading = false;
  }
  redraw();
}

/** "Claude Code · Codex" and "Where: VS Code · Terminal…", each with its "all" first. */
function filters(redraw: () => void): HTMLElement {
  const node = el("div", "convs-chips");
  const chip = (label: string, on: boolean, pick: () => void, key: string): HTMLButtonElement => {
    const press = keepFocus(button(`convs-chip${on ? " on" : ""}`, label, () => {
      pick();
      shown = PAGE;
      redraw();
    }), `convs chip ${key}`);
    press.setAttribute("aria-pressed", String(on));
    return press;
  };
  const agents = el("span", "convs-group");
  agents.setAttribute("role", "group");
  agents.setAttribute("aria-label", t("convs.agents"));
  agents.append(chip(t("convs.anyAgent"), agent === null, () => {
    agent = null;
  }, "agent any"));
  for (const which of AGENTS) {
    agents.append(chip(agentName(which === "claude" ? "claude-code" : "codex"), agent === which, () => {
      agent = which;
    }, `agent ${which}`));
  }
  const where = el("span", "convs-group");
  where.setAttribute("role", "group");
  where.setAttribute("aria-label", t("convs.where"));
  where.append(el("span", "convs-label", `${t("convs.where")}:`), chip(t("convs.anywhere"), origin === null, () => {
    origin = null;
  }, "where any"));
  // Only where some conversation began, and the one picked.
  for (const which of ORIGINS.filter((o) => o === origin || listed?.some((c) => c.origin === o))) {
    where.append(chip(t(`convs.origin.${which}`), origin === which, () => {
      origin = which;
    }, `where ${which}`));
  }
  node.append(agents, where);
  return node;
}

/** Lowercase, without accents: "Revisão" is found as "revisao". */
const fold = (text: string): string => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function matches(conversation: ConversationListed, words: string[]): boolean {
  if (words.length === 0) return true;
  let text = folded.get(conversation);
  if (text === undefined) {
    text = fold(`${conversation.title}\n${conversation.folder}\n${conversation.first}`);
    folded.set(conversation, text);
  }
  return words.every((word) => text.includes(word));
}

function dayOf(iso: string, now: Date): Day {
  const at = Date.parse(iso);
  if (!Number.isFinite(at)) return "older";
  // From midnight, as the calendar counts (a day of 23 or 25 hours included).
  const since = (days: number): number => new Date(now.getFullYear(), now.getMonth(), now.getDate() - days).getTime();
  if (at >= since(0)) return "today";
  if (at >= since(1)) return "yesterday";
  if (at >= since(6)) return "week";
  return "older";
}

/** "14:02" today and yesterday; "Wed 14:02" this week; "5 Dec" before, with its year when another. */
function stamp(iso: string, day: Day, now: Date): string {
  const at = new Date(Date.parse(iso));
  if (!Number.isFinite(at.getTime())) return "";
  const format: Intl.DateTimeFormatOptions =
    day === "week"
      ? { weekday: "short", hour: "2-digit", minute: "2-digit" }
      : day === "older"
        ? { day: "numeric", month: "short", ...(at.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }) }
        : { hour: "2-digit", minute: "2-digit" };
  return new Intl.DateTimeFormat(language() === "pt" ? "pt-BR" : "en-US", format).format(at);
}

/** A conversation: a click anywhere on it opens its history (in "Select", picks it); the keyboard reaches its title. */
function row(conversation: ConversationListed, live: Live | undefined, when: string, redraw: () => void, just: boolean): HTMLElement {
  const key = keyOf(conversation);
  const title = conversation.title || t("convs.untitled");
  const node = el("div", `rev-row conv-row${live ? ` conv-live tone-${live.tone}` : ""}${conversation.hidden ? " conv-hidden" : ""}${just ? " conv-just" : ""}`);
  const press = (): void => {
    if (picked) {
      if (!live) pick(key);
    } else if (menu?.key === key) {
      menu = null;
      focusOnDraw(`conv menu ${key}`);
    } else {
      waiting = null;
      openHistory(conversation, redraw);
    }
    redraw();
  };
  node.addEventListener("click", press);
  const name = keepFocus(el("button", "rev-title conv-title", title), `conv ${conversation.agent} ${conversation.id}`);
  name.type = "button";
  name.title = conversation.title;
  name.addEventListener("click", (event) => {
    event.stopPropagation();
    press();
  });
  const facts = [t(`convs.origin.${conversation.origin}`), ...(live ? [live.label] : []), t("convs.messages", conversation.messages)];
  if (conversation.helpers > 0) facts.push(t("convs.helpers", conversation.helpers));
  if (conversation.pull) facts.push(t("convs.pull", conversation.pull.number));
  if (conversation.hidden) facts.push(t("convs.hidden"));
  const where = el("span", "rev-where", shortFolder(conversation.folder));
  where.title = conversation.folder;
  const sub = el("span", "rev-sub");
  sub.append(where, el("span", "conv-facts", facts.join(" · ")));
  let start: HTMLElement = agentIcon(conversation.agent === "claude" ? "claude-code" : "codex");
  if (picked) {
    const lead = el("span", "conv-lead");
    lead.append(pickBox(key, title, live, redraw), start);
    start = lead;
  }
  const end = el("span", "conv-end");
  end.append(el("span", "rev-age", when));
  if (!picked) end.append(moreButton(conversation, key, title, redraw));
  node.append(start, name, end, sub);
  if (!picked && menu?.key === key) node.append(menuPanel(conversation, key, title, live, redraw));
  return node;
}

/** "…": hide it, or delete it once stopped. */
function moreButton(conversation: ConversationListed, key: string, title: string, redraw: () => void): HTMLButtonElement {
  const open = menu?.key === key;
  const more = keepFocus(button("conv-more convs-act", "…", () => {
    menu = open ? null : { key, asking: false };
    note = null;
    focusOnDraw(open ? `conv menu ${key}` : conversation.hidden ? `conv show ${key}` : `conv hide ${key}`, !open);
    redraw();
  }), `conv menu ${key}`);
  more.setAttribute("aria-label", t("convs.menu", title));
  more.setAttribute("aria-expanded", String(open));
  return more;
}

/** Under the row its "…" opened: Hide (or Show again) and Delete…, or the question Delete… asks. */
function menuPanel(conversation: ConversationListed, key: string, title: string, live: Live | undefined, redraw: () => void): HTMLElement {
  const panel = el("div", "conv-menu");
  panel.setAttribute("role", "group");
  panel.setAttribute("aria-label", t("convs.actions", title));
  // Its clicks stay in it: the row's would open the history.
  panel.addEventListener("click", (event) => event.stopPropagation());
  if (menu?.asking) {
    asked(panel, [conversation], live !== undefined, `conv ${key}`, () => {
      menu = { key, asking: false };
      focusOnDraw(`conv delete ${key}`);
    }, redraw);
    return panel;
  }
  const hide = conversation.hidden
    ? keepFocus(button("btn-neutral convs-act", t("convs.showAgain"), () => void hideThem([conversation], false, redraw)), `conv show ${key}`)
    : keepFocus(button("btn-neutral convs-act", t("convs.hide"), () => void hideThem([conversation], true, redraw)), `conv hide ${key}`);
  const remove = keepFocus(button("btn-neutral convs-act conv-delete", t("convs.delete"), () => {
    menu = { key, asking: true };
    focusOnDraw(`conv ${key} cancel`, true);
    redraw();
  }), `conv delete ${key}`);
  // One running now stays: its agent is still writing it.
  remove.disabled = live !== undefined;
  panel.append(hide, el("span", "conv-hint", t(conversation.hidden ? "convs.showAgainHint" : "convs.hideHint")), el("span", "hist-gap"), remove);
  if (live) panel.append(el("span", "conv-hint", t("convs.running")));
  return panel;
}

/** "Delete …?": what it does, Cancel and Move to the Trash (`focus` keys them: "<focus> cancel", "<focus> trash"). */
function asked(panel: HTMLElement, conversations: ConversationListed[], running: boolean, focus: string, cancel: () => void, redraw: () => void): void {
  panel.classList.add("conv-confirm");
  const [one] = conversations;
  if (conversations.length === 1 && one) {
    panel.append(el("p", "", t("convs.deleteOne", one.title || t("convs.untitled"), agentName(one.agent === "claude" ? "claude-code" : "codex"))));
    if (one.helpers > 0) panel.append(el("p", "conv-hint", t("convs.helpersGo", one.helpers)));
  } else {
    panel.append(el("p", "", t("convs.deleteMany", conversations.length)));
  }
  const go = keepFocus(button("btn-deny convs-act", t("convs.toTrash"), () => toTrash(conversations, redraw)), `${focus} trash`);
  go.disabled = running;
  const buttons = el("div", "conv-buttons");
  buttons.append(keepFocus(button("btn-neutral convs-act", t("common.cancel"), () => {
    cancel();
    redraw();
  }), `${focus} cancel`), go);
  panel.append(buttons);
}

/** "Select"'s box on a row; one running now cannot be picked. */
function pickBox(key: string, title: string, live: Live | undefined, redraw: () => void): HTMLInputElement {
  const box = keepFocus(el("input", "conv-pick convs-act"), `conv pick ${key}`);
  box.type = "checkbox";
  box.checked = picked?.has(key) ?? false;
  box.disabled = live !== undefined;
  if (live) box.title = t("convs.running");
  box.setAttribute("aria-label", live ? `${t("convs.pickOne", title)} (${t("convs.running")})` : t("convs.pickOne", title));
  box.addEventListener("click", (event) => event.stopPropagation());
  box.addEventListener("change", () => {
    pick(key);
    redraw();
  });
  // The island leaves a field's Esc to it: here it ends "Select".
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !allEscape()) return;
    event.preventDefault();
    redraw();
  });
  return box;
}

function pick(key: string): void {
  if (!picked) return;
  if (picked.has(key)) picked.delete(key);
  else picked.add(key);
  askingMany = false;
}

/**
 * Below the list, in sight as it scrolls: the time to undo, what the last
 * move said, and "Select" with "Show hidden"; in "Select", how many of the
 * rows drawn (`drawn`) are picked and what to do with them.
 */
function foot(drawn: ConversationListed[], hidden: number, live: ReadonlyMap<string, Live>, redraw: () => void): HTMLElement | null {
  const node = el("div", "convs-foot");
  if (leaving) node.append(leavingLine(leaving, redraw));
  if (note) node.append(el("p", "convs-note", note));
  const bar = el("div", "convs-bar");
  if (picked) {
    // Only the ones in sight: one picked, then left out by the search, stays as it is.
    const chosen = drawn.filter((c) => picked?.has(keyOf(c)));
    const stopped = chosen.filter((c) => !live.has(c.id));
    if (askingMany && stopped.length > 0) {
      const panel = el("div", "conv-menu");
      asked(panel, stopped, false, "convs many", () => {
        askingMany = false;
        focusOnDraw("convs pick delete");
      }, redraw);
      node.append(panel);
    }
    const running = drawn.some((c) => live.has(c.id));
    bar.append(el("span", "conv-hint", running ? `${t("convs.picked", chosen.length)} · ${t("convs.runningStays")}` : t("convs.picked", chosen.length)), el("span", "hist-gap"));
    const hide = keepFocus(button("btn-neutral convs-act", t("convs.hidePicked"), () => void hideThem(chosen, true, redraw)), "convs pick hide");
    hide.disabled = chosen.length === 0;
    const remove = keepFocus(button("btn-neutral convs-act conv-delete", t("convs.deletePicked", stopped.length), () => {
      askingMany = true;
      focusOnDraw("convs many cancel");
      redraw();
    }), "convs pick delete");
    remove.disabled = stopped.length === 0;
    bar.append(keepFocus(button("hist-link convs-act", t("common.cancel"), () => {
      picked = null;
      askingMany = false;
      focusOnDraw("convs select");
      redraw();
    }), "convs pick cancel"), hide, remove);
  } else {
    if (drawn.length > 0) {
      bar.append(keepFocus(button("hist-link convs-act", t("convs.select"), () => {
        picked = new Set();
        menu = null;
        note = null;
        const first = drawn.find((c) => !live.has(c.id));
        focusOnDraw(first ? `conv pick ${keyOf(first)}` : "convs pick cancel");
        redraw();
      }), "convs select"));
    }
    bar.append(el("span", "hist-gap"));
    if (hidden > 0) {
      const toggle = keepFocus(button("hist-link convs-act", showHidden ? t("convs.showingHidden", hidden) : t("convs.showHidden", hidden), () => {
        showHidden = !showHidden;
        shown = PAGE;
        redraw();
      }), "convs hidden");
      toggle.setAttribute("aria-pressed", String(showHidden));
      bar.append(toggle);
    }
  }
  if (bar.querySelector("button")) node.append(bar);
  return node.childElementCount > 0 ? node : null;
}

/** "Deleted ✓ · Undo · goes to the Trash in 5 s". */
function leavingLine(going: NonNullable<typeof leaving>, redraw: () => void): HTMLElement {
  const n = going.conversations.length;
  const undo = keepFocus(button("hist-link convs-act", t("reply.undo"), () => {
    window.clearTimeout(going.timer);
    leaving = null;
    const [first] = going.conversations;
    if (first) focusOnDraw(`conv ${first.agent} ${first.id}`, true);
    redraw();
  }), "convs undo");
  undo.setAttribute("aria-label", `${t("reply.undo")} · ${t("convs.deleted", n)}`);
  const left = el("span", "convs-left", goesIn(going.until, n));
  left.dataset.trashUntil = String(going.until);
  left.dataset.n = String(n);
  left.setAttribute("aria-hidden", "true");
  const line = el("p", "convs-leaving", `${t("convs.deleted", n)} · `);
  line.append(undo, " · ", left);
  tick();
  return line;
}

const goesIn = (until: number, n: number): string => t("convs.goesIn", Math.max(1, Math.ceil((until - Date.now()) / 1000)), n);

/** The seconds left to undo, said in place: no redraw, so a click on Undo stays whole. */
function tick(): void {
  if (countdown !== undefined) return;
  countdown = window.setInterval(() => {
    const left = document.querySelectorAll<HTMLElement>("[data-trash-until]");
    for (const node of left) node.textContent = goesIn(Number(node.dataset.trashUntil), Number(node.dataset.n));
    // None in sight: drawing one starts it again.
    if (left.length === 0) {
      window.clearInterval(countdown);
      countdown = undefined;
    }
  }, 250);
}

/** Out of the list now; to the Trash once their time to undo is over. */
function toTrash(conversations: ConversationListed[], redraw: () => void): void {
  // Ones still in their time to undo wait with these: Undo puts them all back.
  const before = leaving?.conversations ?? [];
  if (leaving) window.clearTimeout(leaving.timer);
  const timer = window.setTimeout(() => void moveNow(redraw), UNDO_MS);
  leaving = { conversations: [...before, ...conversations], until: Date.now() + UNDO_MS, timer };
  menu = null;
  picked = null;
  askingMany = false;
  note = null;
  focusOnDraw("convs undo");
  redraw();
}

/** Rust moves each, only when stopped: one running now, or the system refusing, keeps it in the list. */
async function moveNow(redraw: () => void): Promise<void> {
  const going = leaving;
  if (!going) return;
  window.clearTimeout(going.timer);
  leaving = null;
  const keys = going.conversations.map(keyOf);
  for (const key of keys) moving.add(key);
  const results: TrashedOne[] = [];
  for (let at = 0; at < going.conversations.length; at += MAX_TRASHED) {
    const part = going.conversations.slice(at, at + MAX_TRASHED);
    try {
      results.push(...(await api.conversationsTrash(part.map(named))));
    } catch {
      results.push(...part.map((c) => ({ ...named(c), result: "failed" as const })));
    }
  }
  for (const key of keys) moving.delete(key);
  changes++;
  const went = new Set(results.filter((r) => r.result === "moved" || r.result === "gone").map(keyOf));
  if (listed) listed = listed.filter((c) => !went.has(keyOf(c)));
  const running = results.filter((r) => r.result === "running").length;
  const refused = results.filter((r) => r.result === "failed").length;
  note = [running > 0 ? t("convs.keptRunning", running) : "", refused > 0 ? t("convs.notMoved", refused) : ""].filter(Boolean).join(" ") || null;
  // Read again soon: Rust lets go of the files moved.
  readAt = 0;
  redraw();
}

/** Hidden from this list, or shown in it again: their files stay as they are. */
async function hideThem(conversations: ConversationListed[], hide: boolean, redraw: () => void): Promise<void> {
  note = null;
  try {
    await api.conversationsHide(conversations.map(named), hide);
  } catch {
    note = t("convs.notHidden");
    redraw();
    return;
  }
  changes++;
  const keys = new Set(conversations.map(keyOf));
  for (const c of listed ?? []) if (keys.has(keyOf(c))) c.hidden = hide;
  menu = null;
  picked = null;
  askingMany = false;
  const [first] = conversations;
  focusOnDraw(hide && !showHidden ? "convs hidden" : first ? `conv ${first.agent} ${first.id}` : "convs select");
  redraw();
}
