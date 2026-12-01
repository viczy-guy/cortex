/**
 * Settings → Skills and plugins (#227): what each agent has installed, by
 * name and what for. Only shown: Ferlo installs, removes or changes nothing,
 * and an item's settings never come this far.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import type { AgentExtensions, ExtensionsView } from "../shared/ipc";

type Who = "claude-code" | "codex";
/** Rows of a group before "Show all". */
const SHOWN = 8;

let who: Who = "claude-code";
let query = "";
/** Groups showing every row. */
const opened = new Set<string>();
let last: ExtensionsView | null = null;
/** The read failed before any answer came: said so, not "Reading…" forever. */
let unread = false;
let list: HTMLElement | null = null;
let picks: HTMLButtonElement[] = [];

/** The page's bar (who, and the search), once; the lists under it are drawn again. */
export function extensionsPage(page: HTMLElement): void {
  const bar = el("div", "ext-bar");
  picks = (["claude-code", "codex"] as const).map((id) => {
    const pick = button("mascot-choice ext-pick", id === "claude-code" ? "Claude Code" : "Codex", () => {
      who = id;
      draw();
    });
    pick.dataset.who = id;
    return pick;
  });
  const search = el("input", "ext-search");
  search.type = "search";
  search.placeholder = t("ext.search");
  search.setAttribute("aria-label", t("ext.search"));
  search.addEventListener("input", () => {
    query = search.value.trim().toLowerCase();
    draw();
  });
  bar.append(...picks, search);
  list = el("div", "ext-list");
  page.append(bar, list, el("div", "note", t("ext.only")));
  draw();
}

export function renderExtensions(view: ExtensionsView | null): void {
  last = view;
  unread = false;
  draw();
}

/** The read failed: an earlier answer stays; with none, the page says it could not read. */
export function extensionsFailed(): void {
  unread = true;
  draw();
}

function draw(): void {
  if (!list) return;
  for (const pick of picks) {
    const on = pick.dataset.who === who;
    pick.classList.toggle("selected", on);
    pick.setAttribute("aria-pressed", String(on));
  }
  list.replaceChildren(...groups());
}

function groups(): HTMLElement[] {
  const view = last;
  const name = who === "claude-code" ? "Claude Code" : "Codex";
  if (!view) return [note(unread ? t("ext.failed", name) : t("ext.reading", name))];
  const found = who === "claude-code" ? view.claude_found : view.codex_found;
  const ext: AgentExtensions | null = who === "claude-code" ? view.claude : view.codex;
  if (who === "claude-code" && !found) return [note(t("ext.missing", name))];
  if (!ext) return [note(view.claude_pending && !unread ? t("ext.reading", name) : t("ext.failed", name))];
  const out: HTMLElement[] = [];
  // The Codex not found: what its folder has is still listed, said so.
  if (!found) out.push(note(t("ext.missing", name)));
  const plugins = ext.plugins.filter((p) => matches(p.name, p.about, ...p.skills));
  const skills = ext.skills.filter((s) => matches(s.name, s.about));
  const agents = ext.agents.filter((a) => matches(a.name, a.about));
  const builtin = ext.builtin.filter((b) => matches(b));
  if (plugins.length > 0) {
    out.push(group("plugins", t("ext.plugins"), plugins.map((p) => row(p.name, [p.skills.join(", "), p.about].filter(Boolean).join(" · "), t("ext.skillsCount", p.skills.length)))));
  }
  if (skills.length > 0) out.push(group("skills", t("ext.skills"), skills.map((s) => row(s.name, s.about))));
  if (agents.length > 0) out.push(group("agents", t("ext.agents"), agents.map((a) => row(a.name, a.about))));
  if (builtin.length > 0) {
    // Its own commands: one closed row, their names once opened.
    const key = "builtin";
    const card = opened.has(key) || query ? [el("div", "ext-names", builtin.map((b) => `/${b}`).join(" · "))] : [showAll(key, t("ext.builtinNote"))];
    out.push(titled(t("ext.builtin"), builtin.length, card));
  }
  if (out.length === 0 || (out.length === 1 && !found)) out.push(note(query ? t("ext.noMatch") : t("ext.none", name)));
  return out;
}

const matches = (...texts: string[]): boolean => !query || texts.some((text) => text.toLowerCase().includes(query));

function group(key: string, title: string, rows: HTMLElement[]): HTMLElement {
  const all = opened.has(key) || query !== "";
  const shown = all ? rows : rows.slice(0, SHOWN);
  const more = rows.length - shown.length;
  return titled(title, rows.length, more > 0 ? [...shown, showAll(key, t("ext.more", more))] : shown);
}

function titled(title: string, count: number, content: HTMLElement[]): HTMLElement {
  const wrap = el("div", "group");
  const card = el("div", "card");
  card.append(...content);
  wrap.append(el("h2", undefined, `${title} (${count})`), card);
  return wrap;
}

function row(name: string, about: string, chip?: string): HTMLElement {
  const node = el("div", "rule-row ext-row");
  const text = el("div", "rule-scope");
  const head = el("div");
  head.append(el("span", "card-title", name));
  if (chip) head.append(el("span", "ext-chip", chip));
  text.append(head);
  if (about) {
    const line = el("div", "note ext-about", about);
    line.title = about;
    text.append(line);
  }
  node.append(text);
  return node;
}

function showAll(key: string, label: string): HTMLElement {
  return button("btn-neutral ext-all", label, () => {
    opened.add(key);
    draw();
  });
}

function note(text: string): HTMLElement {
  const card = el("div", "card");
  card.append(el("div", "note", text));
  return card;
}
