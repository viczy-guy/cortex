/**
 * Settings → Overview (#151, #244): how Ferlo is now and what is left for it
 * to be complete. The steps (Claude Code, the mascot, the updates question,
 * GitHub) with the mascot beside a progress bar; then a tile per subject,
 * each opening its page. Only in the window (#311): the island's own list
 * says how things are on a line. What a new install's first steps on the island
 * leave stays here (#264).
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type SettingsPage } from "../../shared/ipc";
import { mascotName } from "../../shared/mascots";
import { badge, errorLine, group, pageTitle, row, section, setBadge, setText, type Tone } from "../../shared/ui/kit";
import { momentMascot, setHappy } from "../../shared/mascot-moments";
import { apply, go, S } from "../state";
import { previewHooks } from "./agents";
import { updatesBadge, updatesLabel } from "./general";
import { githubLabel, turnOnGithub } from "./github";
import { positionName } from "./island";

let draw: () => void = () => undefined;

/** A circle, filled once the step is done. */
function check(): HTMLElement {
  const node = el("span", "check", "✓");
  node.setAttribute("aria-hidden", "true");
  return node;
}

/** The updates question is a step where the app updates itself, once its status is read (ADR 0004). */
const asksUpdates = (): boolean => S.updates !== null && S.updates.state !== "unsupported";
const updatesLeft = (): boolean => asksUpdates() && S.updates?.enabled === null;

/** The steps left: Claude Code connected, the updates answered, GitHub signed in (the mascot is always picked). */
export function stepsLeft(): number {
  return (S.hooks?.installed ? 0 : 1) + (updatesLeft() ? 1 : 0) + (S.github?.state === "ok" ? 0 : 1);
}

