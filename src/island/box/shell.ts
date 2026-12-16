/**
 * The Terminal's section (#305): your shell, or an agent going on with a
 * conversation in it (#262). It starts on your click alone (ADR 0006, 13)
 * and runs while the island is closed or on another section; the sidebar's
 * green dot says so. Its size is the section's: the island's grip grows it.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { TerminalResume } from "../../shared/ipc";
import { agentName } from "../notch";
import { blurTerminal, endTerminal, startTerminal, terminalDrawn, terminalError, terminalFocused, terminalHost, terminalResuming, terminalState } from "./terminal";

let hooks: { redraw: () => void; open: () => void; talk: (resume: TerminalResume) => void } = {
  redraw: () => { /* Set by the island. */ },
  open: () => { /* Set by the island. */ },
  talk: () => { /* Set by the island. */ },
};
/** `open`: the island on this section; `talk`: the conversation's own history. */
export function setShellHooks(on: typeof hooks): void {
  hooks = on;
}

export const shellLive = (): boolean => ["starting", "on"].includes(terminalState());

/** The keys go to the shell once drawn: its section was just opened, or it had them when the island redrew. */
let wantKeys = false;

/** The section opened by a click: a shell running takes the keys. */
export function shellOpened(): void {
  wantKeys = true;
}

/** A click on the terminal's own icon or button: the click that starts your shell, unless one runs. */
export function openShell(): void {
  if (!shellLive()) startTerminal(hooks.redraw);
  hooks.open();
}

/** "Continue" in a conversation's history (#262): the agent goes on with it there. `false` while a shell runs: ending it is yours to say. */
export function continueInTerminal(resume: TerminalResume): boolean {
  if (shellLive()) return false;
  startTerminal(hooks.redraw, resume);
  hooks.open();
  return true;
}

export function shellItems(): HTMLElement[] {
  wantKeys ||= terminalFocused();
  const now = terminalState();
  const resumed = now === "off" || now === "failed" ? null : terminalResuming();
  const words = el("div");
  words.append(
    el("h2", undefined, t("tabs.terminal")),
    el("p", undefined, now === "ended" ? t("ask.term.ended") : resumed ? t("ask.term.resumed", agentName(resumed.agent === "claude" ? "claude-code" : "codex")) : t("ask.term.what")),
  );
  const head = el("div", "main-head");
  head.append(words);
  const start = (): void => {
    wantKeys = true;
    startTerminal(hooks.redraw);
    hooks.redraw();
  };
  if (now === "off" || now === "failed") {
    return [
      head,
      ...(now === "failed" ? [el("div", "ask-error", failure(terminalError()))] : []),
      el("p", "tab-none", t("ask.term.hint")),
      button("btn-allow term-open", t("ask.term.open"), start),
    ];
  }
  head.append(now === "ended"
    ? button("btn-neutral", t("ask.term.again"), start)
    : button("btn-neutral", t("ask.term.end"), () => {
      endTerminal();
      hooks.redraw();
    }));
  return [head, ...(resumed ? [button("main-back", `‹ ${t("ask.term.talk")}`, () => hooks.talk(resumed))] : []), terminalHost()];
}

/** Once the island drew; the keys go after a redraw's own (`keepFocus`), so the sidebar's line clicked does not keep them. */
export function shellDrawn(shown: boolean): void {
  const keys = wantKeys && shellLive();
  wantKeys = false;
  if (!shown) blurTerminal();
  else queueMicrotask(() => terminalDrawn(keys));
}

/** Why the terminal did not start, in words. */
function failure(code: string): string {
  switch (code) {
    case "closing":
      return t("ask.err.closing");
    case "gone":
      return t("ask.term.gone");
    case "no-folder":
      return t("ask.term.noFolder");
    case "no-agent":
      return t("ask.term.noAgent");
    default:
      return t("ask.term.failed");
  }
}
