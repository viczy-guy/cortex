/**
 * A conversation's history (#262), in the Agents tab, from a click in All:
 * what you wrote and its answers, each command or file folded on a line, the
 * helpers it called, what you allowed on its card, the pull request it opened
 * and the errors in red. Rust reads its file only when it is opened (and
 * again while it runs), the last messages first; nothing of it leaves the
 * computer. From here it goes on in the island's terminal.
 */

import { button, copy, el } from "../../shared/dom";
import { language, t } from "../../shared/i18n";
import { api, type ConversationHistory, type ConversationListed, type HistoryEntry, type RequestChat } from "../../shared/ipc";
import type { Mascot } from "../../shared/mascots";
import { newIn, shortFolder } from "../box/ask";
import { continueInTerminal } from "../box/shell";
import { endTerminal } from "../box/terminal";
import { sticker } from "../helpers/helpers";
import { agentIcon } from "../notch";
import { requestById } from "../conversations/conversations";
import type { Live } from "./list";
import { islandChat, replyClosed, replyItems, runPlan } from "./reply";

/** Messages read at first, and how many more each "Show the earlier ones" brings. */
const FIRST = 30;
const MORE = 100;
/** Rust keeps this many messages at most (`MAX_WANTED`): past it, no more come. */
const MOST = 10_000;
/** Read again, while shown and it runs, at most this often. */
const FRESH_MS = 15_000;

interface Open {
  conversation: ConversationListed;
  messages: number;
  history: ConversationHistory | null;
  reading: boolean;
  /** Why the last reading failed: a code from Rust. */
  failed: string | null;
  readAt: number;
  /** Readings asked: only the last one's answer is taken. */
  asked: number;
  /** The messages asked for by the reading shown. */
  got: number;
  /** Once drawn: to its end (it opened), or its start (the earlier ones came). */
  scroll: "end" | "start" | null;
  /** What the last click did, in words. */
  said: string | null;
  /** The island's terminal runs something: ending it is yours to say. */
  busy: boolean;
  /** A reply went (#263): each reading since shows its end. */
  follow: boolean;
}

let open: Open | null = null;
/** A history open but not drawn (another tab, the box): back, it shows its end again. */
let away = false;
/** Where the keys go once drawn (a `data-focus` key): the history's "‹ All", or back to the conversation's title in the list. */
let focusNext: string | null = null;
/** And brought into view as it takes them: a row's actions or question, just opened under it. */
let scrollNext = false;

/** The keys on their way back to this one: drawn twice in a row, the second drawing keeps them too. */
let returning: string | null = null;

/**
 * A button the island draws anew on every redraw: when the one it replaces
 * had the keyboard's focus, it gets it, so the keys keep their place.
 */
export function keepFocus<T extends HTMLElement>(node: T, key: string): T {
  node.dataset.focus = key;
  const active = document.activeElement;
  const had = active instanceof HTMLElement && active !== node && active.dataset.focus === key;
  // A place asked for (`focusNext`, given in `historyDrawn`) wins over where the keys were.
  if (focusNext === null && (had || returning === key)) {
    returning = key;
    queueMicrotask(() => {
      returning = null;
      if (node.isConnected) node.focus({ preventScroll: true });
    });
  }
  return node;
}

/** Once drawn, the keys go to the button `key` (a `data-focus` key), in view when `scroll`. */
export function focusOnDraw(key: string, scroll = false): void {
  focusNext = key;
  scrollNext = scroll;
}

export const historyOpen = (): boolean => open !== null;

/** A click on a conversation in All. */
export function openHistory(conversation: ConversationListed, redraw: () => void): void {
  const opened: Open = { conversation, messages: FIRST, history: null, reading: false, failed: null, readAt: 0, asked: 0, got: 0, scroll: null, said: null, busy: false, follow: false };
  open = opened;
  focusNext = "hist back";
  void read(opened, redraw);
}

/** "‹ All", or Esc: the keys go back to where it was in the list; `back` false, they stay for the box opening over it (#263). */
export function closeHistory(back = true): void {
  if (open && back) focusNext = `conv ${open.conversation.agent} ${open.conversation.id}`;
  open = null;
  replyClosed();
}

