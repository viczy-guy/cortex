/**
 * The open island's tabs (#255): always the same ones, in the user's order;
 * only the tab of what is not used is left out (no GitHub, no PRs; no
 * Atlantis, no Atlantis; no box, no Conversations). Each counts what it
 * holds, in the color of its most urgent; an empty one is dimmed, and opens
 * on the mascot asleep. A tab holds its own drag: the others make room, the
 * order is saved, and the island stays where it is.
 */

import { el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { ISLAND_TABS, type IslandTab } from "../../shared/ipc";
import { aim, layeredMascot } from "../../shared/mascot-layers";
import type { Mascot } from "../../shared/mascots";
import { atlantisIcon, prIcon, type Tone } from "../notch";

export interface TabInfo {
  count: number;
  /** The color of its most urgent. */
  tone: Tone;
}

/** The tab shown, and whether its list is open: with nothing new, the island shows its tabs alone. */
export interface TabView {
  tab: IslandTab;
  list: boolean;
}

/** How long the tab picked last is the one the island opens on. */
export const PICKED_MS = 10 * 60_000;

/**
 * Where the island opens: on Notices when a phrase was on screen (its notice
 * is lit there, with its buttons); else on the first tab with red, then with
 * amber; else on the tab picked in the last ten minutes; else on Notices.
 * The order only places the tabs: the most urgent still wins. A tab with
 * nothing opens closed: nothing new, the island shows its tabs alone.
 */
export function openingView(
  order: readonly IslandTab[],
  info: ReadonlyMap<IslandTab, TabInfo>,
  phrase: boolean,
  picked: { tab: IslandTab; at: number } | null,
  now: number,
): TabView {
  const list = (info.get("notices")?.count ?? 0) > 0;
  if (phrase) return { tab: "notices", list };
  for (const tone of ["red", "amber"] as const) {
    const hot = order.find((tab) => info.get(tab)?.tone === tone);
    if (hot) return { tab: hot, list: true };
  }
  if (picked && now - picked.at < PICKED_MS && order.includes(picked.tab)) return { tab: picked.tab, list: (info.get(picked.tab)?.count ?? 0) > 0 };
  return { tab: "notices", list };
}

export interface Strip {
  /** The tabs there, in the user's order. */
  order: readonly IslandTab[];
  info: ReadonlyMap<IslandTab, TabInfo>;
  view: TabView;
  /** At a side of the screen: each tab its icon and its number. */
  narrow: boolean;
  pick: (tab: IslandTab) => void;
  /** Dragged into a new order: the tabs there (`placed` puts them among the others). */
  moved: (order: IslandTab[]) => void;
  /** A drag began: the island stays open under it. */
  held: () => void;
  /** It ended: what came meanwhile is drawn. */
  dropped: () => void;
}

/** The tab panel, and each tab's id, which names it (ARIA tabs). */
export const TAB_PANEL = "tab-panel";
export const tabId = (tab: IslandTab): string => `tab-${tab}`;

/** The tab the arrows moved to: focused again once the strip is drawn anew. */
let keyed: IslandTab | null = null;
/** A tab being dragged: the island is not drawn again under it. */
let drag: { tab: HTMLElement; x: number; y: number; left: number; top: number; id: number; on: boolean } | null = null;
/** The click that ends a drag picks nothing. */
let dragged = false;

export const tabDragging = (): boolean => drag?.on === true;

const SVG = "http://www.w3.org/2000/svg";
/** Bell, prompt and balloon, on the 16-point grid of the island's icons. */
const GLYPHS: Partial<Record<IslandTab, string>> = {
  notices: "M8 2.5A3.5 3.5 0 0 0 4.5 6v2.6L3 11h10l-1.5-2.4V6A3.5 3.5 0 0 0 8 2.5zM6.5 12.6a1.5 1.5 0 0 0 3 0",
  agents: "M2.5 3.5h11v9h-11zM5 6.5l2 1.5-2 1.5M8.5 10h2.5",
  chats: "M3 3.5h10a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H7l-3 2.5v-2.5H3a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z",
};

function tabIcon(tab: IslandTab): SVGSVGElement {
  if (tab === "prs") return prIcon();
  if (tab === "atlantis") return atlantisIcon();
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "tab-icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", GLYPHS[tab] ?? "");
  svg.append(path);
  return svg;
}

