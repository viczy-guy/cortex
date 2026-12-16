import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";

import { el } from "../shared/dom";
import { fromRust, type Language, setLanguage, t } from "../shared/i18n";
import {
  type AlwaysRule, api, GITHUB_EVENT, type GithubStatus, githubShown, HOOKS_EVENT, type HooksStatus, ISLAND_PREFS_EVENT, ISLAND_SCREENS_EVENT,
  type IslandPrefs, REQUESTS_EVENT, type RequestsView, RULES_EVENT, SETTINGS_AT_EVENT, SETTINGS_PAGES, UPDATES_EVENT, type UpdateStatus,
} from "../shared/ipc";
import { badge, fold, icon, searchField, setBadge } from "../shared/ui/kit";
import { lookAgain, momentMascot } from "../shared/mascot-moments";
import { aboutPage, drawAbout, versionFailed } from "./pages/about";
import { agentsPage, hooksEvent, loadHooksStatus, retryHooks, rulesFailed, scrollToReviewer, showRequests, showRules } from "./pages/agents";
import { drawGeneral, generalPage } from "./pages/general";
import { drawGithub, githubEvent, githubPage } from "./pages/github";
import { drawIsland, islandPage, refreshScreens } from "./pages/island";
import { drawLook, lookPage } from "./pages/look";
import { drawNotices, noticesPage } from "./pages/notices";
import { drawOverview, overviewPage } from "./pages/overview";
import { extensionsWaiting, loadExtensions, skillsPage } from "./pages/skills";
import { draftSuggestion, focusSuggestion } from "./pages/suggestion";
import { changed, go, onChange, type PageId, S, setGo } from "./state";

// The language first: every text below is drawn in it (#154).
const shownLanguage: Language = (await api.islandPrefs().catch(() => null))?.language ?? "en";
setLanguage(shownLanguage);
document.title = t("nav.title");
// macOS draws the window's buttons over the sidebar (#244): room for them, and a place to drag the window by.
const mac = /Mac OS X/.test(navigator.userAgent);
document.body.classList.toggle("mac", mac);

/** Stroked 16 × 16 outlines, one path each. */
const ICONS: Record<PageId, string> = {
  overview: "M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM9 9h5v5H9z",
  agents: "M1.5 2.5h13v11h-13zM4.5 6.5l2 1.5-2 1.5M8.5 10h3",
  skills: "M2.5 4.5h3a1.5 1.5 0 0 1 3 0h3v3a1.5 1.5 0 0 1 0 3v3h-3a1.5 1.5 0 0 0-3 0h-3v-3a1.5 1.5 0 0 0 0-3z",
  island: "M2 3h12v1.5a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3zM6.5 5.3v.1M9.5 5.3v.1M3 12h10",
  look: "M8 1.8c2.6 3 4.2 5.2 4.2 7.4a4.2 4.2 0 0 1-8.4 0c0-2.2 1.6-4.4 4.2-7.4zM6.2 9.6a1.9 1.9 0 0 0 1.6 1.7",
  notices: "M4 11V7.5a4 4 0 0 1 8 0V11l1.2 1.5H2.8zM6.6 14a1.5 1.5 0 0 0 2.8 0",
  github: "M3 3.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M3 12.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M10 12.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M4.5 5v6M11.5 11V7a2 2 0 0 0-2-2H8m1.5-1.8L7.7 5l1.8 1.8",
  general: "M5.8 8a2.2 2.2 0 1 0 4.4 0a2.2 2.2 0 1 0-4.4 0M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M3.6 12.4L5 11M11 5l1.4-1.4",
  about: "M1.7 8a6.3 6.3 0 1 0 12.6 0a6.3 6.3 0 1 0-12.6 0M8 7.2v4M8 4.8v.1",
};

// ---- The sidebar: the brand, the search and the pages (#151, #244) ---------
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
const pages = new Map<PageId, Page>();
let shownPage: PageId = "overview";

