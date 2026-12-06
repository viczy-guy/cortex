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
import { choicesFor, errorText, type Menu, replyOptions, useMode } from "../box/ask";
import { chatOf, chatRecords, failureText, fixText, requestsView, reviewBlock } from "../conversations/conversations";
import { agentGlyph } from "../notch";
import { dropField, fieldText, fillField, textField } from "../notices/field";

/** As the box's (`MAX_PROMPT_CHARS` in cortex-core). */
const MAX_PROMPT = 20_000;

/** The reply drawn: its menu open, why its last send failed, a send under way. Another conversation's starts clean. */
let shown: string | null = null;
let menu: Menu | null = null;
let error: string | null = null;
let sending = false;

/** The island's own conversation this one is, while its log keeps it: by its session. */
export function islandChat(conversation: ConversationListed): RequestChat | undefined {
  const agent = conversation.agent === "claude" ? "claude-code" : "codex";
  const record = requestsView()?.records.find((r) => r.agent === agent && r.session === conversation.id);
  return record ? chatOf(record.id) : undefined;
}

const keyOf = (chat: RequestChat): string => `reply ${chat.id}`;

/**
 * What the island knows of its last message (why it failed, what the reviewer
 * found), and the reply. `sent`: it went, and the history reads again.
 */
export function replyItems(chat: RequestChat, conversation: ConversationListed, dismiss: (id: string) => void, sent: () => void, redraw: () => void): HTMLElement[] {
  const view = requestsView();
  const key = keyOf(chat);
  if (shown !== key) {
    shown = key;
    menu = null;
    error = null;
  }
  const out: HTMLElement[] = [];
  const latest = chatRecords(chat).at(-1);
  if (latest?.state === "failed") out.push(el("div", "req-error", failureText(latest)));
  const review = latest ? reviewBlock(latest, {
    fix: (record) => {
      fillReply(chat, fixText(record));
      redraw();
    },
    dismiss,
  }) : null;
  if (review) out.push(review);

  const node = el("div", "hist-reply");
  node.dataset.who = chat.agent;
  const go = (): void => void send(view, chat, conversation.id, sent, redraw);
  const text = textField(key, {
    placeholder: t("convs.replyHint"),
    label: t("convs.replyTo", conversation.title || t("convs.untitled")),
    max: MAX_PROMPT,
    onInput: () => {
      if (!error) return;
      error = null;
      redraw();
    },
    onSubmit: go,
    // The keys go back where they were; what you wrote stays.
    onEscape: () => text.blur(),
    enterSends: true,
  });
  if (text instanceof HTMLTextAreaElement) text.rows = 2;
  const field = el("div", "ask-field");
  const lead = el("span", "ask-lead");
  lead.append(agentGlyph(chat.agent));
  const enter = button("ask-send", "↵", go);
  enter.title = t("ask.send");
  enter.setAttribute("aria-label", t("ask.send"));
  enter.disabled = sending;
  field.append(lead, text, enter);
  node.append(field);
  if (error) node.append(el("div", "ask-error", errorText(error, chat.agent)));
  node.append(...replyOptions(view, chat.agent, chat.folder, menu, (next) => {
    menu = next;
    redraw();
  }));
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
  // The keys go to the field: what had them ("‹ All", the button clicked) lets go, or it takes them back once drawn.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

async function send(view: RequestsView | null, chat: RequestChat, session: string, sent: () => void, redraw: () => void): Promise<void> {
  const key = keyOf(chat);
  const prompt = fieldText(key).trim();
  if (sending || !prompt) return;
  // One message at a time in a conversation: said before trying.
  if (chat.busy) {
    error = "chat-busy";
    redraw();
    return;
  }
  sending = true;
  error = null;
  redraw();
  try {
    await api.requestsStart({ agent: chat.agent, ...choicesFor(view, chat.agent), folder: chat.folder, prompt, resume: session });
    // What you wrote since, if anything, stays.
    if (fieldText(key).trim() === prompt) dropField(key);
    sent();
  } catch (failure) {
    const code = typeof failure === "string" ? failure : String(failure);
    // shortcut: a folder among the island's last conversations is still trusted (200 kept); if not, the generic words, until a reply can ask it again.
    error = code.startsWith("untrusted:") ? "invalid" : code;
  } finally {
    sending = false;
  }
  redraw();
}