const tabIds = (strip: HTMLElement): IslandTab[] =>
  [...strip.querySelectorAll<HTMLElement>(".tab")].map((node) => node.dataset.tab as IslandTab);

/** The tab an arrow (or Home, End) goes to from `from`, in the strip drawn; `null` for another key. */
export function keyedTab(strip: HTMLElement, from: IslandTab, key: string): IslandTab | null {
  const ids = tabIds(strip);
  const at = ids.indexOf(from);
  // From a tab not drawn, → goes to the first and ← to the last.
  const to = { ArrowRight: at + 1, ArrowLeft: at < 0 ? -1 : at - 1, Home: 0, End: ids.length - 1 }[key];
  if (to === undefined || ids.length === 0) return null;
  return ids[(to + ids.length) % ids.length] ?? null;
}

export function tabStrip(s: Strip): HTMLElement {
  // A tab focused keeps the focus through a redraw (any agent event); one the arrows reached takes it.
  const focused = document.activeElement instanceof HTMLElement && document.activeElement.matches(".tabs .tab") ? document.activeElement.dataset.tab : undefined;
  const refocus = keyed ?? focused;
  const strip = el("div", s.narrow ? "tabs tabs--narrow" : "tabs");
  strip.setAttribute("role", "tablist");
  strip.setAttribute("aria-label", t("tabs.label"));
  for (const tab of s.order) {
    const { count, tone } = s.info.get(tab) ?? { count: 0, tone: "gray" };
    const name = t(`tabs.${tab}`);
    const node = el("button", count > 0 ? "tab" : "tab tab--dim");
    node.type = "button";
    node.dataset.tab = tab;
    node.id = tabId(tab);
    node.setAttribute("role", "tab");
    node.setAttribute("aria-selected", String(s.view.list && s.view.tab === tab));
    if (s.view.list && s.view.tab === tab) node.setAttribute("aria-controls", TAB_PANEL);
    node.tabIndex = s.view.tab === tab ? 0 : -1;
    if (s.narrow) {
      node.title = count > 0 ? `${name} · ${count}` : name;
      node.setAttribute("aria-label", node.title);
      node.append(tabIcon(tab));
    } else {
      node.append(el("span", undefined, name));
    }
    if (count > 0) node.append(el("span", `tab-n tone-${tone}`, String(count)));
    node.addEventListener("click", (event) => {
      // A click on a tab is not a click on the island: it clears no color.
      event.stopPropagation();
      if (dragged) return;
      s.pick(tab);
    });
    if (refocus === tab) queueMicrotask(() => node.focus());
    strip.append(node);
  }
  keyed = null;
  strip.addEventListener("keydown", (event) => {
    const tab = keyedTab(strip, s.view.tab, event.key);
    if (!tab) return;
    event.preventDefault();
    keyed = tab;
    s.pick(tab);
  });
  dragTabs(strip, s);
  return strip;
}

/** Past this, in points, a press on a tab is a drag. */
const DRAG_POINTS = 5;

