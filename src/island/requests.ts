/**
 * The Requests tab (#86, ADR 0006): the last ten asked from the island,
 * newest first. A row opens its answer; a running one can be stopped, an
 * ended one answered again (the same conversation, from the box).
 */

import { button, el } from "../shared/dom";
import { language, t } from "../shared/i18n";
import type { RequestRecord, RequestsView } from "../shared/ipc";
import { shortFolder } from "./ask";
import type { ViewNotice } from "./notices";
import { agentIcon, agentName } from "./notch";

let view: RequestsView | null = null;

export const requestsView = (): RequestsView | null => view;

export function setRequestsView(next: RequestsView): void {
  view = next;
}

/** The request of this id, as last told. */
export const requestById = (id: string): RequestRecord | undefined => view?.records.find((r) => r.id === id);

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
  toggle: (id: string) => void;
  stop: (id: string) => void;
  reply: (record: RequestRecord) => void;
}

/** The rows, one open at most. */
export function requestRows(records: RequestRecord[], open: string | null, actions: RequestActions): HTMLElement {
  const list = el("div", "req-rows");
  for (const record of records) {
    const row = el("div", `req-row req-${record.state}${record.id === open ? " open" : ""}`);
    const head = button("req-head", "", () => actions.toggle(record.id));
    head.setAttribute("aria-expanded", String(record.id === open));
    const text = el("span", "req-text");
    text.append(el("span", "req-prompt", firstLine(record.prompt, 80)), el("small", "req-state", stateText(record)));
    head.append(agentIcon(record.agent), text, el("span", "req-time", clock(record.started_ms)));
    row.append(head);
    if (record.id === open) row.append(body(record, actions));
    list.append(row);
  }
  return list;
}

function body(record: RequestRecord, actions: RequestActions): HTMLElement {
  const node = el("div", "req-body");
  node.append(el("div", "req-where", `${agentName(record.agent)} · ${shortFolder(record.folder)}`));
  if (record.answer) {
    const answer = el("div", "req-answer", record.answer);
    answer.dataset.scroll = `req:${record.id}`;
    node.append(answer);
  }
  const facts: string[] = [];
  if (record.files.length > 0) facts.push(t("req.files", record.files.length));
  if (record.refused > 0) facts.push(t("req.refused", record.refused));
  if (record.unanswered > 0) facts.push(t("req.unanswered", record.unanswered));
  if (facts.length > 0) node.append(el("div", "req-facts", facts.join(" · ")));
  if (record.state === "failed") node.append(el("div", "req-error", failureText(record)));
  const buttons = el("div", "actions");
  if (record.state === "waiting" || record.state === "running") {
    buttons.append(button("btn-deny", t("req.stop"), () => actions.stop(record.id)));
  } else if (record.session) {
    buttons.append(button("btn-neutral", t("req.reply"), () => actions.reply(record)));
  }
  if (buttons.childElementCount > 0) node.append(buttons);
  return node;
}

/** A request ended: green with the answer's first line, red with why it failed. Stopped by you: nothing to say. */
export function doneNotice(record: RequestRecord): ViewNotice | null {
  if (record.state === "stopped") return null;
  const make = (): ViewNotice => ({
    key: `request:${record.id}`,
    tone: record.state === "done" ? "green" : "red",
    say: t(record.state === "done" ? "req.say.done" : "req.say.failed", agentName(record.agent)),
    detail: record.state === "done" ? firstLine(record.answer, 80) || shortFolder(record.folder) : failureText(record),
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
    detail: firstLine(record.prompt, 80),
    again: make,
  });
  return make();
}