/** A request of the conversation shown ended (#263): read again, its answer written by now. */
export function staleHistory(agent: ConversationListed["agent"], id: string): void {
  if (open?.conversation.agent === agent && open.conversation.id === id) open.readAt = 0;
}

/** The history drawn: its head, its messages, and what goes on with it. `now`: Now's, by their ids; `dismiss`: a reviewer's points set aside. */
export function historyItems(now: ReadonlyMap<string, Live>, mascot: Mascot, toNow: () => void, dismiss: (id: string) => void, redraw: () => void): HTMLElement[] {
  const shown = open;
  if (!shown) return [];
  const live = now.get(shown.conversation.id);
  // The island's own: it answers before Now shows it, and after (#263).
  const chat = islandChat(shown.conversation);
  const latest = chat ? requestById(chat.records.at(-1) ?? "") : undefined;
  const answering = latest?.state === "waiting" || latest?.state === "running";
  // Read again while it answers; and once marked stale (a reply sent, a request ended).
  if ((live || answering || shown.readAt === 0) && !shown.reading && Date.now() - shown.readAt > FRESH_MS) void read(shown, redraw);
  const { conversation } = shown;
  const agent = conversation.agent === "claude" ? "claude-code" : "codex";
  const head = el("div", "hist-head");
  const back = keepFocus(button("hist-link hist-back", t("convs.back"), () => {
    closeHistory();
    redraw();
  }), "hist back");
  const title = el("div", "hist-title");
  title.append(agentIcon(agent), el("span", undefined, conversation.title || t("convs.untitled")));
  head.append(back, title, el("p", "hist-meta", meta(conversation)));

  const log = el("div", "hist-log");
  log.setAttribute("role", "log");
  log.setAttribute("aria-label", t("convs.historyOf", conversation.title || t("convs.untitled")));
  log.dataset.scroll = `history ${conversation.agent} ${conversation.id}`;
  const history = shown.history;
  if (!history) {
    log.append(el("p", "tab-none", shown.failed ? failure(shown.failed) : t("convs.readingOne")));
  } else {
    if (history.earlier > 0 && shown.got >= MOST) {
      log.append(el("span", "hist-start", t("convs.notShown", history.earlier)));
    } else if (history.earlier > 0) {
      const more = Math.min(MORE, history.earlier);
      log.append(keepFocus(button("hist-link hist-earlier", t("convs.earlier", more), () => {
        shown.messages += MORE;
        shown.scroll = "start";
        void read(shown, redraw);
      }), "hist earlier"));
    } else {
      log.append(el("span", "hist-start", t("convs.start")));
    }
    for (const entry of history.entries) log.append(...item(entry, agent, mascot));
    if (history.entries.length === 0) log.append(el("p", "tab-none", t("convs.emptyOne")));
    if (live) {
      const now = el("div", "hist-now");
      now.append(el("i", "hist-spin"), `${live.label}…`);
      log.append(now);
    }
    if (shown.failed) log.append(el("p", "hist-said", failure(shown.failed)));
  }
  // Nothing read yet (or no longer there): nothing to go on with.
  if (!history && !live) return [head, log];
  return [head, log, foot(shown, live, chat, answering, toNow, dismiss, redraw)];
}

/** Called once the island drew: a history just opened shows its end, and earlier ones brought, their start; the keys go where they belong. */
export function historyDrawn(): void {
  if (focusNext) {
    const key = focusNext;
    const scroll = scrollNext;
    focusNext = null;
    scrollNext = false;
    // Queued after the focus a redrawn tab or button gives back while drawn, so this one wins.
    queueMicrotask(() => [...document.querySelectorAll<HTMLElement>("[data-focus]")].find((node) => node.dataset.focus === key)?.focus({ preventScroll: !scroll }));
  }
  const log = document.querySelector<HTMLElement>(".hist-log");
  if (!log) {
    away = open !== null;
    return;
  }
  if (away && open) open.scroll ??= "end";
  away = false;
  if (!open?.scroll || !open.history) return;
  log.scrollTop = open.scroll === "end" ? log.scrollHeight : 0;
  open.scroll = null;
}

