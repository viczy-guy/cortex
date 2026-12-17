/**
 * Settings inside the island (#311): how things are on a line, a search that
 * leads to the very setting, and a card per subject. The pages are the same
 * as its window's (`src/settings/parts.ts`), built when the section first
 * opens. Unlike the other sections, it is one node kept across the island's
 * draws: what you are typing, picking or scrolling there is never cut short.
 */

import { button, el } from "../../shared/dom";
import { type Language, language, setLanguage, t } from "../../shared/i18n";
import { api, type SettingsPage } from "../../shared/ipc";
import { dropMascots, lookAgain } from "../../shared/mascot-moments";
import { icon, searchField } from "../../shared/ui/kit";
import { find, type Line } from "../../settings/find";
import { cameForward, drawAll, loadSettings } from "../../settings/load";
import { focusSuggestion, writeCrash } from "../../settings/pages/suggestion";
import { CARD_ICONS, cardOf, cardPage, CARDS, cardShown, type CardId, partsOf, toPart } from "../../settings/parts";
import { forget, onChange, S, setAside, setGo } from "../../settings/state";

/** The island's own cards: how things are is already the line on top. */
const ISLAND_CARDS = CARDS.filter((card): card is Exclude<CardId, "overview"> => card !== "overview");
/** Lines a search shows, at most. */
const MOST = 12;
/** As the `found` animation lasts in settings.css. */
const FOUND_MS = 1800;

interface Hooks {
  /** The island opens on this section. */
  open: () => void;
  /** The island folds, for a question of the system to be seen; what it gives back opens it here again. */
  aside: () => () => void;
}
let hooks: Hooks = { open: () => undefined, aside: () => () => undefined };
export const setSettingsHooks = (with_: Hooks): void => {
  hooks = with_;
  setAside(with_.aside);
};

interface Built {
  host: HTMLElement;
  above: HTMLElement;
  list: HTMLElement;
  status: HTMLElement;
  search: HTMLInputElement;
  cards: HTMLElement;
  found: HTMLElement;
  page: HTMLElement;
  back: HTMLButtonElement;
  pages: Map<CardId, HTMLElement>;
  language: Language;
}
let built: Built | null = null;
/** The page open; `null` is the list. */
let shown: CardId | null = null;
/** Where it was scrolled to: taken off the island, a node forgets it. */
let top = 0;
/** Left alone this long, it opens on its cards again: as long as the island opens on the section picked. */
const KEPT_MS = 10 * 60_000;
let touched = 0;

function build(): Built {
  if (built) {
    forget();
    dropMascots(built.host);
  }
  const host = el("div", "main main--settings");
  const above = el("div", "set-above");

  // The list.
  const list = el("div", "set-list");
  const head = el("div", "main-head");
  const words = el("div");
  words.append(el("h2", undefined, t("tabs.settings")), el("p", undefined, t("set.about")));
  const failed = el("p", "set-failed");
  failed.setAttribute("role", "alert");
  const inWindow = button("btn-neutral set-window", t("set.window"), () => {
    api.openSettings(shown ? partsOf(shown)[0] : undefined).then(() => { failed.textContent = ""; }, () => { failed.textContent = t("set.notOpen"); });
  });
  head.append(words, inWindow);
  const status = el("div", "set-status");
  const { box, input } = searchField(t("nav.search"), draw);
  const field = el("div", "kit");
  field.append(box);
  const found = el("div", "set-found");
  found.setAttribute("role", "status");
  const cards = el("div", "set-cards");
  cards.append(...ISLAND_CARDS.map((id) => {
    const card = button("set-card", "", () => open(id));
    card.dataset.card = id;
    const name = el("b", undefined, t(`card.${id}`));
    if (id === "reviewer") name.append(el("span", "set-tag", t("ask.reviewer.experimental")));
    const text = el("span", "set-words");
    text.append(name, el("small", undefined, t(`card.${id}.about`)));
    card.append(tile(id), text);
    return card;
  }));
  list.append(head, failed, status, field, found, cards);
  // Enter opens the first line found; Esc empties the field, then lets the keys go.
  input.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    if (event.key === "Enter") found.querySelector("button")?.click();
    else if (event.key === "Escape" && input.value !== "") {
      event.preventDefault();
      input.value = "";
      draw();
    } else if (event.key === "Escape") input.blur();
  });

  // The pages, each kept once built.
  const page = el("div", "kit set-page");
  const back = button("btn-ghost set-back", `‹ ${t("tabs.settings")}`, () => void settingsEscape());
  page.append(back);
  const pages = new Map<CardId, HTMLElement>(ISLAND_CARDS.map((id) => [id, cardPage(id)]));
  page.append(...pages.values());
  // Esc in one of their fields lets the keys go: the next one goes back to the list.
  page.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !event.isComposing && event.target instanceof HTMLElement && event.target.matches("input, textarea, select")) event.target.blur();
  });

  host.append(above, list, page);
  host.addEventListener("scroll", () => { top = host.scrollTop; }, { passive: true });
  // On the way down: a button keeps its click to itself.
  for (const type of ["click", "keydown"] as const) host.addEventListener(type, () => { touched = Date.now(); }, { capture: true });
  host.addEventListener("click", (event) => { picking = isPalette(event.target); }, { capture: true });
  host.addEventListener("change", (event) => { if (isPalette(event.target)) picking = false; });
  built = { host, above, list, status, search: input, cards, found, page, back, pages, language: language() };
  onChange(drawStatus);
  setGo(go);
  draw();
  drawStatus();
  return built;
}