export function overviewPart(page: HTMLElement): void {
  const hero = el("div", "hero");
  const figure = momentMascot("hero");
  const words = el("div", "hero-text");
  const heroTitle = el("h2");
  const heroText = el("p");
  const progress = el("div", "progress");
  progress.setAttribute("role", "progressbar");
  progress.setAttribute("aria-label", t("overview.progress"));
  progress.setAttribute("aria-valuemin", "0");
  const bar = el("i");
  progress.append(bar);
  words.append(heroTitle, heroText, progress);
  hero.append(figure, words);

  // The steps.
  const claude = row(t("start.claude"), t("start.claudeNote"));
  const claudeCheck = check();
  claude.root.prepend(claudeCheck);
  const claudeState = badge("");
  const claudeGo = button("btn-primary", t("overview.connect"), () => {
    go("agents");
    void previewHooks(false);
  });
  claude.root.append(claudeState, claudeGo);

  const mascot = row(t("overview.mascot"), "");
  const mascotCheck = check();
  mascotCheck.classList.add("done");
  mascot.root.prepend(mascotCheck);
  mascot.root.append(button("btn-ghost", t("overview.change"), () => go("look")));

  // Unanswered, no update request is made (ADR 0004): asked here as on the island's first steps.
  const updates = row(t("updates.switch"), t("updates.note"));
  const updatesCheck = check();
  updates.root.prepend(updatesCheck);
  const updatesState = badge("");
  const updatesError = errorLine();
  const answer = (on: boolean): void => void apply(() => api.updatesSetEnabled(on), updatesError, draw);
  const updatesNo = button("btn-ghost", t("common.no"), () => answer(false));
  const updatesYes = button("btn-primary", t("common.yes"), () => answer(true));
  updates.root.append(updatesState, updatesNo, updatesYes);

  const github = row(t("github.signIn"), t("overview.githubNote"));
  const githubCheck = check();
  github.root.prepend(githubCheck);
  const githubState = badge("");
  const githubGo = button("btn-primary", t("github.signIn"), () => {
    go("github");
    // Off: turned on, as Get started did (#152); the page then signs in.
    if (S.github && !S.github.enabled) turnOnGithub();
  });
  github.root.append(githubState, githubGo);

  // A tile per subject.
  const tiles = el("div", "tiles");
  const tile = (id: SettingsPage, name: string): { value: HTMLElement; state: HTMLElement } => {
    const node = el("button", "tile-card");
    node.type = "button";
    const value = el("strong", undefined, "…");
    const state = badge("");
    node.append(el("span", undefined, name), value, state);
    node.addEventListener("click", () => go(id));
    tiles.append(node);
    return { value, state };
  };
  const tileClaude = tile("agents", "Claude Code");
  const tileRules = tile("agents", t("block.rules"));
  const tileGithub = tile("github", t("nav.github"));
  const tileIsland = tile("island", t("nav.island"));
  const tileSounds = tile("notices", t("block.sounds"));
  const tileUpdates = tile("general", t("block.updates"));
  const now = section(t("overview.now"));
  now.append(tiles);

  page.append(pageTitle(t("nav.overview"), t("page.overview")), hero, group(claude.root, mascot.root, updates.root, updatesError, github.root), now);

  draw = () => {
    const known = S.hooks !== null && S.github !== null;
    const left = stepsLeft();
    const all = asksUpdates() ? 4 : 3;
    const done = all - left;
    const unread = S.hooksFailed || S.githubError !== null;
    heroTitle.textContent = !known ? (unread ? t("common.couldntLoad") : "…") : left === 0 ? t("overview.allDone") : t("overview.left", left);
    heroText.textContent = !known ? "" : left === 0 ? t("overview.allDoneText") : !S.hooks?.installed ? t("overview.needClaude") : updatesLeft() ? t("overview.needUpdates") : t("overview.needGithub");
    bar.style.width = `${Math.round((done / all) * 100)}%`;
    progress.setAttribute("aria-valuemax", String(all));
    progress.setAttribute("aria-valuenow", String(done));
    setHappy(figure, known && left === 0);

    const hooks = S.hooks;
    claudeCheck.classList.toggle("done", Boolean(hooks?.installed));
    claudeGo.hidden = !hooks || hooks.installed;
    setBadge(claudeState, hooks?.installed ? t("hooks.connected") : "", "ok");
    const prefs = S.island;
    setText(mascot.desc, prefs ? t("overview.mascotNote", mascotName(prefs.mascot)) : "");
    const answered = S.updates?.enabled ?? null;
    updates.root.hidden = !asksUpdates();
    updatesCheck.classList.toggle("done", answered !== null);
    updatesNo.hidden = answered !== null;
    updatesYes.hidden = answered !== null;
    setBadge(updatesState, answered === null ? "" : answered ? t("common.on") : t("common.off"), answered ? "ok" : "plain");
    const gh = S.github;
    const signedIn = gh?.state === "ok";
    githubCheck.classList.toggle("done", signedIn);
    githubGo.hidden = !gh || signedIn;
    setBadge(githubState, signedIn ? t("hooks.connected") : "", "ok");

    const set = (target: { value: HTMLElement; state: HTMLElement }, value: string, state: [string, Tone] = ["", ""]): void => {
      target.value.textContent = value;
      setBadge(target.state, ...state);
    };
    const waiting = (failed: unknown): string => (failed ? t("common.couldntLoad") : "…");

    if (hooks) set(tileClaude, hooks.installed ? t("hooks.connected") : t("hooks.notConnected"), hooks.outdated ? [t("tile.update"), "warn"] : hooks.installed ? [t("tile.upToDate"), "ok"] : [t("tile.connect"), "warn"]);
    else set(tileClaude, waiting(S.hooksFailed));
    if (S.rulesLoad === "done") set(tileRules, S.rules.length === 0 ? t("rules.noneShort") : t("rules.count", S.rules.length), [t("tile.here"), "plain"]);
    else set(tileRules, waiting(S.rulesLoad === "failed"));
    if (gh) {
      const accounts = gh.state === "ok" && gh.accounts.length > 1 ? t("github.accounts", gh.accounts.length) : "";
      set(tileGithub, githubLabel(gh) + accounts, signedIn ? [t("tile.connected"), "ok"] : gh.enabled ? [t("tile.signIn"), "warn"] : ["", ""]);
    } else set(tileGithub, waiting(S.githubError));
    if (prefs) {
      set(tileIsland, `${positionName(prefs.position)}${prefs.lively ? t("island.livelyShort") : ""}`, [prefs.screen ?? t("island.mainScreen"), "plain"]);
      set(tileSounds, !prefs.sound || prefs.sound_for === "none" ? t("common.off") : prefs.sound_for === "needs" ? t("notices.for.needs") : t("common.on"));
    } else {
      set(tileIsland, waiting(S.islandError));
      set(tileSounds, waiting(S.islandError));
    }
    if (S.updates) {
      const [text, tone] = updatesBadge(S.updates);
      set(tileUpdates, updatesLabel(S.updates), S.version && tone !== "warn" ? [`v${S.version}`, "plain"] : [text, tone]);
    } else set(tileUpdates, waiting(S.updatesError));
  };
  draw();
}

export const drawOverview = (): void => draw();
