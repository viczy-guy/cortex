/**
 * Settings → Agents: Claude Code's hooks (the reviewed installer: the exact
 * diff and a dated backup before writing), the CLIs the box starts (#86),
 * the mini reviewer, the Always rules and, coming later, your own agents.
 */

import { button, el } from "../../shared/dom";
import { diffView } from "../../shared/diff-view";
import { fromRust, t } from "../../shared/i18n";
import { type AlwaysRule, api, type HooksPreview, type HooksStatus, type RequestsView } from "../../shared/ipc";
import { alwaysScope } from "../../shared/rules";
import { badge, emptyState, errorLine, group, item, pageTitle, row, saved, section, sectionFoot, setBadge, setText, stackRow } from "../../shared/ui/kit";
import { momentMascot } from "../../shared/mascot-moments";
import { changed, S } from "../state";
import { reviewerSection, showReviewer } from "./reviewer";

type HookFlow =
  | { phase: "closed" }
  | { phase: "review"; preview: HooksPreview; removing: boolean }
  | { phase: "done"; backup: string | null }
  | { phase: "error"; message: string };

let flow: HookFlow = { phase: "closed" };
let busy = false;
/** Counts the hooks' events: a read begun before one is older than it. */
let hooksRevision = 0;
let hooksReading = false;
let drawHooks: () => void = () => undefined;
let drawRules: () => void = () => undefined;
let drawCli: (view: RequestsView | null) => void = () => undefined;
let reviewerTop: HTMLElement | null = null;

export function hooksLabel({ installed, outdated }: HooksStatus): string {
  return outdated ? t("hooks.outdated") : installed ? t("hooks.connected") : t("hooks.notConnected");
}

function closeFlow(): void {
  flow = { phase: "closed" };
  drawHooks();
}

/** The diff of installing (or removing) the hooks, for review before anything is written. */
export async function previewHooks(removing: boolean): Promise<void> {
  if (!S.hooks || busy) return;
  busy = true;
  drawHooks();
  try {
    const preview = await (removing ? api.hooksUninstallPreview() : api.hooksPreview());
    flow = { phase: "review", preview, removing };
  } catch (error) {
    flow = { phase: "error", message: String(error) };
  } finally {
    busy = false;
    drawHooks();
  }
}

async function confirmHooks(preview: HooksPreview, removing: boolean): Promise<void> {
  if (busy) return;
  busy = true;
  drawHooks();
  try {
    const result = await (removing ? api.hooksUninstall(preview.token) : api.hooksInstall(preview.token));
    flow = { phase: "done", backup: result.backup_path };
    S.hooks = await api.hooksStatus();
  } catch (error) {
    flow = { phase: "error", message: String(error) };
  } finally {
    busy = false;
    drawHooks();
    changed();
  }
}

/** The hooks' status; a failed read shows its error. `stale` says an event brought a newer one meanwhile. */
export async function loadHooksStatus(stale: () => boolean = () => false): Promise<void> {
  try {
    const value = await api.hooksStatus();
    if (stale()) return;
    S.hooks = value;
    S.hooksFailed = false;
    // The error was this read's: the status is known now.
    if (flow.phase === "error") flow = { phase: "closed" };
  } catch (error) {
    if (!stale()) {
      S.hooksFailed = true;
      flow = { phase: "error", message: String(error) };
    }
  } finally {
    drawHooks();
    changed();
  }
}

/** A hooks event: newer than any read on its way. */
export function hooksEvent(status: HooksStatus): void {
  hooksRevision++;
  S.hooks = status;
  S.hooksFailed = false;
  drawHooks();
  changed();
}

/** Settings came forward: a settings file that could not be read may be fixed by now. */
export function retryHooks(): void {
  const revision = hooksRevision;
  if (S.hooks || busy || hooksReading) return;
  hooksReading = true;
  void loadHooksStatus(() => hooksRevision !== revision).finally(() => { hooksReading = false; });
}

