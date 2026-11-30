/**
 * The Conversations tab (#86, ADR 0006; #225): the last ten conversations
 * started from the island, newest first. A row opens its messages; a running
 * one can be stopped, an ended one gone on with (the box, in it).
 */

import { button, el } from "../shared/dom";
import { language, t } from "../shared/i18n";
import type { RequestChat, RequestRecord, RequestsView } from "../shared/ipc";
import { renameField, renamingChat, shortFolder } from "./ask";
import type { ViewNotice } from "./notices";
import { agentIcon, agentName } from "./notch";

let view: RequestsView | null = null;

export const requestsView = (): RequestsView | null => view;

export function setRequestsView(next: RequestsView): void {
  view = next;
}

/** The request of this id, as last told. */
export const requestById = (id: string): RequestRecord | undefined => view?.records.find((r) => r.id === id);

/** The conversation of a request, or of this id itself. */
export const chatOf = (id: string): RequestChat | undefined => view?.chats.find((c) => c.id === id || c.records.includes(id));

/** A conversation's requests, oldest first. */
export const chatRecords = (chat: RequestChat): RequestRecord[] =>
  chat.records.map((id) => requestById(id)).filter((r): r is RequestRecord => r !== undefined);

/** The session to go on with: the newest request that has one. */
export const chatSession = (chat: RequestChat): string | null =>
  chatRecords(chat).reverse().find((r) => r.session)?.session ?? null;

/** Its newest request is still waiting or running: one message at a time. */
export const chatBusy = (chat: RequestChat): boolean => {
  const latest = chatRecords(chat).at(-1);
  return latest?.state === "waiting" || latest?.state === "running";
};

/** Words for what Ferlo itself reports; anything else is the CLI's own. */
export function failureText(record: RequestRecord): string {
  switch (record.error) {
    case "missing-agent":
      return t("req.err.missingAgent");
    case "missing-relay":
      return t("req.err.missingRelay");
    case "folder-changed":
      return t("req.err.folderChanged");
    case "codex-mcp":
      return t("ask.err.codexMcp");
    default:
      return record.error?.trim() || t("req.failed");
  }
}

