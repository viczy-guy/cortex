/** Settings' window (#151, #244): a sidebar with the cards and the search, and the page picked. The same pages are in the island (#311). */

import { listen } from "@tauri-apps/api/event";

import { el } from "../shared/dom";
import { type Language, setLanguage, t } from "../shared/i18n";
import { api, SETTINGS_AT_EVENT, SETTINGS_PAGES, type SettingsPage } from "../shared/ipc";
import { badge, fold, icon, searchField, setBadge } from "../shared/ui/kit";
import { lookAgain, momentMascot } from "../shared/mascot-moments";
import { cameForward, loadSettings } from "./load";
import { drawOverview } from "./pages/overview";
import { focusSuggestion, writeCrash, writeProblem } from "./pages/suggestion";
import { CARD_ICONS, cardOf, cardPage, cardShown, CARDS, type CardId, partsOf, toPart } from "./parts";
import { onChange, S, setGo } from "./state";

// The language first: every text below is drawn in it (#154).
const shownLanguage: Language = (await api.islandPrefs().catch(() => null))?.language ?? "en";
setLanguage(shownLanguage);
document.title = t("nav.title");
// macOS draws the window's buttons over the sidebar (#244): room for them, and a place to drag the window by.
const mac = /Mac OS X/.test(navigator.userAgent);
document.body.classList.toggle("mac", mac);

// ---- The sidebar: the brand, the search and the cards (#151, #244) ---------
const side = document.getElementById("settings-side")!;
const root = document.getElementById("settings")!;
const brand = el("div", "brand");
const brandWords = el("div");
const brandState = el("small");
brandWords.append(el("b", undefined, "Ferlo"), brandState);
brand.append(momentMascot("brand"), brandWords);
const nav = el("nav", "nav");
nav.setAttribute("aria-label", t("nav.label"));
const search = searchField(t("nav.search"), (value) => filter(value));
const top = el("div", "side-top");
top.setAttribute("data-tauri-drag-region", "");
side.append(top, brand, search.box, nav);
// The page's top edge drags the window too, where macOS has no title bar.
const mainTop = el("div", "main-top");
mainTop.setAttribute("data-tauri-drag-region", "");
document.body.append(mainTop);

interface Page {
  page: HTMLElement;
  item: HTMLButtonElement;
  count: HTMLElement;
  /** Its name and the words that find it, folded. */
  words: string;
}
const pages = new Map<CardId, Page>();
let shownPage: CardId = "overview";

function addPage(id: CardId): void {
  const page = cardPage(id);
  page.hidden = true;
  const item = el("button", "nav-item");
  item.type = "button";
  item.dataset.page = id;
  const tile = el("span", "tile");
  tile.append(icon(CARD_ICONS[id]));
  const count = badge("", "warn");
  count.classList.add("count");
  item.append(tile, el("span", undefined, t(`card.${id}`)), count);
  item.addEventListener("click", () => show(id));
  nav.append(item);
  root.append(page);
  pages.set(id, { page, item, count, words: fold([t(`card.${id}`), ...partsOf(id).flatMap((part) => [t(`nav.${part}`), t(`nav.words.${part}`)])].join(" ")) });
}

function show(id: CardId): void {
  cardShown(id);
  shownPage = id;
  for (const [key, { page, item }] of pages) {
    page.hidden = key !== id;
    if (key === id) item.setAttribute("aria-current", "page");
    else item.removeAttribute("aria-current");
  }
  root.scrollTop = 0;
  // The page's mascots aim from where they are now.
  lookAgain();
}
function go(part: SettingsPage): void {
  const card = cardOf(part);
  // Opened from another page: the search must not hide where it went.
  if (pages.get(card)!.item.hidden) {
    search.input.value = "";
    filter("");
  }
  show(card);
  pages.get(card)!.item.focus();
  if (partsOf(card)[0] !== part) toPart(pages.get(card)!.page, part);
}
setGo(go);

/** Only the cards whose words have every word searched. */
function filter(value: string): void {
  const terms = fold(value).split(/\s+/).filter(Boolean);
  for (const { item, words } of pages.values()) item.hidden = !terms.every((term) => words.includes(term));
}
// Enter opens the first page found.
search.input.addEventListener("keydown", (event) => {
  if (event.key !== "Enter") return;
  const first = [...pages].find(([, { item }]) => !item.hidden);
  if (first) {
    show(first[0]);
    first[1].item.focus();
  }
});

nav.addEventListener("keydown", (event) => {
  if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
  const ids = [...pages].filter(([, { item }]) => !item.hidden).map(([id]) => id);
  // From the focused item: Tab moves the focus without opening its page.
  const from = ids.findIndex((id) => pages.get(id)!.item === event.target);
  const next = from < 0 ? undefined : ids[from + (event.key === "ArrowUp" ? -1 : 1)];
  if (!next) return;
  event.preventDefault();
  show(next);
  pages.get(next)!.item.focus();
});

for (const card of CARDS) addPage(card);

/** The brand's line (the version, up to date or not) and each page's steps left. */
function drawSide(): void {
  const updates = S.updates;
  brandState.className = updates?.state === "idle" ? "ok" : updates?.state === "ready" ? "warn" : "";
  brandState.textContent = !S.version ? "" : updates?.state === "idle" ? t("side.upToDate", S.version) : `v${S.version}`;
  setBadge(pages.get("agents")!.count, S.hooks && !S.hooks.installed ? "1" : "", "warn");
  setBadge(pages.get("github")!.count, S.github && S.github.state !== "ok" ? "1" : "", "warn");
  // The updates question, unanswered (#264): its switch is on General.
  setBadge(pages.get("general")!.count, updates && updates.state !== "unsupported" && updates.enabled === null ? "1" : "", "warn");
}
onChange(drawSide);
onChange(drawOverview);

// Opened again in another language: back on the page it was on.
const returning = window.location.hash.slice(1) as CardId;
show(pages.has(returning) ? returning : "overview");

/**
 * Where it was asked to open: a part (the island's first steps, What's new's
 * "See where it is", the menu bar's suggestion), or a problem written as a
 * suggestion, for you to read and send.
 */
function openAt(place: string | null): void {
  if (place === "problem" || place === "crash") {
    go("suggestion");
    (place === "problem" ? writeProblem() : writeCrash()).catch(() => { /* An empty suggestion, then. */ });
  } else if ((SETTINGS_PAGES as readonly (string | null)[]).includes(place)) {
    go(place as SettingsPage);
    if (place === "suggestion") focusSuggestion();
  }
}
const at = new URLSearchParams(window.location.search).get("at");
openAt(at);
// Opened again (another language), it goes back to the page it was on, not here.
if (at) history.replaceState(null, "", window.location.pathname + window.location.hash);

void listen<string>(SETTINGS_AT_EVENT, ({ payload }) => openAt(payload));
window.addEventListener("focus", cameForward);
void loadSettings((language) => {
  if (language === shownLanguage) return false;
  // Another language: drawn again from the top, on the page it was on.
  window.location.hash = shownPage;
  window.location.reload();
  return true;
});
