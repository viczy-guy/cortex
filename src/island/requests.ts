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
  /** "Ask to fix": the reviewer's points, in the box for your Enter. */
  fix: (record: RequestRecord) => void;
  /** "Run the plan" (#219): going on with a Claude Code plan's conversation, in Manual. */
  runPlan: (record: RequestRecord) => void;
  dismiss: (id: string) => void;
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
  const where = [agentName(record.agent), shortFolder(record.folder), ...(record.mode ? [t(`ask.mode.${record.mode}`)] : [])];
  node.append(el("div", "req-where", where.join(" · ")));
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
  const review = reviewBlock(record, actions);
  if (review) node.append(review);
  const buttons = el("div", "actions");
  if (record.state === "waiting" || record.state === "running") {
    buttons.append(button("btn-deny", t("req.stop"), () => actions.stop(record.id)));
  } else if (record.session) {
    // A plan done: carrying it out is the next step (#219). Only Claude Code
    // writes one; the Codex's Plan is its sandbox read-only.
    if (record.agent === "claude-code" && record.mode === "plan" && record.state === "done") buttons.append(button("btn-allow", t("req.runPlan"), () => actions.runPlan(record)));
    buttons.append(button("btn-neutral", t("req.reply"), () => actions.reply(record)));
  }
  if (buttons.childElementCount > 0) node.append(buttons);
  return node;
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
    detail: firstLine(review.points[0]?.text ?? "", 80),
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
