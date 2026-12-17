/**
 * The open island's sidebar: its sections, each with what it holds, and the
 * line that drags it wider or down to its icons. The sections are always in
 * the same order; only what is not used is left out (no GitHub, no PRs).
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type IslandTab } from "../../shared/ipc";
import { aim, layeredMascot } from "../../shared/mascot-layers";
import type { Mascot } from "../../shared/mascots";
import { keepFocus } from "../history/history";
import { atlantisIcon, prIcon, type Tone } from "../notch";
import { SIDE_MAX, SIDE_MIN, SIDE_NORMAL, sideKey, sideWidth } from "./width";

/** "notices" is Home: the name it has in the saved preferences and in What's new. */
export type Section = IslandTab | "tasks" | "jira" | "terminal" | "cleanup" | "music" | "settings";

export interface SideItem {
  id: Section;
  /** How many it holds; in color when they wait for you. */
  count?: number;
  tone?: Tone;
  /** Said in place of a count: a size. */
  say?: string;
  /** Something of it runs now: a green dot. */
  live?: boolean;
}

export interface Side {
  mascot: Element;
  /** A click on it. */
  touch: () => void;
  /** Beside the mascot, under the name: what waits and who works. */
  status: HTMLElement;
  home: SideItem;
  work: SideItem[];
  tools: SideItem[];
  /** What plays, over Settings. */
  foot: HTMLElement | null;
  shown: Section;
  width: number;
  /** At a side of the screen, only its icons: no line to drag. */
  fixed: boolean;
  pick: (section: Section) => void;
  /** The line let go: what came meanwhile is drawn. */
  dropped: () => void;
}

const SVG = "http://www.w3.org/2000/svg";
/** On the 16-point grid of the island's icons. */
const GLYPHS = {
  notices: "M2.8 7.2L8 3l5.2 4.2V13H9.6V9.8H6.4V13H2.8z",
  agents: "M4 3h8a1.5 1.5 0 0 1 1.5 1.5v5A1.5 1.5 0 0 1 12 11H8l-3 2.5V11H4a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 4 3zM5.5 7h.01M8 7h.01M10.5 7h.01",
  tasks: "M3.6 2.8h8.8a1.1 1.1 0 0 1 1.1 1.1v8.2a1.1 1.1 0 0 1-1.1 1.1H3.6a1.1 1.1 0 0 1-1.1-1.1V3.9a1.1 1.1 0 0 1 1.1-1.1zM5.2 8.2l2 2 3.6-4",
  jira: "M3.7 4h8.6a1.2 1.2 0 0 1 1.2 1.2v1.5a1.3 1.3 0 0 0 0 2.6v1.5a1.2 1.2 0 0 1-1.2 1.2H3.7a1.2 1.2 0 0 1-1.2-1.2V9.3a1.3 1.3 0 0 0 0-2.6V5.2A1.2 1.2 0 0 1 3.7 4zM9.9 4.2v1.4M9.9 7.3v1.4M9.9 10.4v1.4",
  terminal: "M3.8 3h8.4a1.3 1.3 0 0 1 1.3 1.3v7.4a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V4.3A1.3 1.3 0 0 1 3.8 3zM5 6.4l1.8 1.7L5 9.8M8.6 10h2.6",
  cleanup: "M8 2v3M8 11v3M2 8h3M11 8h3M3.8 3.8l2.1 2.1M10.1 10.1l2.1 2.1M12.2 3.8l-2.1 2.1M5.9 10.1l-2.1 2.1",
  music: "M6 11.6V3.9l6.6-1.4v7.8M6 11.6a1.8 1.8 0 1 1-3.6 0a1.8 1.8 0 1 1 3.6 0zM12.6 10.3a1.8 1.8 0 1 1-3.6 0a1.8 1.8 0 1 1 3.6 0z",
  settings: "M8 5.6a2.4 2.4 0 1 0 0 4.8a2.4 2.4 0 0 0 0-4.8zM8 1.8v1.6M8 12.6v1.6M1.8 8h1.6M12.6 8h1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1",
};

/** A section with nothing in it: the mascot asleep, small and gray, and what comes there. */
export function sectionEmpty(section: "agents" | "atlantis", mascot: Mascot): HTMLElement {
  const node = el("div", "tab-empty");
  const sleeping = layeredMascot(mascot, { w: 44, island: true, float: "always", floatPx: 1, floatS: 5.2, gray: true }, "tab-sleep");
  if (sleeping) {
    sleeping.root.classList.add("asleep");
    aim(sleeping, 0, 0.5, { turn: false, mood: false });
    node.append(sleeping.root);
  }
  node.append(el("b", undefined, t("tabs.nothing")), el("p", undefined, t(`tabs.empty.${section}`)));
  return node;
}

/** A section's icon on its color. */
export function sectionIcon(id: Section): HTMLElement {
  const tile = el("span", `side-icon sec-${id}`);
  tile.setAttribute("aria-hidden", "true");
  if (id === "prs") tile.append(prIcon());
  else if (id === "atlantis") tile.append(atlantisIcon());
  else {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 16 16");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", GLYPHS[id]);
    svg.append(path);
    tile.append(svg);
  }
  return tile;
}