/** Claude Code's sign: a little pixel crab, in its color. */
function claudeGlyph(): HTMLElement {
  const box = el("span", "row-icon agent-claude-icon");
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  for (const [x, y, w, h] of [[3, 3, 3, 3], [10, 3, 3, 3], [3, 7, 10, 3], [5, 11, 2, 2], [9, 11, 2, 2]]) {
    const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    rect.setAttribute("x", String(x));
    rect.setAttribute("y", String(y));
    rect.setAttribute("width", String(w));
    rect.setAttribute("height", String(h));
    svg.append(rect);
  }
  box.append(svg);
  return box;
}

function hooksSection(): HTMLElement {
  const line = row(t("hooks.title"));
  line.root.prepend(claudeGlyph());
  const state = badge("");
  const actions = el("span", "row-actions");
  line.root.append(state, actions);
  const review = stackRow();
  review.hidden = true;
  const node = section(t("block.claude"));
  node.append(group(line.root, review));

  drawHooks = () => {
    const status = S.hooks;
    line.desc.replaceChildren();
    if (status) {
      line.desc.append(el("code", "mono", status.settings_path), t("hooks.pathNote"));
      setBadge(state, hooksLabel(status), status.installed && !status.outdated ? "ok" : "warn");
    } else {
      setBadge(state, "");
    }
    line.desc.hidden = !status;
    actions.replaceChildren();
    review.replaceChildren();
    review.hidden = flow.phase === "closed";
    if (flow.phase === "closed") {
      if (status) {
        const installed = status.installed;
        if (status.outdated) actions.append(button("btn-primary", t("hooks.updateButton"), () => void previewHooks(false)));
        actions.append(button(installed ? "" : "btn-primary", installed ? t("hooks.removeButton") : t("hooks.installButton"), () => void previewHooks(installed)));
      }
    } else if (flow.phase === "review") {
      const { preview, removing } = flow;
      const buttons = el("div", "row-actions end");
      if (preview.changes) {
        review.append(el("p", "row-desc", removing ? t("hooks.willRemove") : t("hooks.willAdd")), diffView(preview.diff));
        buttons.append(
          button("", t("common.cancel"), closeFlow),
          button(removing ? "btn-danger" : "btn-primary", removing ? t("hooks.remove") : t("hooks.install"), () => void confirmHooks(preview, removing)),
        );
      } else {
        review.append(el("p", "row-desc", t("hooks.nothing")));
        buttons.append(button("", t("common.close"), closeFlow));
      }
      review.append(buttons);
    } else {
      if (flow.phase === "error") {
        const error = errorLine();
        setText(error, fromRust(flow.message));
        review.append(error);
      } else {
        review.append(el("p", "row-title", t("hooks.done")));
        if (flow.backup) review.append(el("p", "row-desc mono", t("hooks.backup", flow.backup)));
      }
      const buttons = el("div", "row-actions end");
      buttons.append(button("", t("common.close"), closeFlow));
      review.append(buttons);
    }
    for (const node of [...actions.querySelectorAll("button"), ...review.querySelectorAll("button")]) node.disabled = busy;
  };
  drawHooks();
  return node;
}

/** "Ask from the island": each CLI, found or how to get it. */
function cliSection(): HTMLElement {
  const lines = (["claude-code", "codex"] as const).map((id) => {
    const name = id === "claude-code" ? "Claude Code" : "Codex";
    const line = row(name);
    const state = badge("");
    line.root.append(state);
    return { id, name, line, state };
  });
  const node = section(t("block.cli"));
  node.append(group(...lines.map(({ line }) => line.root)), sectionFoot(t("cli.note")));
  drawCli = (view) => {
    for (const { id, name, line, state } of lines) {
      const agent = view?.agents.find((a) => a.id === id);
      line.desc.className = agent?.path ? "row-desc mono" : "row-desc";
      setText(line.desc, agent?.path ?? (view ? t("cli.missing", name) : t("cli.looking")));
      line.desc.title = agent?.path ?? "";
      if (!view) setBadge(state, "");
      else setBadge(state, agent?.path ? t("cli.found") : t("cli.notFound"), agent?.path ? "ok" : "warn");
    }
  };
  drawCli(null);
  return node;
}

