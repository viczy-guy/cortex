/**
 * Reply… on a comment's or a mention's box (#261): a field in the box
 * itself, as the account the notice came to. Send (⌘↩) gives 5 s to undo,
 * and only then the reply goes, beside the comment Rust read and the box
 * showed (ADR 0007). Once sent, its box stays as it was (Undo, the words of
 * a failure, what came of it) even when GitHub's next answer moves the
 * notice on.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type GithubNotice } from "../../shared/ipc";
import { dropField, fieldText, textField } from "../notices/field";

interface Step {
  /** The account it goes as, the box's notice, and the comment the box showed. */
  login: string;
  key: string;
  url: string;
  /** Closed with Esc, its words wait for the next Reply…; they leave with the comment. */
  open: boolean;
  /** Written; in its 5 s to undo; on its way; sent. */
  phase: "edit" | "waiting" | "sending" | "done";
  /** While waiting or sending: what Rust knows it by, and when it goes. */
  ticket: number;
  until: number;
  error: string | null;
  /** Its field takes the keys once drawn: your click opened it. */
  focus: boolean;
  /** The box as it showed the comment when sent; none before. */
  sent: GithubNotice | null;
  /** GitHub's answer moved the notice on since: its box is drawn from `sent`. */
  held: boolean;
  /** When it went: a box kept for it says so a while. */
  doneAt: number;
}

/** By account, notice and comment (`stepKey`). */
const steps = new Map<string, Step>();
let redraw = (): void => undefined;
let keepOpen = (): void => undefined;
let nextTicket = Date.now();
let countdown: number | undefined;

/** As Rust checks the words (`cortex_core::suggestion::MAX_TEXT`), its time to undo (`UNDO_MS`), and says it was undone. */
const MAX_WORDS = 2000;
const UNDO_MS = 5000;
const UNDONE = "The reply was undone.";
/** A box kept for a reply that went says "Replied ✓" this long. */
const KEPT_MS = 60_000;

const MAC = /Mac/.test(navigator.userAgent);

export function setReplyHooks(rerender: () => void, pin: () => void): void {
  redraw = rerender;
  keepOpen = pin;
}

/** Another account, another notice or another comment in it never takes over a reply, nor its words. */
const stepKey = (login: string, key: string, url: string): string => `${login.toLowerCase()} ${key} ${url}`;
const fieldKey = (key: string): string => `reply:${key}`;

/**
 * GitHub's answer came, by account: the comments each shown one can reply
 * to, by notice. Once its account's answer no longer has that comment in that
 * notice (read, answered, a newer one), a reply never sent leaves with its
 * words; one sent keeps its box (`heldReplies`) until closed, or a while after
 * it went. While that account has no answer, it waits.
 */
export function keepReplies(read: ReadonlyMap<string, ReadonlyMap<string, string>>): void {
  for (const [key, step] of steps) {
    const notices = read.get(step.login.toLowerCase());
    if (notices === undefined) continue;
    step.held = notices.get(step.key) !== step.url;
    if (!step.held) continue;
    if (step.sent && step.open && (step.phase !== "done" || Date.now() - step.doneAt < KEPT_MS)) continue;
    steps.delete(key);
    dropField(fieldKey(key));
  }
}

/** The boxes of replies sent whose notice GitHub's answer moved on: drawn as they were sent. */
export function heldReplies(): GithubNotice[] {
  return [...steps.values()].flatMap((step) => (step.held && step.open && step.sent ? [step.sent] : []));
}

/** The account a kept box's reply goes as. */
export function heldBy(notice: GithubNotice): string | undefined {
  return [...steps.values()].find((step) => step.held && step.key === notice.key && step.url === notice.url)?.login;
}

/** Reply…, as `login`, for the box's buttons. */
export function replyButton(notice: GithubNotice, login: string): HTMLElement {
  return button("btn-neutral", t("reply.reply"), () => {
    const key = stepKey(login, notice.key, notice.url);
    const step = steps.get(key);
    if (step) Object.assign(step, { open: true, focus: true });
    else steps.set(key, { login, key: notice.key, url: notice.url, open: true, phase: "edit", ticket: 0, until: 0, error: null, focus: true, sent: null, held: false, doneAt: 0 });
    keepOpen();
    redraw();
  });
}

/**
 * Below the words once Reply… was clicked, as `login`: the field, the time
 * to undo, or what came of it; none before. `open` shows the comment on
 * GitHub, the box staying; `act` is the box's own Open.
 */