function dragTabs(strip: HTMLElement, s: Strip): void {
  const calm = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const drop = (event: PointerEvent): void => {
    const d = drag;
    if (!d || event.pointerId !== d.id) return;
    drag = null;
    if (!d.on) return;
    d.tab.classList.remove("tab--drag");
    d.tab.style.translate = "";
    // The click that comes with the release picks nothing.
    window.setTimeout(() => {
      dragged = false;
    });
    const ids = tabIds(strip);
    if (ids.join() !== s.order.join()) s.moved(ids);
    s.dropped();
  };
  strip.addEventListener("pointerdown", (event) => {
    // A second pointer while one drags: its release must still end the drag.
    if (drag?.on) return;
    const tab = event.target instanceof Element ? event.target.closest<HTMLElement>(".tab") : null;
    dragged = false;
    if (!tab || event.button !== 0) return;
    drag = { tab, x: event.clientX, y: event.clientY, left: tab.offsetLeft, top: tab.offsetTop, id: event.pointerId, on: false };
  });
  strip.addEventListener("pointermove", (event) => {
    const d = drag;
    if (!d || event.pointerId !== d.id) return;
    // Released where the strip did not see it: the press is over.
    if ((event.buttons & 1) === 0) {
      drop(event);
      return;
    }
    if (!strip.contains(d.tab)) {
      // Drawn anew between the press and the drag (an agent's event): the same tab, in this strip.
      const same = d.on ? null : strip.querySelector<HTMLElement>(`.tab[data-tab="${d.tab.dataset.tab ?? ""}"]`);
      if (!same) {
        drag = null;
        return;
      }
      Object.assign(d, { tab: same, left: same.offsetLeft, top: same.offsetTop });
    }
    if (!d.on) {
      if (Math.hypot(event.clientX - d.x, event.clientY - d.y) < DRAG_POINTS) return;
      try {
        strip.setPointerCapture(event.pointerId);
      } catch {
        // Checked below.
      }
      // Without the capture the release could come elsewhere, and the island, held for the drag, would never be drawn again.
      if (!strip.hasPointerCapture(event.pointerId)) {
        drag = null;
        return;
      }
      d.on = dragged = true;
      d.tab.classList.add("tab--drag");
      s.held();
    }
    // Where the pointer is, in the strip's coordinates: the tabs' offsets count from it (tabs.css).
    const box = strip.getBoundingClientRect();
    const x = event.clientX - box.left - strip.clientLeft;
    const y = event.clientY - box.top - strip.clientTop;
    const tabs = [...strip.querySelectorAll<HTMLElement>(".tab")];
    const over = tabs.find((k) => k !== d.tab && x >= k.offsetLeft && x < k.offsetLeft + k.offsetWidth && y >= k.offsetTop && y < k.offsetTop + k.offsetHeight);
    if (over) {
      const forward = tabs.indexOf(over) > tabs.indexOf(d.tab);
      const middle = over.offsetLeft + over.offsetWidth / 2;
      // Only past the other tab's middle: tabs of different widths never swap back and forth.
      if (over.offsetTop !== d.tab.offsetTop || (forward ? x > middle : x < middle)) {
        const was = new Map(tabs.map((k) => [k, [k.offsetLeft, k.offsetTop] as const]));
        strip.insertBefore(d.tab, forward ? over.nextSibling : over);
        if (!calm()) {
          for (const k of tabs) {
            const [left, top] = was.get(k) ?? [k.offsetLeft, k.offsetTop];
            if (k === d.tab || (left === k.offsetLeft && top === k.offsetTop)) continue;
            // From where it was to its new place: it slides, the others make room.
            k.style.transition = "none";
            k.style.translate = `${left - k.offsetLeft}px ${top - k.offsetTop}px`;
            void k.offsetWidth;
            k.style.transition = "";
            k.style.translate = "";
          }
        }
      }
    }
    d.tab.style.translate = `${d.left + event.clientX - d.x - d.tab.offsetLeft}px ${d.top + event.clientY - d.y - d.tab.offsetTop}px`;
  });
  strip.addEventListener("pointerup", drop);
  strip.addEventListener("pointercancel", drop);
  strip.addEventListener("lostpointercapture", drop);
}

/**
 * The whole order once the tabs there were dragged into `shown`: they take
 * the places they had among the others, so a tab not there keeps its own.
 */
export function placed(order: readonly IslandTab[], shown: readonly IslandTab[]): IslandTab[] {
  const next = [...shown];
  return order.map((tab) => (shown.includes(tab) ? (next.shift() ?? tab) : tab));
}

/** The user's order with every tab in it once: a tab it misses goes at the end. */
export function fullOrder(saved: readonly IslandTab[]): IslandTab[] {
  const order = saved.filter((tab, i) => ISLAND_TABS.includes(tab) && saved.indexOf(tab) === i);
  for (const tab of ISLAND_TABS) if (!order.includes(tab)) order.push(tab);
  return order;
}

/** An empty tab: the mascot asleep, small and gray, and what comes there. */
export function tabEmpty(tab: IslandTab, mascot: Mascot): HTMLElement {
  const node = el("div", "tab-empty");
  const sleeping = layeredMascot(mascot, { w: 44, island: true, float: "always", floatPx: 1, floatS: 5.2, gray: true }, "tab-sleep");
  if (sleeping) {
    sleeping.root.classList.add("asleep");
    aim(sleeping, 0, 0.5, { turn: false, mood: false });
    node.append(sleeping.root);
  }
  node.append(el("b", undefined, t("tabs.nothing")), el("p", undefined, t(`tabs.empty.${tab}`)));
  return node;
}