// Kept as state: the rules event of the same change can arrive after the error and redraw the list.
let rulesError: string | null = null;
/** `rulesError` is the first read's: the rules' coming clears it. */
let rulesUnread = false;
let confirmationTimer: ReturnType<typeof setTimeout> | undefined;

function clearConfirmation(): void {
  if (confirmationTimer !== undefined) clearTimeout(confirmationTimer);
  confirmationTimer = undefined;
}

async function changeRules(change: () => Promise<void>): Promise<void> {
  rulesError = null;
  try {
    await change();
    saved();
  } catch (error) {
    rulesError = String(error);
  }
  drawRules();
}

function rulesSection(): HTMLElement {
  const count = badge("", "plain");
  const removeAll = button("btn-ghost btn-danger", t("rules.removeAll"), () => {
    if (confirmationTimer !== undefined) {
      clearConfirmation();
      drawRules();
      void changeRules(() => api.rulesClear());
      return;
    }
    removeAll.textContent = t("rules.confirm", S.rules.length);
    confirmationTimer = setTimeout(() => {
      clearConfirmation();
      drawRules();
    }, 4000);
  });
  const list = group();
  // Built once: a new sleeper on every redraw would pile up.
  const empty = group(emptyState(momentMascot("empty"), t("rules.noneShort"), t("rules.emptyText")));
  const error = errorLine();
  const foot = sectionFoot(t("rules.note"));
  const node = section(t("block.rules"), count, removeAll);
  node.append(list, empty, error, foot);
  window.addEventListener("pagehide", clearConfirmation);

  drawRules = () => {
    clearConfirmation();
    removeAll.textContent = t("rules.removeAll");
    const rules: AlwaysRule[] = S.rules;
    const known = S.rulesLoad === "done";
    setBadge(count, known ? String(rules.length) : "", "plain");
    removeAll.hidden = rules.length === 0;
    list.hidden = rules.length === 0;
    empty.hidden = !known || rules.length > 0;
    // Empty, the sleeper already says where rules come from.
    foot.hidden = !empty.hidden;
    list.replaceChildren(...rules.map((rule) => item(el("div", "row-text", alwaysScope(rule)), button("", t("rules.remove"), () => void changeRules(() => api.ruleRemove(rule))))));
    setText(error, rulesError ? fromRust(rulesError) : "");
  };
  drawRules();
  return node;
}

/** The rules as Rust has them (an event, or the first read). */
export function showRules(): void {
  if (rulesUnread) rulesError = null;
  rulesUnread = false;
  drawRules();
  changed();
}

/** The first read of the rules failed: said under them. */
export function rulesFailed(message: string): void {
  rulesError = message;
  rulesUnread = true;
  drawRules();
  changed();
}

export function agentsPage(page: HTMLElement): void {
  // Agent recipes come later (#92); the maintainer wants the place seen now (#151).
  const create = row(t("create.title"), t("create.note"));
  const createButton = button("", t("create.button"), () => undefined);
  createButton.disabled = true;
  create.root.append(createButton);
  const soon = group(create.root);
  soon.classList.add("soon");
  const yours = section(t("create.section"), badge(t("create.soon"), "plain"));
  yours.append(soon);
  const reviewer = reviewerSection();
  reviewerTop = reviewer;
  page.append(pageTitle(t("nav.agents"), t("page.agents")), hooksSection(), cliSection(), reviewer, rulesSection(), yours);
}

/** The requests' view: the CLIs found, and the reviewer. */
export function showRequests(view: RequestsView): void {
  drawCli(view);
  showReviewer(view.reviewer);
}

/** The box's "Adjust…" (#86): the reviewer's section, in sight. */
export function scrollToReviewer(): void {
  reviewerTop?.scrollIntoView({ block: "start" });
}