function tile(id: CardId): HTMLElement {
  const node = el("span", "side-icon");
  node.dataset.card = id;
  node.append(icon(CARD_ICONS[id]));
  return node;
}

/** The list or the page open, and what the search found. */
function draw(): void {
  if (!built) return;
  const { host, list, page, pages, cards, found, search } = built;
  // The section's own coming in is over: a page shown does not play it again.
  host.classList.remove("main--enter");
  list.hidden = shown !== null;
  page.hidden = shown === null;
  for (const [id, one] of pages) one.hidden = id !== shown;
  const query = search.value.trim();
  cards.hidden = query !== "";
  if (query === "") {
    found.replaceChildren();
    return;
  }
  const hits = find(lines(), query, MOST);
  found.replaceChildren(...hits.map((hit) => {
    const row = button("set-hit", "", () => {
      open(hit.card, hit.part);
      light(hit.node);
    });
    row.append(tile(hit.card), el("b", undefined, hit.title), el("small", undefined, hit.place), el("span", "set-go", "›"));
    return row;
  }));
  if (hits.length === 0) {
    const none = el("p", "set-none");
    none.append(el("b", undefined, t("set.none")), ` ${t("set.noneText")}`);
    found.append(none);
  }
}

interface Setting extends Line {
  node: HTMLElement;
  card: CardId;
  part: SettingsPage;
  place: string;
}

/** Every setting in sight on its page: the parts, their sections and their rows. Lists of yours (rules, accounts, plugins) are not settings. */
function lines(): Setting[] {
  const all: Setting[] = [];
  for (const [card, page] of built!.pages) {
    for (const part of page.querySelectorAll<HTMLElement>("[data-part]")) {
      const id = part.dataset.part as SettingsPage;
      const [cardName, name] = [t(`card.${card}`), t(`nav.${id}`)];
      const place = cardName === name ? name : `${cardName} › ${name}`;
      const words = `${cardName} ${name} ${t(`nav.words.${id}`)}`;
      all.push({ node: part, card, part: id, place: cardName === name && card !== "overview" ? t(`card.${card as (typeof ISLAND_CARDS)[number]}.about`) : cardName, title: name, about: words, around: "" });
      const seen = new Set([name]);
      for (const title of part.querySelectorAll<HTMLElement>(".section-head h2, .row-title")) {
        const gone = title.closest("[hidden]");
        if (title.closest(".item, .ext-list, .won") || (gone && gone !== page && page.contains(gone))) continue;
        // Its own words, without the "?" beside them.
        const text = title.firstChild?.textContent?.trim() ?? "";
        const section = title.closest<HTMLElement>(".section");
        const node = title.matches("h2") ? section : title.closest<HTMLElement>(".row, .row-stack");
        if (!text || !node || seen.has(text)) continue;
        seen.add(text);
        all.push({ node, card, part: id, place, title: text, about: node.querySelector(".row-desc, .section-foot")?.textContent ?? "", around: `${words} ${section?.querySelector("h2")?.textContent ?? ""}` });
      }
    }
  }
  return all;
}