function addPage(id: PageId, build: (page: HTMLElement) => void): void {
  const page = el("section", "page");
  page.hidden = true;
  const item = el("button", "nav-item");
  item.type = "button";
  item.dataset.page = id;
  const tile = el("span", "tile");
  tile.append(icon(ICONS[id]));
  const count = badge("", "warn");
  count.classList.add("count");
  item.append(tile, el("span", undefined, t(`nav.${id}`)), count);
  item.addEventListener("click", () => show(id));
  nav.append(item);
  root.append(page);
  pages.set(id, { page, item, count, words: fold(`${t(`nav.${id}`)} ${t(`nav.words.${id}`)}`) });
  build(page);
}

const navGroup = (name: string): void => {
  nav.append(el("div", "nav-group", name));
};

function show(id: PageId): void {
  if (id === "skills") void loadExtensions(true);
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
setGo((id) => {
  // Opened from another page: the search must not hide where it went.
  if (pages.get(id)!.item.hidden) {
    search.input.value = "";
    filter("");
  }
  show(id);
  pages.get(id)!.item.focus();
});

/** Only the pages whose name or words have every word searched; a group's name goes when it has none. */
function filter(value: string): void {
  const terms = fold(value).split(/\s+/).filter(Boolean);
  for (const { item, words } of pages.values()) item.hidden = !terms.every((term) => words.includes(term));
  for (const label of nav.querySelectorAll<HTMLElement>(".nav-group, .nav-separator")) {
    let next = label.nextElementSibling;
    let any = false;
    while (next?.classList.contains("nav-item")) {
      if (!(next as HTMLElement).hidden) any = true;
      next = next.nextElementSibling;
    }
    label.hidden = !any;
  }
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

addPage("overview", overviewPage);
navGroup(t("nav.group.agents"));
addPage("agents", agentsPage);
addPage("skills", skillsPage);
navGroup(t("nav.group.island"));
addPage("island", islandPage);
addPage("look", lookPage);
addPage("notices", noticesPage);
navGroup(t("nav.group.connections"));
addPage("github", githubPage);
nav.append(el("div", "nav-separator"));
addPage("general", generalPage);
addPage("about", aboutPage);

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

/** Everything the island's preferences draw. */
function drawPrefs(): void {
  drawLook();
  drawIsland();
  drawNotices();
  drawGeneral();
  changed();
}

// Opened again in another language: back on the page it was on.
const returning = window.location.hash.slice(1) as PageId;
show(pages.has(returning) ? returning : "overview");

/** The box's "Adjust…" (#86): the mini reviewer's section, in sight, again once the sections above it grew with their data. */
let reviewerOwed = false;
function showReviewer(): void {
  show("agents");
  reviewerOwed = true;
  requestAnimationFrame(scrollToReviewer);
}
/** The menu bar's "Send a suggestion…" (#250): About, the cursor in the box. */
function showSuggestion(): void {
  if (pages.get("about")!.item.hidden) {
    search.input.value = "";
    filter("");
  }
  show("about");
  focusSuggestion();
}
/** The update screen's "Report the problem" (#265): the suggestion, "Something doesn't work", with the failed install written. */
function showProblem(): void {
  showSuggestion();
  api.updatesFailure().then((failure) => {
    if (failure) draftSuggestion("broken", t("suggest.updateFailed", failure.from, failure.to, fromRust(failure.message)));
  }).catch(() => { /* An empty suggestion, then. */ });
}
/** Home's "Ferlo stopped by itself" (#305): the same, with when and where, for you to read and send. */
function showCrash(): void {
  showSuggestion();
  api.crashLast().then((crash) => {
    if (!crash) return;
    // Not written over what you typed: it is told again at the next launch.
    if (draftSuggestion("broken", t("suggest.crashed", new Date(crash.at_ms).toLocaleString(), crash.version, crash.place))) return api.crashSeen();
  }).catch(() => { /* An empty suggestion, then. */ });
}
const at = new URLSearchParams(window.location.search).get("at");
function isPage(place: string | null): place is PageId {
  return (SETTINGS_PAGES as readonly (string | null)[]).includes(place);
}
if (at === "reviewer") showReviewer();
if (at === "suggestion") showSuggestion();
if (at === "problem") showProblem();
if (at === "crash") showCrash();
// A page: the island's first steps (#264), GitHub's "Sign in ›" and the mascot's "Change"; What's new's "See where it is" (#265).
if (isPage(at)) go(at);
// Opened again (another language), it goes back to the page it was on, not here.
if (at) history.replaceState(null, "", window.location.pathname + window.location.hash);

async function start(): Promise<void> {
  // Subscribe before loading; an event received during a load is fresher.
  await listen<RequestsView>(REQUESTS_EVENT, ({ payload }) => {
    showRequests(payload);
    // Claude Code's answer may have just come: its list with it. Not on
    // every tick of a running request: the Codex's files are read each time.
    if (extensionsWaiting) void loadExtensions();
  });
  void loadExtensions();
  void api.requestsView().then((view) => {
    showRequests(view);
    if (reviewerOwed) {
      reviewerOwed = false;
      requestAnimationFrame(scrollToReviewer);
    }
  }).catch(() => { /* The sections say they are looking. */ });
  let githubChanged = false;
  await listen<GithubStatus>(GITHUB_EVENT, (event) => {
    githubChanged = true;
    // A rebuild takes the keyboard focus off its buttons: only for a change.
    const same = githubShown(S.github) === githubShown(event.payload);
    S.github = event.payload;
    S.githubError = null;
    githubEvent(!same);
    if (!same) changed();
  });
  let updatesChanged = false;
  await listen<UpdateStatus>(UPDATES_EVENT, (event) => {
    updatesChanged = true;
    S.updates = event.payload;
    S.updatesError = null;
    drawGeneral();
    changed();
  });
  let islandChanged = false;
  await listen<IslandPrefs>(ISLAND_PREFS_EVENT, (event) => {
    islandChanged = true;
    S.island = event.payload;
    S.islandError = null;
    // Another language: drawn again from the top, on the page it was on.
    if (event.payload.language !== shownLanguage) {
      window.location.hash = shownPage;
      window.location.reload();
      return;
    }
    drawPrefs();
  });
  await listen(ISLAND_SCREENS_EVENT, () => void refreshScreens());
  await listen<string>(SETTINGS_AT_EVENT, ({ payload }) => {
    if (payload === "reviewer") showReviewer();
    if (payload === "suggestion") showSuggestion();
    if (payload === "problem") showProblem();
    if (payload === "crash") showCrash();
    if (isPage(payload)) go(payload);
  });
  // Only macOS reports a screen change; elsewhere the list is read again
  // whenever Settings comes forward. A settings file that could not be
  // read may be fixed by now too: nothing else asks again.
  window.addEventListener("focus", () => {
    void refreshScreens();
    retryHooks();
  });
  let hooksChanged = false;
  let rulesChanged = false;
  await listen<HooksStatus>(HOOKS_EVENT, (event) => {
    hooksChanged = true;
    hooksEvent(event.payload);
  });
  await listen<AlwaysRule[]>(RULES_EVENT, (event) => {
    rulesChanged = true;
    S.rules = event.payload;
    S.rulesLoad = "done";
    showRules();
  });
  const failed = (error: unknown): string => fromRust(String(error));
  await Promise.all([
    refreshScreens(),
    api.autostartStatus().then((value) => { S.startup = value; }).catch((error: unknown) => { S.startupError = failed(error); }).finally(() => { drawGeneral(); changed(); }),
    api.islandPrefs().then((value) => { if (!islandChanged) S.island = value; }).catch((error: unknown) => { S.islandError = failed(error); }).finally(drawPrefs),
    api.updatesStatus().then((value) => { if (!updatesChanged) S.updates = value; }).catch((error: unknown) => { S.updatesError = failed(error); }).finally(() => { drawGeneral(); changed(); }),
    api.githubStatus().then((value) => { if (!githubChanged) S.github = value; }).catch((error: unknown) => { S.githubError = failed(error); }).finally(() => { drawGithub(); changed(); }),
    loadHooksStatus(() => hooksChanged),
    api.rulesList().then((value) => {
      if (!rulesChanged) S.rules = value;
      S.rulesLoad = "done";
      showRules();
    }).catch((error: unknown) => {
      // An event already brought them: nothing to say.
      if (rulesChanged) return;
      S.rulesLoad = "failed";
      rulesFailed(String(error));
    }),
    getVersion().then((version) => {
      S.version = version;
      drawAbout();
      drawGeneral();
      changed();
    }).catch((error: unknown) => versionFailed(failed(error))),
  ]);
}

void start();