async function read(shown: Open, redraw: () => void): Promise<void> {
  const asked = ++shown.asked;
  const messages = shown.messages;
  shown.reading = true;
  let history: ConversationHistory | null = null;
  let failed = "";
  try {
    history = await api.conversationHistory(shown.conversation.agent, shown.conversation.id, messages);
  } catch (error) {
    failed = String(error);
  }
  // More were asked for meanwhile: that reading's answer is the one.
  if (asked !== shown.asked) return;
  shown.reading = false;
  shown.readAt = Date.now();
  if (history) {
    if (!shown.history || shown.follow) shown.scroll ??= "end";
    shown.history = history;
    shown.got = messages;
    shown.failed = null;
  } else {
    // What was read before stays.
    shown.failed = failed;
    shown.scroll = null;
  }
  if (open === shown) redraw();
}

/** "loja-web · VS Code · 5 Dec, 14:02 · 42 messages · 3 helpers". */
function meta(conversation: ConversationListed): string {
  const at = new Date(Date.parse(conversation.updated));
  const when = Number.isFinite(at.getTime())
    ? new Intl.DateTimeFormat(language() === "pt" ? "pt-BR" : "en-US", { dateStyle: "medium", timeStyle: "short" }).format(at)
    : "";
  const facts = [shortFolder(conversation.folder), t(`convs.origin.${conversation.origin}`), when, t("convs.messages", conversation.messages)];
  if (conversation.helpers > 0) facts.push(t("convs.helpers", conversation.helpers));
  return facts.filter(Boolean).join(" · ");
}

function failure(code: string): string {
  if (code === "gone") return t("convs.gone");
  if (code === "no-folder") return t("convs.noFolder");
  return t("convs.failedOne");
}

/** One thing in the history: a tool's refusal or permission comes before it, its failure after. */
function item(entry: HistoryEntry, agent: string, mascot: Mascot): HTMLElement[] {
  switch (entry.kind) {
    case "you": {
      const node = el("div", "hist-you");
      node.append(el("small", undefined, t("convs.you")));
      if (entry.text) node.append(el("p", undefined, entry.text));
      if (entry.image) node.append(el("p", "hist-image", t("convs.image")));
      return [node];
    }
    case "agent": {
      const node = el("div", "hist-agent");
      node.append(agentIcon(agent), el("p", undefined, entry.text));
      return [node];
    }
    case "tool": {
      const nodes: HTMLElement[] = [];
      if (entry.asked !== null) {
        const asked = el("div", `hist-asked${entry.asked ? "" : " no"}`);
        asked.append(el("b", undefined, entry.asked ? "✓" : "✗"), ` ${t(entry.asked ? "convs.allowed" : "convs.refused")}: `, el("code", undefined, entry.what));
        nodes.push(asked);
      }
      const line = el("div", "hist-tool");
      line.append(el("i", undefined, "›"), `${t(`convs.did.${entry.did}`)} `, el("code", undefined, entry.what));
      if (entry.ok !== null) line.append(el("b", entry.ok ? "hist-ok" : "hist-no", entry.ok ? "✓" : "✗"));
      if (entry.added > 0) line.append(el("span", "hist-add", `+${entry.added}`));
      if (entry.removed > 0) line.append(el("span", "hist-del", `−${entry.removed}`));
      nodes.push(line);
      if (entry.error) nodes.push(el("div", "hist-error", entry.error));
      return nodes;
    }
    case "helper": {
      const node = el("div", "hist-helper");
      const said = [entry.ask, entry.steps === null ? "" : t("convs.steps", entry.steps)].filter(Boolean).join(" · ");
      node.append(sticker(entry.name, mascot, entry.ok === true), el("b", undefined, entry.name), el("span", "hist-ask", said));
      if (entry.ok !== null) node.append(el("b", entry.ok ? "hist-ok" : "hist-no", entry.ok ? "✓" : "✗"));
      return [node];
    }
    case "pull": {
      const node = el("div", "hist-pull");
      node.append(el("b", undefined, t("convs.opened", entry.number)), el("span", undefined, entry.repo));
      return [node];
    }
    case "error":
      return [el("div", "hist-error", `✗ ${entry.text}`)];
  }
}