/** The very line a search led to: in the middle, lit for a moment. */
function light(node: HTMLElement): void {
  node.scrollIntoView({ block: node.offsetHeight > 300 ? "start" : "center" });
  node.classList.add("found");
  window.setTimeout(() => node.classList.remove("found"), FOUND_MS);
}

function open(card: CardId, part?: SettingsPage): void {
  const { host, back, pages } = built!;
  shown = card;
  cardShown(card);
  draw();
  host.scrollTop = 0;
  if (part && partsOf(card)[0] !== part) toPart(pages.get(card)!, part);
  back.focus({ preventScroll: true });
  lookAgain();
}

/** The cards: from the sidebar, or back from a page, whose card takes the keys. */
export function settingsList(): void {
  if (!built) return;
  const from = shown;
  shown = null;
  built.search.value = "";
  draw();
  built.host.scrollTop = 0;
  if (from) built.cards.querySelector<HTMLElement>(`[data-card="${from}"]`)?.focus({ preventScroll: true });
}

function go(part: SettingsPage): void {
  if (part === "overview") settingsList();
  else open(cardOf(part), part);
}

/** How things are: what is missing is in amber, and each leads to its page. */
function drawStatus(): void {
  if (!built) return;
  const all: HTMLElement[] = [];
  const say = (tone: "ok" | "warn" | "off", text: string, part: SettingsPage): void => {
    all.push(button(`set-state set-state--${tone}`, text, () => go(part)));
  };
  const { hooks: claude, github, updates, version } = S;
  if (claude) say(claude.installed && !claude.outdated ? "ok" : "warn", t(!claude.installed ? "set.claudeOff" : claude.outdated ? "set.claudeOld" : "set.claudeOn"), "agents");
  if (github) {
    if (!github.enabled) say("off", t("set.githubOff"), "github");
    else if (github.state === "ok" || github.state === "checking") say("ok", t("set.githubOn"), "github");
    else say("warn", github.state === "signed_out" ? t("set.githubIn") : `GitHub: ${t("tile.failed")}`, "github");
  }
  if (version) {
    if (updates?.state === "ready") say("warn", t("set.updateReady", updates.version ?? ""), "general");
    else say(updates?.state === "idle" ? "ok" : "off", updates?.state === "idle" ? t("side.upToDate", version) : `v${version}`, "general");
  }
  built.status.replaceChildren(...all);
}

/** The section's node, the same one each time; `above`, what goes over it. */
export function settingsNode(above: HTMLElement[]): HTMLElement {
  if (!built) {
    build();
    void loadSettings((now) => {
      if (built?.language === now) return false;
      // Another language: every word drawn anew, on the page it was on.
      setLanguage(now);
      const inSight = built?.host.isConnected;
      build();
      drawAll();
      if (inSight) hooks.open();
      return true;
    });
  }
  built!.above.replaceChildren(...above);
  built!.above.hidden = above.length === 0;
  return built!.host;
}

/** In the island again: where it was left, with what may have changed meanwhile. */
export function settingsShown(): void {
  if (!built) return;
  if (Date.now() - touched > KEPT_MS) settingsList();
  else built.host.scrollTop = top;
  if (shown) cardShown(shown);
  cameForward();
  lookAgain();
}

/** Esc: a page goes back to the cards, a search goes. */
export function settingsEscape(): boolean {
  if (!built || (shown === null && built.search.value === "")) return false;
  settingsList();
  return true;
}

const isPalette = (target: EventTarget | null): boolean => target instanceof HTMLInputElement && target.type === "color";
/** A color's palette is open: it takes the window's focus, and it is not a click elsewhere. */
let picking = false;
export const settingsPicking = (): boolean => picking;
// Closed without a pick, nothing tells but the focus back: a moment later, its "more colors" window may take it again.
window.addEventListener("focus", () => void window.setTimeout(() => {
  if (document.hasFocus()) picking = false;
}, 500));

/** The island opens here, on a part; "crash": with how Ferlo stopped, written for you to read and send. */
export async function settingsAt(place: SettingsPage | "crash"): Promise<void> {
  settingsNode([]);
  hooks.open();
  go(place === "crash" ? "suggestion" : place);
  if (place === "suggestion") focusSuggestion();
  if (place === "crash") await writeCrash();
}
