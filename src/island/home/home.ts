/**
 * Home (#305): what waits for you, then what happened. Every line leads to
 * its exact place; × marks it done. View helpers only: the island says what
 * there is and what a click does.
 */

import { button, el } from "../../shared/dom";
import { language, t } from "../../shared/i18n";
import type { DayEntry } from "../../shared/ipc";
import { keepFocus } from "../history/history";
import { agentIcon, atlantisIcon, prIcon } from "../notch";
import type { Line } from "../pill/pill";
import { type Section, sectionIcon } from "../side/side";
import { midnight, today } from "./count";

/** The lines of what happened drawn at once; the rest, on a click. */
const SHOWN = 40;

type Area = DayEntry["area"];
/** What happened, of one area alone; until the island closes. */
let area: Area | null = null;
let all = false;

/** The island closed: Home starts over. */
export function homeClosed(): void {
  area = null;
  all = false;
}

/** "Good morning", and the day in one sentence, counted here. */
export function homeHead(entries: readonly DayEntry[], now: number): HTMLElement {
  const hour = new Date(now).getHours();
  const { talks, pulls, steps } = today(entries, now);
  const parts = [talks && t("home.talks", talks), pulls && t("home.pulls", pulls), steps && t("home.steps", steps)].filter((p): p is string => Boolean(p));
  const words = el("div");
  words.append(
    el("h2", undefined, t(hour < 12 ? "home.morning" : hour < 18 ? "home.afternoon" : "home.evening")),
    el("p", undefined, parts.length === 0 ? t("home.quiet") : t("home.today", parts.length === 1 ? (parts[0] ?? "") : t("reviews.and", parts.slice(0, -1).join(", "), parts.at(-1) ?? ""))),
  );
  const head = el("div", "main-head");
  head.append(words);
  return head;
}

/** A section at a glance: how many, and one thing to know. */
export interface Glance {
  id: Section;
  say: string;
  small: string;
  bad?: boolean;
}

export function glances(cards: Glance[], pick: (section: Section) => void): HTMLElement {
  const grid = el("div", "home-cards");
  for (const { id, say, small, bad } of cards) {
    const card = button(`home-card sec-${id}`, "", () => pick(id));
    const words = el("span", "home-words");
    words.append(el("b", undefined, say), el("small", bad ? "bad" : undefined, small));
    card.append(sectionIcon(id), words);
    grid.append(card);
  }
  return grid;
}

const title = (text: string, ...end: HTMLElement[]): HTMLElement => {
  const node = el("div", "main-title");
  node.append(el("span", undefined, text), ...end);
  return node;
};

/** What waits for you: each line leads to where it is answered; × (E), done. */
export function waitingRows(lines: Line[]): HTMLElement[] {
  if (lines.length === 0) return [title(t("home.waiting", 0)), el("p", "tab-none", t("peek.none"))];
  const list = el("div", "home-rows");
  for (const line of lines) {
    const row = el("div", `home-need tone-${line.tone}`);
    const go = keepFocus(button("home-go", "", line.go), `need ${line.key}`);
    go.append(...line.parts(true), el("span", "home-act", `${line.act} ›`));
    row.append(go);
    if (line.done) {
      const done = button("home-x", "×", line.done);
      done.title = `${t("needs.done")} (E)`;
      done.setAttribute("aria-label", `${t("needs.done")} · ${go.querySelector("b")?.textContent ?? ""}`);
      row.append(done);
    }
    list.append(row);
  }
  return [title(t("home.waiting", lines.length)), list];
}

export interface DayActions {
  /** Its exact place. */
  go: (entry: DayEntry) => void;
  /** Where that is: a section's name, or GitHub. */
  place: (entry: DayEntry) => string;
  seen: () => void;
  redraw: () => void;
}

const AREAS: Record<Area, "tabs.agents" | "tabs.prs" | "home.infra"> = { agents: "tabs.agents", prs: "tabs.prs", infra: "home.infra" };

/** What happened, the newest first: the dot marks what came since you last looked. */
export function happenedRows(entries: DayEntry[], seenMs: number, news: number, now: number, actions: DayActions): HTMLElement[] {
  const head = title(news > 0 ? t("home.happenedNew", news) : t("home.happened"), ...(news > 0 ? [button("btn-text home-seen", t("home.markSeen"), actions.seen)] : []));
  if (entries.length === 0) return [head, el("p", "tab-none", t("home.nothing"))];
  const views = el("div", "convs-views");
  views.setAttribute("role", "group");
  views.setAttribute("aria-label", t("home.happened"));
  for (const one of [null, "agents", "prs", "infra"] as const) {
    const pick = keepFocus(button(`convs-view${area === one ? " on" : ""}`, one ? t(AREAS[one]) : t("home.all"), () => {
      area = one;
      actions.redraw();
    }), `home ${one ?? "all"}`);
    pick.setAttribute("aria-pressed", String(area === one));
    views.append(pick);
  }
  const listed = entries.filter((entry) => area === null || entry.area === area);
  const list = el("div", "home-rows home-rows--day");
  const start = midnight(now);
  for (const entry of listed.slice(0, all ? undefined : SHOWN)) {
    const row = keepFocus(button("home-day", "", () => actions.go(entry)), `day ${entry.key}`);
    const fresh = el("span", entry.came_ms > seenMs ? "home-new" : "home-new seen");
    if (entry.came_ms > seenMs) {
      fresh.setAttribute("role", "img");
      fresh.setAttribute("aria-label", t("reviews.newTag"));
    }
    const words = el("span", "home-words");
    words.append(el("b", undefined, entry.say), el("small", undefined, entry.place));
    const sign = entry.area === "infra" ? atlantisIcon() : entry.agent ? agentIcon(entry.agent) : prIcon();
    row.append(el("time", undefined, clock(entry.at_ms, start)), fresh, sign, words, el("span", "home-act", actions.place(entry)));
    list.append(row);
  }
  if (listed.length === 0) list.append(el("p", "tab-none", t("home.nothing")));
  const more = all ? 0 : listed.length - SHOWN;
  return [head, views, list, ...(more > 0 ? [button("btn-text", t("home.more", more), () => {
    all = true;
    actions.redraw();
  })] : [])];
}

/** "14:52"; from before today, the day: "yesterday". */
const clock = (ms: number, start: number): string =>
  ms >= start ? new Intl.DateTimeFormat(language() === "pt" ? "pt-BR" : "en-GB", { hour: "2-digit", minute: "2-digit" }).format(ms) : ms >= start - 86_400_000 ? t("home.yesterday") : t("home.before");

/**
 * J and K walk the lines, E marks the one you are on as done; ↵ is its own
 * click. Only after your click gave the island the keys, and never while
 * you write.
 */
export function homeKey(event: KeyboardEvent, root: HTMLElement): boolean {
  if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return false;
  if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]")) return false;
  const key = event.key.toLowerCase();
  const rows = [...root.querySelectorAll<HTMLElement>(".home-go, .task-go, .home-day")];
  const at = rows.findIndex((row) => row === document.activeElement);
  if (key === "e") {
    const x = rows[at]?.parentElement?.querySelector<HTMLElement>(":scope > :is(.home-x, .task-circle)");
    if (!x || event.repeat) return false;
    x.click();
    return true;
  }
  if (key !== "j" && key !== "k") return false;
  const next = rows[key === "j" ? at + 1 : at < 0 ? 0 : at - 1];
  next?.focus();
  next?.scrollIntoView({ block: "nearest" });
  return next !== undefined;
}
