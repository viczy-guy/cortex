/**
 * Every conversation on this computer (#262): the Agents tab's "All",
 * beside "Now". Rust reads Claude Code's and the Codex's own files only
 * while this list is shown; the search looks at the title, the folder and
 * the first message, never the rest.
 */

import { button, el } from "../../shared/dom";
import { language, t } from "../../shared/i18n";
import { api, type ConversationListed, type ConversationOrigin } from "../../shared/ipc";
import { shortFolder } from "../box/ask";
import { agentIcon, agentName, type Tone } from "../notch";
import { fieldText, textField } from "../notices/field";
import { keepFocus, openHistory } from "./history";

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

export type AgentsView = "now" | "all";

let view: AgentsView = "now";
/** `null` until first read. */
let listed: ConversationListed[] | null = null;
let reading = false;
let failed = false;
let readAt = 0;
let agent: ConversationListed["agent"] | null = null;
let origin: ConversationOrigin | null = null;
let shown = PAGE;
/** Each conversation's searched words, folded once. */
const folded = new WeakMap<ConversationListed, string>();

export const agentsView = (): AgentsView => view;

/** "See it in Now", from a history. */
export function showNow(): void {
  view = "now";
}

/** "Now 3 · All 200": the two views, the one shown pressed. */
export function viewSwitch(now: number, redraw: () => void): HTMLElement {
  const node = el("div", "convs-views");
  node.setAttribute("role", "group");
  node.setAttribute("aria-label", t("convs.views"));
  const views: [AgentsView, string, number | null][] = [
    ["now", t("convs.now"), now],
    ["all", t("convs.all"), listed?.length ?? null],
  ];
  for (const [which, label, count] of views) {
    const pick = keepFocus(button(`convs-view${view === which ? " on" : ""}`, label, () => {
      view = which;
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

/** The list: its search and filters, then a section per day. `live`: Now's, by their ids. */
export function allItems(live: ReadonlyMap<string, Live>, redraw: () => void): HTMLElement[] {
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
  if (listed.length === 0) return [...items, el("p", "tab-none", t("convs.none"))];
  const words = fold(fieldText(SEARCH)).split(/\s+/).filter(Boolean);
  const found = listed.filter((c) => (agent === null || c.agent === agent) && (origin === null || c.origin === origin) && matches(c, words));
  if (found.length === 0) return [...items, el("p", "tab-none", t("convs.noMatch"))];
  const now = new Date();
  let section: Day | null = null;
  for (const conversation of found.slice(0, shown)) {
    const when = dayOf(conversation.updated, now);
    if (when !== section) {
      items.push(el("div", "tab-section", t(SECTIONS[when])));
      section = when;
    }
    items.push(row(conversation, live.get(conversation.id), stamp(conversation.updated, when, now), redraw));
  }
  const left = found.length - shown;
  if (left > 0) {
    items.push(keepFocus(button("btn-neutral convs-more", t("convs.more", Math.min(PAGE, left)), () => {
      shown += PAGE;
      redraw();
    }), "convs more"));
  }
  return items;
}

async function read(redraw: () => void): Promise<void> {
  reading = true;
  try {
    listed = await api.conversationsAll();
    failed = false;
  } catch {
    // The list read before stays; the next drawing past FRESH_MS tries again.
    failed = true;
  } finally {
    reading = false;
    readAt = Date.now();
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

/** A conversation: a click anywhere on it opens its history; the keyboard reaches its title. */
function row(conversation: ConversationListed, live: Live | undefined, when: string, redraw: () => void): HTMLElement {
  const node = el("div", `rev-row conv-row${live ? ` conv-live tone-${live.tone}` : ""}`);
  const go = (): void => {
    openHistory(conversation, redraw);
    redraw();
  };
  node.addEventListener("click", go);
  const title = keepFocus(el("button", "rev-title conv-title", conversation.title || t("convs.untitled")), `conv ${conversation.agent} ${conversation.id}`);
  title.type = "button";
  title.title = conversation.title;
  title.addEventListener("click", (event) => {
    event.stopPropagation();
    go();
  });
  const facts = [t(`convs.origin.${conversation.origin}`), ...(live ? [live.label] : []), t("convs.messages", conversation.messages)];
  if (conversation.helpers > 0) facts.push(t("convs.helpers", conversation.helpers));
  if (conversation.pull) facts.push(t("convs.pull", conversation.pull.number));
  const where = el("span", "rev-where", shortFolder(conversation.folder));
  where.title = conversation.folder;
  const sub = el("span", "rev-sub");
  sub.append(where, el("span", "conv-facts", facts.join(" · ")));
  node.append(agentIcon(conversation.agent === "claude" ? "claude-code" : "codex"), title, el("span", "rev-age", when), sub);
  return node;
}
