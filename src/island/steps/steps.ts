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
 * in to on its Settings page: the island cannot change GitHub's settings.
 */

import { diffView } from "../../shared/diff-view";
import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import type { GithubStatus, HooksPreview, UpdateStatus } from "../../shared/ipc";
import { type Mascot, mascotName } from "../../shared/mascots";
import { errorNote } from "../notch";

/** Where the Claude Code step is. */
export type Onboarding =
  | { phase: "closed" }
  | { phase: "review"; preview: HooksPreview }
  | { phase: "done"; backupPath: string | null }
  | { phase: "error"; message: string };

export interface Steps {
  mascot: Mascot;
  /** `null` until Rust answers. */
  hooks: boolean | null;
  claude: Onboarding;
  updates: UpdateStatus | null;
  updatesError: string | null;
  github: GithubStatus | null;
}

export interface StepsActions {
  review: () => void;
  install: (token: string) => void;
  cancel: () => void;
  answer: (enabled: boolean) => void;
  settings: (at: "look" | "github") => void;
  later: () => void;
}

/** The updates step only where the app updates itself, once its status is known. */
const asksUpdates = (updates: UpdateStatus | null): updates is UpdateStatus => updates !== null && updates.state !== "unsupported";

/** The steps done, of how many. */
export function stepsDone(s: Steps): [done: number, of: number] {
  const updates = asksUpdates(s.updates);
  const done = 1 + Number(s.hooks === true) + Number(updates && s.updates?.enabled !== null) + Number(s.github?.state === "ok");
  return [done, updates ? 4 : 3];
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
    const footer = el("div", "actions");
    const review = claude.preview.changes ? [el("div", "note", t("hooks.willAddTo", claude.preview.settings_path)), diffView(claude.preview.diff)] : [el("div", "note", t("hooks.already"))];
    if (claude.preview.changes) footer.append(button("btn-neutral", t("common.cancel"), actions.cancel), button("btn-allow", t("hooks.install"), () => actions.install(claude.preview.token)));
    else footer.append(button("btn-neutral", t("common.close"), actions.cancel));
    row(false, "Claude Code", t("steps.claudeNote")).append(more(...review, footer));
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
  else row(false, "GitHub", t("steps.githubNote"), link(t("steps.signIn"), () => actions.settings("github")));

  if (done === of) box.append(el("p", "steps-done", t("steps.allDone")));
  return box;
}
