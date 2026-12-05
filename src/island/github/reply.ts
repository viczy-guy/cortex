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
import { api, type GithubNotice, type ReplyTurn } from "../../shared/ipc";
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
  /** While waiting or sending: what Rust knows it by, when it goes, and whether Rust holds it (Undo). */
  ticket: number;
  until: number;
  undoable: boolean;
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

/** As Rust checks the words (`cortex_core::suggestion::MAX_TEXT`), its time to undo (`UNDO_MS`, until Rust tells), and says it was undone. */
const MAX_WORDS = 2000;
const UNDO_MS = 5000;
const UNDONE = "The reply was undone.";
/** A box kept for a reply that went says "Replied ✓" this long. */
const KEPT_MS = 60_000;

const MAC = /Mac/.test(navigator.userAgent);

/** Said to a screen reader as a reply moves on, once: never each second, never again on a redraw. */
const heard = el("p", "heard-only");
heard.setAttribute("aria-live", "polite");
document.body.append(heard);
const say = (text: string): void => {
  heard.textContent = text;
};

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

/**
 * Rust holds a reply (Undo is open until `until_ms`), or it is past its
 * time (Undo is too late): only Rust's word moves a box on, never its
 * countdown.
 */
export function replyTurn(told: ReplyTurn): void {
  const step = [...steps.values()].find((s) => s.ticket === told.ticket && s.phase === "waiting");
  if (!step) return;
  if (told.phase === "held") {
    Object.assign(step, { undoable: true, until: told.until_ms });
    // Offered even if the island cannot be drawn now (a word being composed in another field).
    for (const node of document.querySelectorAll<HTMLButtonElement>(`[data-ticket="${told.ticket}"]`)) node.disabled = false;
    say(`${t("reply.sent")}${t("reply.undo")} · ${goesIn(step.until)}`);
  } else {
    Object.assign(step, { phase: "sending", undoable: false });
    say(t("review.sending"));
  }
  redraw();
}

/** Its box went (Open, Clear all, a click on the island), as `login`: a reply in its 5 s still goes; a box kept for it goes, with its words. */
export function letGo(login: string, notice: GithubNotice): void {
  const key = stepKey(login, notice.key, notice.url);
  const step = steps.get(key);
  if (!step) return;
  step.open = false;
  if (step.held) {
    steps.delete(key);
    dropField(fieldKey(key));
  }
}

/** The boxes of replies sent whose notice GitHub's answer moved on, drawn as they were sent, with the account each goes as. */
export function heldReplies(): { login: string; notice: GithubNotice }[] {
  const now = Date.now();
  return [...steps.values()].flatMap((step) =>
    step.held && step.open && step.sent && (step.phase !== "done" || now - step.doneAt < KEPT_MS) ? [{ login: step.login, notice: step.sent }] : [],
  );
}

/** Reply…, as `login`, for the box's buttons. */
export function replyButton(notice: GithubNotice, login: string): HTMLElement {
  return button("btn-neutral", t("reply.reply"), () => {
    const key = stepKey(login, notice.key, notice.url);
    const step = steps.get(key);
    if (step) Object.assign(step, { open: true, focus: true });
    else steps.set(key, { login, key: notice.key, url: notice.url, open: true, phase: "edit", ticket: 0, until: 0, undoable: false, error: null, focus: true, sent: null, held: false, doneAt: 0 });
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
  // What it says is heard once, as it changes (`say`): never on a redraw.
  const status = (text: string): HTMLElement => el("p", "box-done", text);
  if (step.phase === "waiting") {
    const line = status(t("reply.sent"));
    const undoButton = button("btn-text box-inline", t("reply.undo"), () => undo(key));
    // Offered once Rust holds it (`replyTurn`): an undo before then would find nothing.
    undoButton.dataset.ticket = String(step.ticket);
    undoButton.disabled = !step.undoable;
    line.append(named(undoButton));
    if (step.undoable) {
      const left = el("span", "box-left", goesIn(step.until));
      left.dataset.until = String(step.until);
      left.setAttribute("aria-hidden", "true");
      line.append(left);
      tick();
    }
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
        // A box kept for it goes, and its words with it.
        if (step.held) {
          steps.delete(key);
          dropField(fieldKey(key));
        }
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

/** The seconds Rust gives it, while there are any. */
const goesIn = (until: number): string => {
  const seconds = Math.ceil((until - Date.now()) / 1000);
  return seconds > 0 ? t("reply.goesIn", seconds) : "";
};

/** Each reply in its time to undo says how long is left; only text changes, no redraw (a click on Undo stays whole). */
function tick(): void {
  if (countdown !== undefined) return;
  countdown = window.setInterval(() => {
    const left = document.querySelectorAll<HTMLElement>("[data-until]");
    for (const node of left) node.textContent = goesIn(Number(node.dataset.until));
    // None in sight (folded, or gone on): drawing one starts it again.
    if (left.length === 0) {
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
  Object.assign(step, { phase: "waiting", ticket, until: Date.now() + UNDO_MS, undoable: false, error: null, sent: notice });
  redraw();
  try {
    await api.githubReply(step.login, step.key, step.url, text, ticket);
    Object.assign(step, { phase: "done", doneAt: Date.now() });
    say(`${t("reply.done")}${t("box.open")}`);
    if (steps.get(key) === step) dropField(fieldKey(key));
    // A box kept for it says "Replied ✓" a while, even with no redraw meanwhile.
    window.setTimeout(redraw, KEPT_MS);
  } catch (error) {
    // The words stay in their field, to send again or copy. Undone: without
    // an error, and with the keys, which Undo's click asked for.
    const undone = String(error) === UNDONE;
    Object.assign(step, { phase: "edit", error: undone ? null : String(error), focus: undone });
    if (!undone) say(t("review.failed", fromRust(String(error))));
  }
  Object.assign(step, { ticket: 0, undoable: false });
  redraw();
  // That draw only: a later opening of the island never takes the keys (ADR 0006).
  step.focus = false;
}

/** Undo, while Rust holds it: the reply never goes, and its own answer brings the words back. Too late, it says what came of it. */
function undo(key: string): void {
  const step = steps.get(key);
  if (step?.phase === "waiting" && step.undoable) void api.githubReplyUndo(step.ticket).catch(() => false);
}