/** The first line of an answer, without Markdown marks. */
export function firstLine(text: string, max = 120): string {
  const line = text
    .split("\n")
    .map((l) => l.trim().replace(/^[#>*-]+\s*/, ""))
    .find((l) => l.length > 0) ?? "";
  const plain = line.replace(/[`*]/g, "").trim();
  return plain.length > max ? `${plain.slice(0, max - 1)}…` : plain;
}

function stateText(record: RequestRecord): string {
  switch (record.state) {
    case "waiting":
      return t("req.waiting");
    case "running":
      return record.current ?? t("req.running");
    case "done":
      return firstLine(record.answer) || t("req.done");
    case "failed":
      return failureText(record);
    case "stopped":
      return t("req.stopped");
  }
}

function clock(ms: number): string {
  return new Intl.DateTimeFormat(language() === "pt" ? "pt-BR" : "en-US", { hour: "2-digit", minute: "2-digit" }).format(new Date(ms));
}

export interface RequestActions {
  /** A conversation opened or closed. */
  toggle: (chat: string) => void;
  stop: (id: string) => void;
  /** "Go on here": the box, in this conversation. */
  reply: (chat: RequestChat) => void;
  /** "Ask to fix": the reviewer's points, in the box for your Enter. */
  fix: (record: RequestRecord) => void;
  /** "Run the plan" (#219): going on with a Claude Code plan's conversation, in Manual. */
  runPlan: (record: RequestRecord) => void;
  dismiss: (id: string) => void;
  /** "Rename" (#225). */
  rename: (chat: RequestChat) => void;
  /** "See the earlier ones": every message of the conversation. */
  earlier: (chat: string) => void;
}

/** Messages shown in an open conversation until you ask for the earlier ones. */
const SHOWN_MESSAGES = 2;

/** One row per conversation, one open at most. */
export function chatRows(chats: RequestChat[], open: string | null, all: ReadonlySet<string>, actions: RequestActions): HTMLElement {
  const list = el("div", "req-rows");
  for (const chat of chats) {
    const records = chatRecords(chat);
    const latest = records.at(-1);
    if (!latest) continue;
    const row = el("div", `req-row req-${latest.state}${chat.id === open ? " open" : ""}`);
    row.style.setProperty("--you", `var(--agent-${chat.agent})`);
    const head = button("req-head", "", () => actions.toggle(chat.id));
    head.setAttribute("aria-expanded", String(chat.id === open));
    const text = el("span", "req-text");
    text.append(el("span", "req-prompt", chat.name), el("small", "req-state", stateText(latest)));
    const side = el("span", "req-side");
    side.append(el("span", "req-time", clock(latest.started_ms)), el("small", "req-n", t("chat.messages", records.length)));
    // Renaming: the field takes the name's place, outside the button that opens it.
    if (renamingChat() === chat.id) {
      const top = el("div", "req-head req-head--rename");
      top.append(agentIcon(chat.agent), renameField(), side);
      row.append(top);
    } else {
      head.append(agentIcon(chat.agent), text, side);
      row.append(head);
    }
    if (chat.id === open) row.append(chatBody(chat, records, all.has(chat.id), actions));
    list.append(row);
  }
  return list;
}

function chatBody(chat: RequestChat, records: RequestRecord[], everything: boolean, actions: RequestActions): HTMLElement {
  const node = el("div", "req-body");
  const latest = records[records.length - 1];
  const top = el("div", "chat-head");
  const where = [agentName(chat.agent), shortFolder(chat.folder), ...(latest?.mode ? [t(`ask.mode.${latest.mode}`)] : [])];
  top.append(el("div", "req-where", where.join(" · ")), button("btn-neutral chat-small", `✎ ${t("chat.rename")}`, () => actions.rename(chat)));
  node.append(top);
  const messages = el("div", "chat-msgs");
  const hidden = everything ? 0 : Math.max(0, records.length - SHOWN_MESSAGES);
  if (hidden > 0) messages.append(button("btn-neutral chat-small chat-earlier", t("chat.earlier", hidden), () => actions.earlier(chat.id)));
  for (const record of records.slice(hidden)) messages.append(...message(record, actions));
  node.append(messages);
  const buttons = el("div", "actions");
  if (latest && (latest.state === "waiting" || latest.state === "running")) {
    buttons.append(button("btn-deny", t("req.stop"), () => actions.stop(latest.id)));
  } else if (latest && chatSession(chat)) {
    // A plan done: carrying it out is the next step (#219). Only Claude Code
    // writes one; the Codex's Plan is its sandbox read-only.
    if (latest.agent === "claude-code" && latest.mode === "plan" && latest.state === "done") buttons.append(button("btn-allow", t("req.runPlan"), () => actions.runPlan(latest)));
    buttons.append(button("btn-neutral", t("chat.goOn"), () => actions.reply(chat)));
  }
  if (buttons.childElementCount > 0) node.append(buttons);
  return node;
}

/** One message of yours, and what came back: the answer, what it changed, why it failed, what the reviewer found. */
function message(record: RequestRecord, actions: RequestActions): HTMLElement[] {
  const out: HTMLElement[] = [];
  const you = el("div", "msg-you", record.prompt);
  you.append(el("small", "msg-time", clock(record.started_ms)));
  out.push(you);
  if (record.answer) {
    const answer = el("div", "req-answer", record.answer);
    answer.dataset.scroll = `req:${record.id}`;
    out.push(answer);
  }
  if (record.state === "waiting" || record.state === "running") {
    const run = el("div", "msg-run");
    run.append(el("i"), el("span", undefined, record.current ?? t(record.state === "waiting" ? "req.waiting" : "req.running")));
    out.push(run);
  }
  const facts: string[] = [];
  if (record.files.length > 0) facts.push(t("req.files", record.files.length));
  if (record.refused > 0) facts.push(t("req.refused", record.refused));
  if (record.unanswered > 0) facts.push(t("req.unanswered", record.unanswered));
  if (record.state === "stopped") facts.push(t("req.stopped"));
  if (facts.length > 0) out.push(el("div", "req-facts", facts.join(" · ")));
  if (record.state === "failed") out.push(el("div", "req-error", failureText(record)));
  const review = reviewBlock(record, actions);
  if (review) out.push(review);
  return out;
}

/** What the mini reviewer found (ADR 0006, 12): its points, and what to do with them. */
function reviewBlock(record: RequestRecord, actions: RequestActions): HTMLElement | null {
  const review = record.review;
  if (!review || review.dismissed) return null;
  const node = el("div", "req-review");
  const name = view?.reviewer.name ?? "";
  node.style.setProperty("--reviewer", view?.reviewer.color ?? "var(--brand)");
  const head = el("div", "req-review-head");
  head.append(el("span", "req-review-dot"));
  if (review.state === "running") {
    head.append(el("b", undefined, t("req.review.reading", name)));
    node.append(head);
    return node;
  }
  if (review.state === "failed") {
    head.append(el("b", undefined, t("req.review.failed", name)));
    node.append(head, el("div", "req-error", reviewErrorText(review.error)));
    return node;
  }
  head.append(el("b", undefined, review.points.length > 0 ? t("req.review.found", name, review.points.length) : t("req.review.none", name)));
  head.append(el("span", "ask-chip", t("ask.reviewer.experimental")), el("span", "ask-chip", t("ask.reviewer.local")));
  node.append(head);
  if (review.points.length > 0) {
    const list = el("ul", "req-points");
    for (const point of review.points) {
      const item = el("li");
      if (point.file) item.append(el("code", undefined, point.line ? `${baseName(point.file)}:${point.line}` : baseName(point.file)), " ");
      item.append(point.text);
      list.append(item);
    }
    node.append(list);
    const buttons = el("div", "actions");
    if (record.session) buttons.append(button("btn-allow", t("req.review.fix"), () => actions.fix(record)));
    buttons.append(button("btn-neutral", t("req.review.ignore"), () => actions.dismiss(record.id)));
    buttons.append(button("btn-neutral", t("req.review.copy"), () => void copy(fixText(record))));
    node.append(buttons);
  }
  node.append(el("small", "req-review-note", t("req.review.note", name)));
  return node;
}

/** Words for why a review failed when Ferlo knows it; anything else is the CLI's own. */
function reviewErrorText(error: string | null | undefined): string {
  switch (error) {
    case "timeout":
      return t("req.review.timeout");
    case "stopped":
    case "closing":
      return t("req.review.stopped");
    case "no answer":
    case "no points":
      return t("req.review.noAnswer");
    case "failed":
      return t("req.failed");
    case "folder-changed":
      return t("req.err.folderChanged");
    case "missing-agent":
      return t("req.err.missingAgent");
    default:
      return error?.trim() || t("req.review.noAnswer");
  }
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** The reviewer's points, as "Ask to fix" puts them in the box and "Copy" copies them. */
export function fixText(record: RequestRecord): string {
  const lines = (record.review?.points ?? []).map((p) => (p.line ? `- ${p.file}:${p.line}: ${p.text}` : p.file ? `- ${p.file}: ${p.text}` : `- ${p.text}`));
  return `${t("req.review.fixHead")}\n${lines.join("\n")}`;
}

async function copy(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // The web view may refuse the clipboard: the text is selected for a ⌘C instead.
    const area = document.createElement("textarea");
    area.value = text;
    document.body.append(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
}

/** The reviewer found something: blue, once. */
export function reviewNotice(record: RequestRecord): ViewNotice | null {
  const review = record.review;
  if (!review || review.state !== "done" || review.points.length === 0 || review.dismissed) return null;
  const name = view?.reviewer.name ?? "";
  const make = (): ViewNotice => ({
    key: `request-review:${record.id}`,
    tone: "blue",
    say: t("req.review.found", name, review.points.length),
    detail: chatOf(record.id)?.name ?? firstLine(review.points[0]?.text ?? "", 80),
    again: make,
  });
  return make();
}

/** A request ended: green with the answer's first line, red with why it failed. Stopped by you: nothing to say. */
export function doneNotice(record: RequestRecord): ViewNotice | null {
  if (record.state === "stopped") return null;
  const make = (): ViewNotice => ({
    key: `request:${record.id}`,
    tone: record.state === "done" ? "green" : "red",
    say: t(record.state === "done" ? "req.say.done" : "req.say.failed", agentName(record.agent)),
    detail: chatOf(record.id)?.name ?? (record.state === "done" ? firstLine(record.answer, 80) || shortFolder(record.folder) : failureText(record)),
    again: make,
  });
  return make();
}

/** A request's card waited 9 minutes for nobody, and counted as a "no". */
export function unansweredNotice(record: RequestRecord): ViewNotice {
  const make = (): ViewNotice => ({
    key: `request-wait:${record.id}`,
    tone: "amber",
    say: t("req.say.waited"),
    detail: chatOf(record.id)?.name ?? firstLine(record.prompt, 80),
    again: make,
  });
  return make();
}