/** The line being dragged: the island is not drawn again under it. */
let drag: { id: number; x: number; from: number; width: number } | null = null;
export const sideDragging = (): boolean => drag !== null;
/** Two presses this close put the width as it comes back; a redraw between them may take the line a double click would need. */
const DOUBLE_PRESS_MS = 400;
let lastPress = 0;

/** The sidebar and its line. */
export function sidebar(s: Side): HTMLElement[] {
  const nav = el("nav", "side");
  nav.setAttribute("aria-label", t("side.label"));
  const head = el("div", "side-head");
  const name = el("div", "side-name");
  name.append(el("b", undefined, "Ferlo"), s.status);
  head.append(s.mascot, name);
  // It is the same node at every draw: the click is its place's.
  head.addEventListener("click", (event) => {
    if (event.target instanceof Node && s.mascot.contains(event.target)) s.touch();
  });
  nav.append(head, item(s.home, s), group("side.work", s.work, s), group("side.tools", s.tools, s));
  nav.append(el("span", "side-space"), ...(s.foot ? [s.foot] : []), item({ id: "settings" }, s));
  const show = (width: number): void => {
    nav.style.width = `${width}px`;
    nav.classList.toggle("side--compact", width === SIDE_MIN);
  };
  show(s.fixed ? SIDE_MIN : s.width);
  return s.fixed ? [nav] : [nav, line(s, show)];
}

function group(name: "side.work" | "side.tools", items: SideItem[], s: Side): HTMLElement {
  const node = el("div", "side-group");
  node.hidden = items.length === 0;
  node.append(el("span", "side-title", t(name)), ...items.map((one) => item(one, s)));
  return node;
}

function item(one: SideItem, s: Side): HTMLElement {
  const name = t(`tabs.${one.id}`);
  const node = keepFocus(button(`side-item sec-${one.id}`, "", () => s.pick(one.id)), `side ${one.id}`);
  node.dataset.section = one.id;
  if (s.shown === one.id) node.setAttribute("aria-current", "page");
  node.append(sectionIcon(one.id), el("span", "side-label", name));
  if (one.live) {
    const dot = el("span", "side-live");
    dot.title = t("side.live");
    node.append(dot);
  } else if (one.count) node.append(el("span", `badge tone-${one.tone ?? "gray"}`, String(one.count)));
  else if (one.say) node.append(el("span", "badge tone-gray", one.say));
  // Its icon alone still says its name and its number.
  node.title = one.count || one.say ? `${name} · ${one.count || one.say}` : name;
  node.setAttribute("aria-label", one.live ? `${name} · ${t("side.live")}` : node.title);
  return node;
}

function line(s: Side, show: (width: number) => void): HTMLElement {
  const node = keepFocus(el("div", "side-line"), "side line");
  node.tabIndex = 0;
  node.title = t("side.lineHint");
  node.setAttribute("role", "separator");
  node.setAttribute("aria-orientation", "vertical");
  node.setAttribute("aria-label", t("side.line"));
  node.setAttribute("aria-valuemin", String(SIDE_MIN));
  node.setAttribute("aria-valuemax", String(SIDE_MAX));
  node.setAttribute("aria-valuenow", String(s.width));
  const set = (width: number): void => {
    show(width);
    node.setAttribute("aria-valuenow", String(width));
  };
  const keep = (width: number): void => {
    set(width);
    void api.islandSetSide(width).catch(() => { /* As it was at the next launch. */ });
  };
  node.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    // Not a drag of the island along its edge.
    event.stopPropagation();
    event.preventDefault();
    node.focus({ preventScroll: true });
    const now = performance.now();
    if (now - lastPress < DOUBLE_PRESS_MS) {
      lastPress = 0;
      keep(SIDE_NORMAL);
      return;
    }
    lastPress = now;
    node.setPointerCapture(event.pointerId);
    if (!node.hasPointerCapture(event.pointerId)) return;
    drag = { id: event.pointerId, x: event.clientX, from: s.width, width: s.width };
    node.classList.add("on");
  });
  node.addEventListener("pointermove", (event) => {
    if (!drag || event.pointerId !== drag.id) return;
    drag.width = sideWidth(drag.from + event.clientX - drag.x, drag.width);
    set(drag.width);
  });
  const drop = (event: PointerEvent): void => {
    if (!drag || event.pointerId !== drag.id) return;
    const { from, width } = drag;
    drag = null;
    node.classList.remove("on");
    if (width !== from) keep(width);
    s.dropped();
  };
  node.addEventListener("pointerup", drop);
  node.addEventListener("pointercancel", drop);
  node.addEventListener("lostpointercapture", drop);
  node.addEventListener("keydown", (event) => {
    const width = sideKey(event.key, s.width);
    if (width === null) return;
    event.preventDefault();
    keep(width);
  });
  return node;
}
