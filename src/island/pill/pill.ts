/**
 * The closed island: a pill that says what waits for you, one thing at a
 * time, and how many there are; under the pointer it opens a peek, the first
 * two of them and the way to all. View helpers only.
 */

import { el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { Tone } from "../notch";

/** A thing that waits, as a line: who · what · where, and where a click leads. */
export interface Line {
  key: string;
  tone: Tone;
  /** Drawn anew each time: the same line may be in the pill, in the peek and on Home (`whole`: there is room for more). */
  parts: (whole?: boolean) => HTMLElement[];
  /** What its place is for, in a word: "Review". */
  act: string;
  go: () => void;
  /** Marks it done; a card only its answer ends. */
  done?: () => void;
}

/** The pill shows the first ones, in turns; the number counts them all. */
const MAX_TURNS = 5;
/** The peek's lines. */
const MAX_PEEK = 2;

/** The line on now, by its key: a redraw goes on from it. */
let on: string | null = null;

/** The lines in turns, one on top of the other: the pill is as wide as the widest, so a turn neither moves nor resizes it. */
export function turns(lines: Line[]): HTMLElement {
  const shown = lines.slice(0, MAX_TURNS);
  const at = Math.max(0, shown.findIndex((line) => line.key === on));
  on = shown[at]?.key ?? null;
  const node = el("span", "turns");
  const stack = el("span", "turns-lines");
  const dots = el("span", "turns-dots");
  dots.setAttribute("aria-hidden", "true");
  shown.forEach((line, i) => {
    const one = el("span", `turns-line${i === at ? " on" : ""}`);
    one.dataset.key = line.key;
    one.append(...line.parts());
    stack.append(one);
    dots.append(el("i", i === at ? "on" : undefined));
  });
  node.append(stack);
  if (shown.length > 1) node.append(dots);
  return node;
}

/** The next line's turn, in the pill drawn in `root`. */
export function turn(root: HTMLElement): void {
  const lines = [...root.querySelectorAll<HTMLElement>(".turns-line")];
  if (lines.length < 2) return;
  const next = (lines.findIndex((line) => line.classList.contains("on")) + 1) % lines.length;
  on = lines[next]?.dataset.key ?? null;
  lines.forEach((line, i) => line.classList.toggle("on", i === next));
  root.querySelectorAll(".turns-dots > i").forEach((dot, i) => dot.classList.toggle("on", i === next));
}

/** How many things wait, in the most urgent one's color: the only number. */
export function waitingBadge(count: number, tone: Tone): HTMLElement {
  const node = el("span", `badge tone-${tone}`, String(count));
  node.setAttribute("role", "img");
  node.setAttribute("aria-label", t("needs.count", count));
  node.title = t("needs.count", count);
  return node;
}

/** Under the pointer: the first lines, how many more, and the way to all of it; `extra`, beside it. */
export function peek(lines: Line[], news: number, all: () => void, extra: HTMLElement[]): HTMLElement {
  const node = el("div", "peek");
  for (const line of lines.slice(0, MAX_PEEK)) node.append(row(`peek-row tone-${line.tone}`, line.parts(), "›", line.go));
  if (lines.length === 0) node.append(el("p", "peek-none", t("peek.none")));
  const more = lines.length - MAX_PEEK;
  const counts = [more > 0 ? t("peek.more", more) : "", news > 0 ? t("peek.news", news) : ""].filter(Boolean).join(" · ");
  const foot = el("div", "peek-foot");
  foot.append(row("peek-all", [el("span", undefined, counts)], `${t("peek.all")} ›`, all), ...extra);
  node.append(foot);
  return node;
}

function row(className: string, parts: HTMLElement[], end: string, act: () => void): HTMLElement {
  const node = el("button", className);
  node.type = "button";
  node.append(...parts, el("span", "peek-end", end));
  node.addEventListener("click", (event) => {
    event.stopPropagation();
    act();
  });
  return node;
}