/** Under the history: one the island started goes on in its reply (#263); another runs (see it in Now), or the command, the folder, and Continue. */
function foot(shown: Open, live: Live | undefined, chat: RequestChat | undefined, answering: boolean, toNow: () => void, dismiss: (id: string) => void, redraw: () => void): HTMLElement {
  const node = el("div", "hist-foot");
  const { conversation } = shown;
  if (live) {
    const line = el("p", "hist-runs");
    line.append(el("i", "hist-spin"), `${t("convs.runningNow")} `, button("hist-link", t("convs.now"), () => {
      closeHistory();
      // The keys go to Now's own switch, not the list's row.
      focusNext = "convs now";
      toNow();
    }));
    node.append(line);
    if (!chat) return node;
  }
  const command = chat ? null : (shown.history?.command ?? null);
  if (chat) {
    // At work in Now and not the island's own request: a terminal goes on with it, and two would talk over each other.
    node.append(...replyItems(chat, conversation, chat.busy || live !== undefined, keepFocus, dismiss, () => {
      // Its new message shows as soon as the agent writes it, and each reading after, its end.
      shown.readAt = 0;
      shown.follow = true;
    }, redraw));
  } else if (command) {
    node.append(el("code", "hist-command", command));
  }
  const actions = el("div", "hist-actions");
  actions.append(keepFocus(button("btn-neutral", t("convs.openFolder"), () => {
    api.conversationFolder(conversation.agent, conversation.id).then(() => {
      shown.said = null;
    }, (error: unknown) => {
      shown.said = failure(String(error));
    }).finally(redraw);
  }), "hist folder"));
  if (command) {
    actions.append(keepFocus(button("btn-neutral", t("convs.copy"), () => {
      void copy(command).then((copied) => {
        shown.said = t(copied ? "convs.copied" : "convs.notCopied");
        redraw();
      });
    }), "hist copy"));
  }
  actions.append(el("span", "hist-gap"));
  const latest = chat ? requestById(chat.records.at(-1) ?? "") : undefined;
  if (latest && answering) {
    actions.append(keepFocus(button("btn-deny", t("req.stop"), () => void api.requestsStop(latest.id).catch(() => { /* It ends on its own, or with Ferlo. */ })), "hist stop"));
  } else if (chat && latest?.agent === "claude-code" && latest.mode === "plan" && latest.state === "done") {
    // A plan done: carrying it out is the next step (#219).
    actions.append(keepFocus(button("btn-allow", t("req.runPlan"), () => {
      runPlan(chat);
      redraw();
    }), "hist plan"));
  }
  // A conversation whose file names no folder has none to start in.
  const folder = chat?.folder ?? conversation.folder;
  if (folder) {
    actions.append(keepFocus(button("btn-neutral", t("convs.newHere"), () => {
      newIn(chat?.agent ?? (conversation.agent === "claude" ? "claude-code" : "codex"), folder);
    }), "hist new"));
  }
  if (command) {
    actions.append(keepFocus(button("btn-allow", t("convs.continue"), () => {
      shown.said = null;
      shown.busy = !continueInTerminal({ agent: conversation.agent, id: conversation.id });
      // Asked whether to end the terminal: the keys go to that question.
      if (shown.busy) focusNext = "hist end";
      redraw();
    }), "hist go"));
  }
  node.append(actions);
  if (shown.busy) {
    const busy = el("div", "hist-busy");
    busy.append(el("p", undefined, t("convs.busy")), keepFocus(button("btn-allow", t("convs.endAndGo"), () => {
      endTerminal();
      shown.busy = !continueInTerminal({ agent: conversation.agent, id: conversation.id });
      redraw();
    }), "hist end"), keepFocus(button("btn-neutral", t("common.cancel"), () => {
      shown.busy = false;
      focusNext = "hist go";
      redraw();
    }), "hist cancel"));
    node.append(busy);
  }
  if (shown.said) {
    const said = el("p", "hist-said", shown.said);
    said.setAttribute("role", "status");
    node.append(said);
  }
  return node;
}
