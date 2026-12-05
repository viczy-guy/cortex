/**
 * Approve… and Request changes… on a review request's box (#91): first a
 * question that names the pull request, its repository and the account,
 * and what deserves care; for changes, your words. Rust sends it, on that
 * click only, to a pull request it read (ADR 0007).
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type PullRequest } from "../../shared/ipc";
import { dropField, fieldText, textField } from "../notices/field";
import { cares, type Care } from "./cares";

type Verdict = "approve" | "request_changes";

interface Step {
  verdict: Verdict;
  /** The account the question named, which the review goes as, and its pull request: GitHub's id for the one shown. */
  login: string;
  url: string;
  id: string;
  /** Closed with Cancel or Esc, its words wait for the next question; they leave with the request. */
  open: boolean;
  sending: boolean;
  done: boolean;
  error: string | null;
  /** Its field takes the keys once drawn: your click opened it. */
  focus: boolean;
}

/** By account and pull request (`stepKey`): the question open or closed, on its way, or what came of it. */
const steps = new Map<string, Step>();
/** The deck's line opened in place, as its own box (#91). */
let openRow: string | null = null;
let redraw = (): void => undefined;
let keepOpen = (): void => undefined;

/** As Rust checks the words (`cortex_core::suggestion::MAX_TEXT`). */
const MAX_WORDS = 2000;

export function setReviewHooks(rerender: () => void, pin: () => void): void {
  redraw = rerender;
  keepOpen = pin;
}

/**
 * GitHub's answer came, by account: the review requests each shown one
 * read, by address, with GitHub's id for each. A question, open or closed,
 * or a review sent, leaves with its words once its account's answer no
 * longer has that pull request (answered here or on GitHub, or another one
 * at its address); while that account has no answer (it failed, it is
 * hidden), it waits.
 */
export function keepReviews(asked: ReadonlyMap<string, ReadonlyMap<string, string>>): void {
  for (const [key, step] of steps) {
    const read = asked.get(step.login.toLowerCase());
    if (read === undefined || read.get(step.url) === step.id) continue;
    steps.delete(key);
    dropField(fieldKey(key));
  }
  if (openRow !== null && ![...asked.values()].some((urls) => urls.has(openRow ?? ""))) openRow = null;
}

/** Another account shown for the same request, or another pull request at its address, never takes over a question, nor its words. */
const stepKey = (login: string, url: string, id: string): string => `${login.toLowerCase()} ${url} ${id}`;
const fieldKey = (key: string): string => `changes:${key}`;

/** The deck's line for `url`: opened in place, or closed again. */
export function toggleRow(url: string): void {
  openRow = openRow === url ? null : url;
  if (openRow) keepOpen();
  redraw();
}

export const rowOpen = (url: string): boolean => openRow === url;

/** Approve… and Request changes…, as `login`, for the box's buttons. */
export function verdictButtons(pull: PullRequest, login: string): HTMLElement[] {
  const id = pull.node_id ?? "";
  const ask = (verdict: Verdict): void => {
    steps.set(stepKey(login, pull.url, id), { verdict, login, url: pull.url, id, open: true, sending: false, done: false, error: null, focus: verdict === "request_changes" });
    keepOpen();
    redraw();
  };
  return [
    el("span", "box-gap"),
    button("btn-neutral", t("review.requestChanges"), () => ask("request_changes")),
    button("btn-neutral", t("review.approve"), () => ask("approve")),
  ];
}

/** Below the ticket once one was clicked, as `login`: the question, or what came of it; none before. */
export function verdictPanel(pull: PullRequest, login: string): HTMLElement | null {
  const key = stepKey(login, pull.url, pull.node_id ?? "");
  const step = steps.get(key);
  if (!step?.open) return null;
  const changes = step.verdict === "request_changes";
  if (step.done) return el("p", "box-done", t(changes ? "review.changed" : "review.approved", pull.number));
  const panel = el("div", "box-confirm");
  const repo = pull.repo.split("/").at(-1) ?? pull.repo;
  const question = t(changes ? "review.askChanges" : "review.askApprove", pull.number, repo, step.login);
  panel.append(el("b", undefined, question));
  if (!changes) for (const care of cares(pull)) panel.append(el("p", care.kind === "destroys" || care.kind === "replaces" ? "box-warn box-warn--hot" : "box-warn", careText(care)));
  const cancel = (): void => {
    // Nor Esc while it goes: what comes of it shows here.
    if (step.sending) return;
    step.open = false;
    redraw();
  };
  const go = button(changes ? "btn-neutral" : "btn-allow", t(step.sending ? "review.sending" : changes ? "review.doChanges" : "review.doApprove"), () => void send(key));
  if (changes) {
    const written = (): boolean => fieldText(fieldKey(key)).trim() !== "";
    const field = textField(
      fieldKey(key),
      {
        placeholder: t("review.changesPlaceholder"),
        label: t("review.changesLabel"),
        max: MAX_WORDS,
        onInput: () => {
          go.disabled = step.sending || !written();
        },
        onSubmit: () => void send(key),
        onEscape: cancel,
      },
      step.focus,
    );
    step.focus = false;
    // Read-only, not disabled, while it goes: a disabled field loses the keys and its caret.
    field.readOnly = step.sending;
    panel.append(field);
    go.disabled = step.sending || !written();
  } else go.disabled = step.sending;
  if (step.error) panel.append(el("p", "box-error", t("review.failed", fromRust(step.error))));
  const no = button("btn-text", t("common.cancel"), cancel);
  no.disabled = step.sending;
  // A screen reader's list of buttons names the pull request and the account too.
  for (const node of [no, go]) node.setAttribute("aria-label", `${node.textContent ?? ""} · ${question}`);
  const row = el("div", "box-buttons");
  row.append(no, go);
  panel.append(row);
  return panel;
}

function careText(care: Care): string {
  switch (care.kind) {
    case "running":
      return t("review.checksRunning");
    case "failing":
      return t("review.checksFailing");
    case "destroys":
      return t("review.destroys", care.n, care.production);
    case "replaces":
      return t("review.replaces", care.n, care.production);
  }
}

async function send(key: string): Promise<void> {
  const step = steps.get(key);
  if (!step?.open || step.sending || step.done) return;
  const changes = step.verdict === "request_changes";
  const text = changes ? fieldText(fieldKey(key)) : "";
  if (changes && text.trim() === "") return;
  step.sending = true;
  step.error = null;
  redraw();
  try {
    await api.githubReview(step.login, step.url, step.id, step.verdict, text);
    step.done = true;
    // Its words go, unless its request went and came back meanwhile: another question's.
    if (steps.get(key) === step) dropField(fieldKey(key));
  } catch (error) {
    // The words stay in their field, to send again or copy; the keys too, if it still has them.
    step.error = String(error);
  }
  step.sending = false;
  redraw();
}
