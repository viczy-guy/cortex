/**
 * Settings → General → Skills and plugins (#227): what each agent has installed, by
 * name and what for. Only shown: Ferlo installs, removes or changes nothing,
 * and an item's settings never come this far.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { type AgentExtensions, api, type ExtensionsView } from "../../shared/ipc";
import { badge, emptyState, fold, group, pageTitle, row, searchField, section, sectionFoot, segmented, setText } from "../../shared/ui/kit";
import { momentMascot } from "../../shared/mascot-moments";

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
let empty: HTMLElement | null = null;
let emptyTitle: HTMLElement | null = null;
let emptyText: HTMLElement | null = null;

/** Claude Code's list not come yet: asked again when the agents' view changes. */
export let extensionsWaiting = true;
let asked = 0;

/** Read when shown (Claude Code asked again if it has not answered), and once its answer is on the way, when it comes. */
export async function loadExtensions(ask = false): Promise<void> {
  // Several may be on the way (the page shown, the agents' event): only the
  // last one asked is drawn, never an older answer over a newer one.
  const turn = ++asked;
  try {
    const view = await api.agentsExtensions(ask);
    if (turn !== asked) return;
    extensionsWaiting = view.claude_found && view.claude === null && view.claude_pending;
    last = view;
    unread = false;
  } catch {
    // The agents' event does not ask again; the page says it could not read.
    if (turn !== asked) return;
    extensionsWaiting = false;
    unread = true;
  }
  draw();
}

/** The page's bar (who, and the search), once; the lists under it are drawn again. */
export function skillsPart(page: HTMLElement): void {
  query = "";
  const picks = segmented<Who>(t("ext.who"), [["claude-code", "Claude Code"], ["codex", "Codex"]], (id) => {
    who = id;
    draw();
  });
  picks.set(who);
  const search = searchField(t("ext.search"), (value) => {
    query = fold(value.trim());
    draw();
  });
  const bar = el("div", "ext-bar");
  bar.append(picks.el, search.box);
  list = el("div", "ext-list");
  // One sleeper for every empty list, built once.
  emptyTitle = el("b");
  emptyText = el("p");
  const state = emptyState(momentMascot("empty"), "", "");
  state.querySelector("b")!.replaceWith(emptyTitle);
  state.querySelector("p")!.replaceWith(emptyText);
  empty = group(state);
  page.append(pageTitle(t("nav.skills"), t("page.skills")), bar, list, empty, sectionFoot(t("ext.only")));
  draw();
}

function draw(): void {
  if (!list || !empty || !emptyTitle || !emptyText) return;
  const [groups, none] = content();
  list.replaceChildren(...groups);
  empty.hidden = none === null;
  if (none) {
    emptyTitle.textContent = none[0];
    setText(emptyText, none[1]);
  }
}

/** The groups, and what to say when there is nothing to list (title, text). */
function content(): [HTMLElement[], [string, string] | null] {
  const view = last;
  const name = who === "claude-code" ? "Claude Code" : "Codex";
  if (!view) return [[note(unread ? t("ext.failed", name) : t("ext.reading", name))], null];
  const found = who === "claude-code" ? view.claude_found : view.codex_found;
  const ext: AgentExtensions | null = who === "claude-code" ? view.claude : view.codex;
  if (who === "claude-code" && !found) return [[], [t("ext.missing", name), ""]];
  if (!ext) return [[note(view.claude_pending && !unread ? t("ext.reading", name) : t("ext.failed", name))], null];
  const out: HTMLElement[] = [];
  // The Codex not found: what its folder has is still listed, said so.
  if (!found) out.push(note(t("ext.missing", name)));
  const plugins = ext.plugins.filter((p) => matches(p.name, p.about, ...p.skills));
  const skills = ext.skills.filter((s) => matches(s.name, s.about));
  const agents = ext.agents.filter((a) => matches(a.name, a.about));
  const builtin = ext.builtin.filter((b) => matches(b));
  if (plugins.length > 0) {
    out.push(titled("plugins", t("ext.plugins"), plugins.map((p) => line(p.name, [p.skills.join(", "), p.about].filter(Boolean).join(" · "), t("ext.skillsCount", p.skills.length)))));
  }
  if (skills.length > 0) out.push(titled("skills", t("ext.skills"), skills.map((s) => line(s.name, s.about))));
  if (agents.length > 0) out.push(titled("agents", t("ext.agents"), agents.map((a) => line(a.name, a.about))));
  if (builtin.length > 0) {
    // Its own commands: one closed row, their names once opened.
    const key = "builtin";
    const shown = opened.has(key) || query !== "";
    const names = el("div", "row-stack ext-names", builtin.map((b) => `/${b}`).join(" · "));
    const node = section(t("ext.builtin"), badge(String(builtin.length), "plain"));
    node.append(group(shown ? names : showAll(key, t("ext.builtinNote"))));
    out.push(node);
  }
  if (out.length === 0 || (out.length === 1 && !found)) return [out, query ? [t("ext.noMatch"), t("ext.noMatchText")] : [t("ext.none", name), ""]];
  return [out, null];
}

const matches = (...texts: string[]): boolean => !query || texts.some((text) => fold(text).includes(query));

/** A group under its name and count; past `SHOWN` rows, "Show N more". */
function titled(key: string, title: string, rows: HTMLElement[]): HTMLElement {
  const all = opened.has(key) || query !== "";
  const shown = all ? rows : rows.slice(0, SHOWN);
  const more = rows.length - shown.length;
  const node = section(title, badge(String(rows.length), "plain"));
  node.append(group(...shown, ...(more > 0 ? [showAll(key, t("ext.more", more))] : [])));
  return node;
}

function line(name: string, about: string, chip?: string): HTMLElement {
  const item = row(name, about);
  item.desc.classList.add("ext-about");
  item.desc.title = about;
  if (chip) item.root.append(badge(chip, "plain"));
  return item.root;
}

function showAll(key: string, label: string): HTMLElement {
  const node = el("div", "row ext-more");
  node.append(button("btn-ghost", label, () => {
    opened.add(key);
    draw();
  }));
  return node;
}

function note(text: string): HTMLElement {
  return el("p", "section-foot", text);
}
