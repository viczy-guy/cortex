/**
 * A ready update on the island (#265): a small "↑ 0.12.1" at the end of the
 * tabs' row, not a notice (no sound, no number). With the island's own
 * conversations running, a click asks first: a restart stops them, and the
 * island's Terminal with them. "When they finish" (the default) waits for
 * the last one, and Rust then starts the update by itself. The Terminal
 * alone is not waited for: the question only says it closes.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { RequestAgent, UpdateStatus } from "../../shared/ipc";
import { waited } from "../github/reviews";
import { agentIcon, agentName } from "../notch";

/** One of the island's conversations a restart would stop. */
export interface Run {
  agent: RequestAgent;
  name: string;
  folder: string;
  started_ms: number;
}

/** The pill; waiting for `runs` conversations, it says so, and its × gives up. */
export function updatePill(status: UpdateStatus, runs: number, update: () => void, stopWaiting: () => void): HTMLElement {
  if (status.waiting) {
    const pill = el("span", "upd-pill upd-pill--wait", t("updates.waiting", runs));
    const x = button("upd-x", "×", stopWaiting);
    x.title = t("updates.stopWaiting");
    x.setAttribute("aria-label", x.title);
    pill.append(x);
    return pill;
  }
  const version = status.version ?? "";
  const pill = button("upd-pill", `↑ ${version}`, update);
  pill.title = t("updates.to", version);
  pill.setAttribute("aria-label", pill.title);
  return pill;
}

export interface QuestionActions {
  now: () => void;
  whenDone: () => void;
  notNow: () => void;
}

/** Before updating over the island's conversations: which ones stop, and the Terminal if it is open; with the Terminal alone, Update now or Not now. */
export function updateQuestion(runs: Run[], terminal: boolean, actions: QuestionActions): HTMLElement {
  const box = el("div", "box upd-ask");
  const head = el("div", "box-head");
  head.append(el("b", undefined, runs.length > 0 ? t("updates.askTitle", runs.length) : t("updates.askTerminalOnly")));
  box.append(head);
  for (const run of runs) {
    const row = el("div", "upd-run");
    row.append(
      agentIcon(run.agent),
      el("b", undefined, agentName(run.agent)),
      el("span", "upd-run-what", [run.name, run.folder, waited(new Date(run.started_ms).toISOString())].filter(Boolean).join(" · ")),
    );
    box.append(row);
  }
  box.append(el("p", "upd-note", terminal && runs.length > 0 ? `${t("updates.askTerminal")} ${t("updates.askNote")}` : t("updates.askNote")));
  const acts = el("div", "actions");
  if (runs.length > 0) acts.append(button("btn-neutral", t("updates.now"), actions.now), button("btn-allow", t("updates.whenDone", runs.length), actions.whenDone));
  else acts.append(button("btn-neutral", t("updates.notNow"), actions.notNow), button("btn-allow", t("updates.now"), actions.now));
  box.append(acts);
  return box;
}
