/**
 * The reply under the history of a conversation the island started (#263):
 * it goes on right there, in the conversation's own folder, with the box's
 * model and mode (picked here too, remembered for both); one message at a
 * time. Only while the island's log keeps it (its last conversations): an
 * older one goes on in the terminal, as the others do.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type ConversationListed, type RequestChat, type RequestsView } from "../../shared/ipc";
import { choicesFor, errorText, type Menu, replyOptions, reviewerBadge, useMode } from "../box/ask";
import { chatOf, chatRecords, failureText, fixText, requestsView, reviewBlock } from "../conversations/conversations";
import { agentGlyph } from "../notch";
import { dropField, fieldText, fillField, textField } from "../notices/field";

/** As the box's (`MAX_PROMPT_CHARS` in cortex-core). */
const MAX_PROMPT = 20_000;

/** The menu open in a reply, while its history is. */
let menu: { key: string; open: Menu } | null = null;
/** Why a reply's last send failed, by its conversation. */
const errors = new Map<string, string>();
/** The replies on their way. */
const sending = new Set<string>();
/** A menu's pick: the keys go back to the field. */
let refocus = false;

/** The island's own conversation this one is, while its log keeps it: by its session. */
export function islandChat(conversation: ConversationListed): RequestChat | undefined {
  const agent = conversation.agent === "claude" ? "claude-code" : "codex";
  const record = requestsView()?.records.find((r) => r.agent === agent && r.session === conversation.id);
  return record ? chatOf(record.id) : undefined;
}

const keyOf = (chat: RequestChat): string => `reply ${chat.id}`;

/** The history closed: a menu open in its reply goes with it. */
export function replyClosed(): void {
  menu = null;
}

/** Esc in a history: a menu open in its reply closes first. */
export function replyEscape(): boolean {
  if (!menu) return false;
  menu = null;
  return true;
}

/**
 * What the island knows of its messages (why the last one failed, what the
 * reviewer found), and the reply. `busy`: it still answers, here or
 * elsewhere (a terminal going on with it); `keep`: a button keeps the keys
 * across redraws; `sent`: it went, and the history reads again.
 */
export function replyItems(chat: RequestChat, conversation: ConversationListed, busy: boolean, keep: (node: HTMLElement, key: string) => HTMLElement, dismiss: (id: string) => void, sent: () => void, redraw: () => void): HTMLElement[] {
  const view = requestsView();
  const key = keyOf(chat);
  // Said while it answered: once it is done, Enter sends.
  if (!busy && errors.get(key) === "chat-busy") errors.delete(key);
  const out: HTMLElement[] = [];
  const records = chatRecords(chat);
  const latest = records.at(-1);
  if (latest?.state === "failed") out.push(el("div", "req-error", failureText(latest)));
  // The reviewer on the last message, and on an earlier one whose points still wait (it reads after a message ends: the next may be out already).
  for (const record of records) {
    const review = record.review;
    if (record !== latest && !(review?.state === "done" && review.points.length > 0)) continue;
    const block = reviewBlock(record, {
      fix: (reviewed) => {
        fillReply(chat, fixText(reviewed));
        redraw();
      },
      dismiss,
    });
    if (block) out.push(block);
  }

  const node = el("div", "hist-reply");
  node.dataset.who = chat.agent;
  // With the reviewer on, what it is before you send, as in the box (ADR 0006, 12).
  if (chat.agent === "claude-code" && view?.reviewer.on) node.append(reviewerBadge(view));
  const go = (): void => void send(view, chat, conversation.id, busy, sent, redraw);
  const text = textField(key, {
    placeholder: t("convs.replyHint"),
    label: t("convs.replyTo", conversation.title || t("convs.untitled")),
    max: MAX_PROMPT,
    onInput: () => {
      if (!errors.delete(key)) return;
      redraw();
    },
    onSubmit: go,
    // The keys go back where they were; what you wrote stays.
    onEscape: () => text.blur(),
    enterSends: true,
  }, refocus);
  refocus = false;
  if (text instanceof HTMLTextAreaElement) text.rows = 2;
  // On its way, what you write would stay and go again with the next Enter.
  text.readOnly = sending.has(key);
  const field = el("div", "ask-field");
  const lead = el("span", "ask-lead");
  lead.append(agentGlyph(chat.agent));
  const enter = button("ask-send", "↵", go);
  enter.title = t("ask.send");
  enter.setAttribute("aria-label", t("ask.send"));
  enter.disabled = sending.has(key);
  field.append(lead, text, enter);
  node.append(field);
  const error = errors.get(key);
  if (error) node.append(el("div", "ask-error", errorText(error, chat.agent)));
  const options = replyOptions(view, chat.agent, chat.folder, menu?.key === key ? menu.open : null, (next, picked) => {
    menu = next ? { key, open: next } : null;
    if (picked) refocus = true;
    redraw();
  });
  // Opened from the keys, a menu leaves them on its button.
  for (const pick of options[0]?.querySelectorAll<HTMLElement>(".ask-opt") ?? []) keep(pick, `reply ${pick.dataset.menu ?? ""}`);
  node.append(...options);
  out.push(node);
  return out;
}

/** "Run the plan" (#219): in Manual, which asks before each action. */
export function runPlan(chat: RequestChat): void {
  useMode(requestsView(), chat.agent, "manual");
  fillReply(chat, t("req.runPlan.text"));
}

/** Words for you to send: above what you wrote, the caret after them; the keys in the field once drawn. */
function fillReply(chat: RequestChat, words: string): void {
  const key = keyOf(chat);
  const had = fieldText(key);
  // Already there (a second click): left as it is.
  if (had.includes(words)) return;
  const kept = had.trim() ? `${words}\n\n${had}` : words;
  // Past the limit, what you wrote stays as it was: never dropped.
  if (kept.length > MAX_PROMPT) return;
  fillField(key, kept, words.length);
  errors.delete(key);
  // The keys go to the field: what had them ("‹ All", the button clicked) lets go, or it takes them back once drawn.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

async function send(view: RequestsView | null, chat: RequestChat, session: string, busy: boolean, sent: () => void, redraw: () => void): Promise<void> {
  const key = keyOf(chat);
  const prompt = fieldText(key).trim();
  if (sending.has(key) || !prompt) return;
  // One message at a time in a conversation: said before trying.
  if (busy) {
    errors.set(key, "chat-busy");
    redraw();
    return;
  }
  sending.add(key);
  errors.delete(key);
  redraw();
  try {
    await api.requestsStart({ agent: chat.agent, ...choicesFor(view, chat.agent), folder: chat.folder, prompt, resume: session });
    if (fieldText(key).trim() === prompt) dropField(key);
    sent();
  } catch (failure) {
    const code = typeof failure === "string" ? failure : String(failure);
    // shortcut: a folder among the island's last conversations is still trusted (200 kept); if not, the generic words, until a reply can ask it again.
    errors.set(key, code.startsWith("untrusted:") ? "invalid" : code);
  } finally {
    sending.delete(key);
  }
  redraw();
}
