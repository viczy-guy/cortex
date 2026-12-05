/**
 * A conversation's helpers (#257). Each is a sticker: the mascot picked in
 * Settings, small, in a color fixed by the helper's name. They stick to
 * their agent's icon on the closed island, list under the conversation in
 * the Agents tab, and show on the card a helper asks with.
 */

import { el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import type { HelperView, SessionView } from "../../shared/ipc";
import { type Mascot, mascotSvg } from "../../shared/mascots";

/** The helper colors in `tokens.css`. None is amber or red: on the island those mean "waits for you" and "failed". */
const HUES = 6;
/** Stickers shown side by side; past them, "+N". */
export const MAX_STICKERS = 3;

/** One color per name, the same every time. */
export function helperHue(name: string): number {
  let hash = 7;
  for (const char of name) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  return hash % HUES;
}

/** A helper's sticker. With no mascot, the name's first letter. */
export function sticker(name: string, mascot: Mascot, done = false): HTMLElement {
  const node = el("span", `helper-sticker helper-c${helperHue(name)}${done ? " helper-done" : ""}`);
  node.setAttribute("aria-hidden", "true");
  node.append(mascotSvg(mascot, "helper-mascot") ?? el("span", "helper-initial", [...name][0]?.toUpperCase() ?? "?"));
  return node;
}

export const busyHelpers = (session: SessionView): HelperView[] => session.helpers.filter((helper) => helper.finished_ms === null);

/** "waiting on 2 helpers": what a conversation that stopped says while its helpers still work. */
export function waitingOn(session: SessionView): string | null {
  const left = busyHelpers(session).length;
  return session.stopped && left > 0 ? t("helpers.waiting", left) : null;
}

/** The conversations whose list is open, by key. */
const open = new Set<string>();

/**
 * Under a conversation's row in the Agents tab: "helpers", three stickers and
 * "2 working · 1 done"; a click opens the list, with what each was asked,
 * what it runs now and how long it has been at it.
 */
export function helperRows(session: SessionView, key: string, mascot: Mascot, redraw: () => void): HTMLElement {
  const block = el("div", "agent-helpers");
  const busy = busyHelpers(session).length;
  const done = session.helpers.length - busy;
  const summary = el("button", "helper-summary");
  summary.type = "button";
  const shown = el("span", "helper-stickers");
  // Those at work first, as on the closed island.
  const order = [...session.helpers].sort((a, b) => Number(a.finished_ms !== null) - Number(b.finished_ms !== null));
  for (const helper of order.slice(0, MAX_STICKERS)) shown.append(sticker(helper.name, mascot, helper.finished_ms !== null));
  if (order.length > MAX_STICKERS) shown.append(el("span", "helper-more", `+${order.length - MAX_STICKERS}`));
  const counts = [busy > 0 && t("helpers.working", busy), done > 0 && t("helpers.done", done)].filter(Boolean).join(" · ");
  const isOpen = open.has(key);
  const chevron = el("span", "helper-chevron", isOpen ? "˄" : "˅");
  chevron.setAttribute("aria-hidden", "true");
  summary.append(el("span", "helper-label", t("helpers.title")), shown, el("span", "helper-counts", counts), chevron);
  summary.setAttribute("aria-expanded", String(isOpen));
  summary.dataset.helpers = key;
  // A redraw replaces it: the keyboard keeps its place, as on the tabs.
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.dataset.helpers === key) queueMicrotask(() => summary.focus({ preventScroll: true }));
  summary.addEventListener("click", (event) => {
    event.stopPropagation();
    if (!open.delete(key)) open.add(key);
    redraw();
  });
  block.append(summary);
  if (!isOpen) return block;

  const list = el("ul", "helper-list");
  for (const helper of session.helpers) {
    const finished = helper.finished_ms !== null;
    const item = el("li", finished ? "helper-item helper-item--done" : "helper-item");
    const who = el("span", "helper-who");
    who.append(el("b", undefined, helper.name || t("helpers.unnamed")));
    if (helper.asked) who.append(` · ${helper.asked}`);
    const now = finished ? `✓ ${t("helpers.finished")}` : helper.doing ? fromRust(helper.doing) : t("state.thinking");
    // How long it has been at it, as a receipt counts it.
    // shortcut: worked out when drawn, so it moves with the next event; tick it like Atlantis's clocks if that shows.
    const took = finished ? "" : t("box.took", Math.floor(Math.max(0, Date.now() - helper.started_ms) / 60_000));
    item.append(sticker(helper.name, mascot, finished), who, el("span", "helper-age", took), el("span", "helper-now", now));
    list.append(item);
  }
  block.append(list);
  return block;
}
