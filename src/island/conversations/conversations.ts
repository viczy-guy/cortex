/**
 * The conversations started from the island (#86, ADR 0006; #225), as the
 * requests' log tells them: what the reviewer found, why one failed, and
 * their notices. Each goes on under its history in All (#263).
 */

import { button, copy, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { RequestChat, RequestRecord, RequestsView } from "../../shared/ipc";
import { shortFolder } from "../box/ask";
import type { ViewNotice } from "../notices/notices";
import type { Run } from "../updates/updates";
import { agentIcon, agentName } from "../notch";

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

/** The island's new conversations with none yet (#263): waiting their turn (3 run at once) or starting; newest first. A reply has its conversation already. */
export const pendingRecords = (): RequestRecord[] =>
  (view?.records ?? []).filter((r) => !r.session && !r.chat && (r.state === "waiting" || r.state === "running")).sort((a, b) => b.started_ms - a.started_ms);

/** The island's conversations a restart would stop (#265): running or waiting their turn, one row per conversation, newest first. */
export function runningChats(): Run[] {
  const seen = new Set<string>();
  const runs: Run[] = [];
  for (const record of [...(view?.records ?? [])].sort((a, b) => b.started_ms - a.started_ms)) {
    if (record.state !== "waiting" && record.state !== "running") continue;
    const key = record.chat ?? record.id;
    if (seen.has(key)) continue;
    seen.add(key);
    runs.push({ agent: record.agent, name: chatOf(key)?.name ?? firstLine(record.prompt, 80), folder: record.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? record.folder, started_ms: record.started_ms });
  }
  return runs;
}

/** Its row at the top of Now and All until its conversation is listed (#263): who, where, what it does, your message; Stop. */
export function pendingRow(record: RequestRecord, stop: (id: string) => void): HTMLElement {
  const row = el("div", "rev-row agent-row agent-pending tone-gray");
  const folder = record.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? record.folder;
  row.append(
    agentIcon(record.agent),
    el("span", "rev-title", folder),
    button("btn-deny agent-stop", t("req.stop"), () => stop(record.id)),
    el("span", "rev-sub agent-doing", t(record.state === "waiting" ? "req.waiting" : "req.running")),
    el("span", "rev-sub agent-trail", `“${firstLine(record.prompt, 200)}”`),
  );
  return row;
}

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

/** What the mini reviewer found (ADR 0006, 12): its points, and what to do with them, over a reply (#263). */
export function reviewBlock(record: RequestRecord, actions: { fix: (record: RequestRecord) => void; dismiss: (id: string) => void }): HTMLElement | null {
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

/** The reviewer's points, as "Ask to fix" puts them in the reply and "Copy" copies them. */
export function fixText(record: RequestRecord): string {
  const lines = (record.review?.points ?? []).map((p) => (p.line ? `- ${p.file}:${p.line}: ${p.text}` : p.file ? `- ${p.file}: ${p.text}` : `- ${p.text}`));
  return `${t("req.review.fixHead")}\n${lines.join("\n")}`;
}

/** A notice's detail: which conversation, then what to know, on one line. */
function named(record: RequestRecord, what: string): string {
  const name = chatOf(record.id)?.name;
  return firstLine(name ? `${name} · ${what}` : what, 80);
}

/** Its folder and its conversation: all the day keeps of it (#305). */
const placed = (record: RequestRecord): { where: string; conversation?: string } => ({
  where: record.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? record.folder,
  ...(record.session ? { conversation: record.session } : {}),
});

/** The reviewer found something: blue, once. */
export function reviewNotice(record: RequestRecord): ViewNotice | null {
  const review = record.review;
  if (!review || review.state !== "done" || review.points.length === 0 || review.dismissed) return null;
  const name = view?.reviewer.name ?? "";
  const make = (): ViewNotice => ({
    key: `request-review:${record.id}`,
    ...placed(record),
    tone: "blue",
    say: t("req.review.found", name, review.points.length),
    detail: named(record, review.points[0]?.text ?? ""),
    agent: record.agent,
    again: make,
  });
  return make();
}

/** A request ended: green with the answer's first line, red with why it failed. Stopped by you: nothing to say. */
export function doneNotice(record: RequestRecord): ViewNotice | null {
  if (record.state === "stopped") return null;
  const make = (): ViewNotice => ({
    key: `request:${record.id}`,
    ...placed(record),
    tone: record.state === "done" ? "green" : "red",
    say: t(record.state === "done" ? "req.say.done" : "req.say.failed", agentName(record.agent)),
    detail: record.state === "done" ? chatOf(record.id)?.name ?? (firstLine(record.answer, 80) || shortFolder(record.folder)) : named(record, failureText(record)),
    agent: record.agent,
    again: make,
  });
  return make();
}

/** A request's card waited 9 minutes for nobody, and counted as a "no". */
export function unansweredNotice(record: RequestRecord): ViewNotice {
  const make = (): ViewNotice => ({
    key: `request-wait:${record.id}`,
    ...placed(record),
    tone: "amber",
    say: t("req.say.waited"),
    detail: chatOf(record.id)?.name ?? firstLine(record.prompt, 80),
    agent: record.agent,
    again: make,
  });
  return make();
}
