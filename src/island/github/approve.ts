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

type Verdict = "approve" | "request_changes";

interface Step {
  verdict: Verdict;
  sending: boolean;
  done: boolean;
  error: string | null;
  /** Its field takes the keys once drawn: your click opened it. */
  focus: boolean;
}

/** By pull request: the question open, on its way, or what came of it. */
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
 * GitHub's answer came: a review sent leaves once its pull request asks no
 * more. A question still open keeps its words, even when an account's
 * answer failed for a while.
 */
export function keepReviews(asking: ReadonlySet<string>): void {
  for (const [url, step] of steps) if (step.done && !asking.has(url)) steps.delete(url);
  if (openRow !== null && !asking.has(openRow)) openRow = null;
}

const fieldKey = (url: string): string => `changes:${url}`;

/** The deck's line for `url`: opened in place, or closed again. */
export function toggleRow(url: string): void {
  openRow = openRow === url ? null : url;
  if (openRow) keepOpen();
  redraw();
}

export const rowOpen = (url: string): boolean => openRow === url;

/** Approve… and Request changes…, for the box's buttons. */
export function verdictButtons(pull: PullRequest): HTMLElement[] {
  const ask = (verdict: Verdict): void => {
    steps.set(pull.url, { verdict, sending: false, done: false, error: null, focus: verdict === "request_changes" });
    keepOpen();
    redraw();
  };
  return [
    el("span", "box-gap"),
    button("btn-neutral", t("review.requestChanges"), () => ask("request_changes")),
    button("btn-neutral", t("review.approve"), () => ask("approve")),
  ];
}

/** Below the ticket once one was clicked: the question, or what came of it; none before. */
export function verdictPanel(pull: PullRequest, login: string): HTMLElement | null {
  const step = steps.get(pull.url);
  if (!step) return null;
  const changes = step.verdict === "request_changes";
  if (step.done) return el("p", "box-done", t(changes ? "review.changed" : "review.approved", pull.number));
  const panel = el("div", "box-confirm");
  const repo = pull.repo.split("/").at(-1) ?? pull.repo;
  panel.append(el("b", undefined, t(changes ? "review.askChanges" : "review.askApprove", pull.number, repo, login)));
  if (!changes) for (const [text, hot] of cares(pull)) panel.append(el("p", hot ? "box-warn box-warn--hot" : "box-warn", text));
  const cancel = (): void => {
    steps.delete(pull.url);
    redraw();
  };
  const go = button(changes ? "btn-neutral" : "btn-allow", t(step.sending ? "review.sending" : changes ? "review.doChanges" : "review.doApprove"), () => void send(pull, login));
  if (changes) {
    const written = (): boolean => fieldText(fieldKey(pull.url)).trim() !== "";
    const field = textField(
      fieldKey(pull.url),
      {
        placeholder: t("review.changesPlaceholder"),
        label: t("review.changesLabel"),
        max: MAX_WORDS,
        onInput: () => {
          go.disabled = step.sending || !written();
        },
        onSubmit: () => void send(pull, login),
        onEscape: cancel,
      },
      step.focus,
    );
    step.focus = false;
    field.disabled = step.sending;
    panel.append(field);
    go.disabled = step.sending || !written();
  } else go.disabled = step.sending;
  if (step.error) panel.append(el("p", "box-error", t("review.failed", fromRust(step.error))));
  const no = button("btn-text", t("common.cancel"), cancel);
  no.disabled = step.sending;
  const row = el("div", "box-buttons");
  row.append(no, go);
  panel.append(row);
  return panel;
}

/** What deserves care before approving, only when it is true: the checks, and what its plan destroys. */
function cares(pull: PullRequest): [string, boolean][] {
  const out: [string, boolean][] = [];
  if (pull.checks === "pending") out.push([t("review.checksRunning"), false]);
  if (pull.checks === "failing") out.push([t("review.checksFailing"), false]);
  const plan = pull.plan;
  const gone = plan?.stage === "planned" ? plan.destroy + plan.replace : 0;
  if (plan && gone > 0) out.push([t(plan.destroy > 0 ? "review.destroys" : "review.replaces", gone, plan.production), true]);
  return out;
}

async function send(pull: PullRequest, login: string): Promise<void> {
  const step = steps.get(pull.url);
  if (!step || step.sending || step.done) return;
  const changes = step.verdict === "request_changes";
  const text = changes ? fieldText(fieldKey(pull.url)) : "";
  if (changes && text.trim() === "") return;
  step.sending = true;
  step.error = null;
  redraw();
  try {
    await api.githubReview(login, pull.url, step.verdict, text);
    step.done = true;
    dropField(fieldKey(pull.url));
  } catch (error) {
    // The words stay in their field, to send again or copy.
    step.error = String(error);
    step.focus = changes;
  }
  step.sending = false;
  redraw();
}
