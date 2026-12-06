/**
 * First steps (#264): a new install's box in the Notices tab, which the
 * island opens by itself once. A row per step: the mascot (always done: one
 * is picked from the start), Claude Code, the updates question (opt-in,
 * ADR 0004) and GitHub. "Later" closes it; what is left stays on
 * Settings → Overview.
 *
 * Claude Code: the exact change to the settings file is reviewed in place,
 * and nothing is written until the user clicks Install on a diff they can
 * read; the write itself is done (and re-checked) by Rust. GitHub is signed
 * in to from Settings → Overview, whose step turns it on: the island cannot
 * change GitHub's settings.
 */

import { diffView } from "../../shared/diff-view";
import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { mascotName } from "../../shared/mascots";
import { errorNote } from "../notch";
import { asksUpdates, type Steps, stepsDone } from "./count";

export interface StepsActions {
  review: () => void;
  install: (token: string) => void;
  cancel: () => void;
  answer: (enabled: boolean) => void;
  settings: (at: "look" | "overview") => void;
  later: () => void;
}

export function stepsBox(s: Steps, actions: StepsActions): HTMLElement {
  const [done, of] = stepsDone(s);
  const box = el("div", "box steps");
  const head = el("div", "box-head");
  head.append(el("b", undefined, t("steps.title")), el("span", "box-where", t("steps.count", done, of)));
  if (done < of) head.append(button("btn-text steps-later", t("steps.later"), actions.later));
  box.append(head);

  const row = (ok: boolean, name: string, note: string, ...acts: HTMLElement[]): HTMLElement => {
    const node = el("div", ok ? "step done" : "step");
    const check = el("span", "step-check", "✓");
    check.setAttribute("aria-hidden", "true");
    const buttons = el("span", "step-acts");
    buttons.append(...acts);
    node.append(check, el("b", undefined, name), el("span", "step-note", note), buttons);
    box.append(node);
    return node;
  };
  const link = (text: string, act: () => void): HTMLButtonElement => button("btn-text step-link", text, act);
  /** Under its row: the change to review, a backup's path, an error. */
  const more = (...nodes: HTMLElement[]): HTMLElement => {
    const node = el("div", "step-more");
    node.append(...nodes);
    return node;
  };

  row(true, t("steps.mascot"), t("steps.mascotNote", mascotName(s.mascot)), link(t("overview.change"), () => actions.settings("look")));

  const claude = s.claude;
  if (s.hooks === true) {
    const node = row(true, "Claude Code", t("hooks.installed"));
    if (claude.phase === "done" && claude.backupPath) node.append(more(el("div", "note note-dim", t("hooks.backup", claude.backupPath))));
  } else if (claude.phase === "review") {
    // Only a preview with changes comes here: one with none means the hooks are there already.
    const footer = el("div", "actions");
    footer.append(button("btn-neutral", t("common.cancel"), actions.cancel), button("btn-allow", t("hooks.install"), () => actions.install(claude.preview.token)));
    row(false, "Claude Code", t("steps.claudeNote")).append(more(el("div", "note", t("hooks.willAddTo", claude.preview.settings_path)), diffView(claude.preview.diff), footer));
  } else {
    const node = row(false, "Claude Code", t("steps.claudeNote"), link(t("steps.review"), actions.review));
    if (claude.phase === "error") node.append(more(errorNote(fromRust(claude.message))));
  }

  if (asksUpdates(s.updates)) {
    const enabled = s.updates.enabled;
    if (enabled === null) {
      const node = row(false, t("steps.updates"), t("steps.updatesAsk"), button("btn-neutral", t("common.no"), () => actions.answer(false)), button("btn-allow", t("common.yes"), () => actions.answer(true)));
      if (s.updatesError) node.append(more(errorNote(fromRust(s.updatesError))));
    } else row(true, t("steps.updates"), enabled ? t("steps.updatesOn") : t("steps.updatesOff"));
  }

  if (s.github?.state === "ok") row(true, "GitHub", t("steps.githubDone"));
  else row(false, "GitHub", t("steps.githubNote"), link(t("steps.signIn"), () => actions.settings("overview")));

  if (done === of) box.append(el("p", "steps-done", t("steps.allDone")));
  return box;
}