export function replyPanel(notice: GithubNotice, login: string, open: (url: string) => void, act: () => void): HTMLElement | null {
  const key = stepKey(login, notice.key, notice.url);
  const step = steps.get(key);
  if (!step?.open) return null;
  const label = t("reply.label", notice.by ?? "GitHub");
  // A screen reader's list of buttons names whom it answers too.
  const named = (node: HTMLElement): HTMLElement => {
    node.setAttribute("aria-label", `${node.textContent ?? ""} · ${label}`);
    return node;
  };
  // Said once to a screen reader as it changes; never each second.
  const status = (text: string): HTMLElement => {
    const line = el("p", "box-done", text);
    line.setAttribute("role", "status");
    return line;
  };
  if (step.phase === "waiting") {
    const line = status(t("reply.sent"));
    const left = el("span", "box-left", goesIn(step.until));
    left.dataset.until = String(step.until);
    left.setAttribute("aria-hidden", "true");
    line.append(named(button("btn-text box-inline", t("reply.undo"), () => void undo(key))), left);
    return line;
  }
  if (step.phase === "sending") return status(t("review.sending"));
  if (step.phase === "done") {
    const line = status(t("reply.done"));
    line.append(named(button("btn-text box-inline", t("box.open"), act)));
    return line;
  }
  const panel = el("div", "box-confirm");
  const send = button("btn-allow", t("reply.send", MAC), () => void sendReply(key, notice));
  const written = (): boolean => fieldText(fieldKey(key)).trim() !== "";
  const field = textField(
    fieldKey(key),
    {
      placeholder: placeholder(notice),
      label,
      max: MAX_WORDS,
      onInput: () => {
        send.disabled = !written();
      },
      onSubmit: () => void sendReply(key, notice),
      onEscape: () => {
        step.open = false;
        redraw();
      },
    },
    step.focus,
  );
  step.focus = false;
  send.disabled = !written();
  panel.append(field);
  if (step.error) {
    const error = el("p", "box-error", t("review.failed", fromRust(step.error)));
    error.setAttribute("role", "alert");
    panel.append(error);
  }
  const row = el("div", "box-buttons");
  row.append(el("span", "box-as", t("reply.as", step.login)), el("span", "box-gap"), named(button("btn-text", t("reply.openOnGithub"), () => open(notice.url))), named(send));
  panel.append(row);
  return panel;
}

function placeholder(notice: GithubNotice): string {
  switch (notice.reply?.on) {
    case "line":
      return notice.line ? t("reply.onLine", notice.line) : t("reply.onFile");
    case "issue":
      return t("reply.onIssue");
    default:
      return t("reply.onPull");
  }
}

const goesIn = (until: number): string => t("reply.goesIn", Math.max(1, Math.ceil((until - Date.now()) / 1000)));

/** Each reply in its time to undo says how long is left; only text changes, no redraw (a click on Undo stays whole). */
function tick(): void {
  if (countdown !== undefined) return;
  countdown = window.setInterval(() => {
    for (const node of document.querySelectorAll<HTMLElement>("[data-until]")) node.textContent = goesIn(Number(node.dataset.until));
    if (![...steps.values()].some((step) => step.phase === "waiting")) {
      window.clearInterval(countdown);
      countdown = undefined;
    }
  }, 250);
}

/** `notice`: the box as it showed the comment, kept for the reply. */
async function sendReply(key: string, notice: GithubNotice): Promise<void> {
  const step = steps.get(key);
  if (!step?.open || step.phase !== "edit") return;
  const text = fieldText(fieldKey(key));
  if (text.trim() === "") return;
  const ticket = ++nextTicket;
  Object.assign(step, { phase: "waiting", ticket, until: Date.now() + UNDO_MS, error: null, sent: notice });
  tick();
  // Then it is on its way: Undo is too late.
  window.setTimeout(() => {
    if (step.ticket !== ticket || step.phase !== "waiting") return;
    step.phase = "sending";
    redraw();
  }, UNDO_MS);
  redraw();
  try {
    await api.githubReply(step.login, step.key, step.url, text, ticket);
    if (step.ticket !== ticket) return;
    Object.assign(step, { phase: "done", doneAt: Date.now() });
    if (steps.get(key) === step) dropField(fieldKey(key));
  } catch (error) {
    // Undone, and Undo's own answer came first: back to its words already.
    if (step.ticket !== ticket) return;
    // The words stay in their field, to send again or copy; undone, without an error.
    Object.assign(step, { phase: "edit", error: String(error) === UNDONE ? null : String(error) });
  }
  step.ticket = 0;
  redraw();
}

/** Undo, in its 5 s: back to the words, with the keys (your click). Too late, what comes of it shows. */
async function undo(key: string): Promise<void> {
  const step = steps.get(key);
  if (step?.phase !== "waiting") return;
  const ticket = step.ticket;
  const undone = await api.githubReplyUndo(ticket).catch(() => false);
  if (!undone) return;
  // Whichever of the two answers came first: the send's own end may have brought the words back.
  if (step.ticket === ticket) Object.assign(step, { phase: "edit", ticket: 0 });
  // Read again: the send's end may have changed it while Undo was answered.
  if ((step.phase as Step["phase"]) === "edit") step.focus = true;
  redraw();
}
