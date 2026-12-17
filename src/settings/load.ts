/**
 * What both of Settings' places read and hear (#311): its window once, and
 * the island once its section is opened. Each part is told of its own.
 */

import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";

import { fromRust, type Language } from "../shared/i18n";
import {
  type AlwaysRule, api, GITHUB_EVENT, type GithubStatus, githubShown, HOOKS_EVENT, type HooksStatus, ISLAND_PREFS_EVENT, ISLAND_SCREENS_EVENT,
  type IslandPrefs, MUSIC_SITE_EVENT, type MusicSite, REQUESTS_EVENT, type RequestsView, RULES_EVENT, UPDATES_EVENT, type UpdateStatus,
} from "../shared/ipc";
import { drawAbout, versionFailed } from "./pages/about";
import { drawAgents, drawAgentsFound, hooksEvent, loadHooksStatus, retryHooks, rulesFailed, showRules } from "./pages/agents";
import { drawGeneral, refreshStartup } from "./pages/general";
import { drawGithub, githubEvent } from "./pages/github";
import { drawIsland, refreshScreens } from "./pages/island";
import { drawLook } from "./pages/look";
import { drawNotices } from "./pages/notices";
import { showReviewer } from "./pages/reviewer";
import { extensionsWaiting, loadExtensions } from "./pages/skills";
import { drawCleanup } from "./pages/cleanup";
import { drawMusic } from "./pages/music";
import { drawTasks } from "./pages/tasks";
import { changed, S } from "./state";

/** Everything the island's preferences draw. */
function drawPrefs(): void {
  drawLook();
  drawIsland();
  drawNotices();
  drawTasks();
  drawCleanup();
  drawMusic();
  drawGeneral();
  changed();
}

function showRequests(view: RequestsView): void {
  S.requests = view;
  drawAgentsFound();
  showReviewer();
}

/**
 * Only macOS reports a screen change; elsewhere the list is read again
 * whenever Settings comes forward. A settings file that could not be read
 * may be fixed by now too: nothing else asks again.
 */
export function cameForward(): void {
  void refreshScreens();
  void refreshStartup();
  retryHooks();
}

/** The parts built again, with what is known by now. */
export function drawAll(): void {
  drawAgents();
  drawGithub();
  drawAbout();
  showReviewer();
  drawPrefs();
}

/** `relabel`: the preferences came in this language; true when every text is to be drawn anew, and the rest is not worth it. */
export async function loadSettings(relabel: (now: Language) => boolean): Promise<void> {
  // Subscribe before loading; an event received during a load is fresher.
  let requestsChanged = false;
  await listen<RequestsView>(REQUESTS_EVENT, ({ payload }) => {
    requestsChanged = true;
    showRequests(payload);
    // Claude Code's answer may have just come: its list with it. Not on
    // every tick of a running request: the Codex's files are read each time.
    if (extensionsWaiting) void loadExtensions();
  });
  void loadExtensions();
  void api.requestsView().then((view) => {
    if (!requestsChanged) showRequests(view);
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
    if (!relabel(event.payload.language)) drawPrefs();
  });
  let musicChanged = false;
  await listen<MusicSite>(MUSIC_SITE_EVENT, (event) => {
    musicChanged = true;
    S.music = event.payload;
    drawMusic();
  });
  await listen(ISLAND_SCREENS_EVENT, () => void refreshScreens());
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
    api.musicSite().then((value) => { if (!musicChanged) S.music = value; }).catch(() => { /* Not signed in, then. */ }).finally(drawMusic),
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
