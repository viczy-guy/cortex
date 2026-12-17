/**
 * Settings → Music (#314): whether the Spotify on this Mac shows on the
 * island, how Ferlo opens and closes it, and signing in to its site for the
 * whole playlist (#315).
 */

import { button, copy, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, MUSIC_BACK, type MusicChoice } from "../../shared/ipc";
import { banner, errorLine, group, pageTitle, row, section, setText, stackRow, switchRow } from "../../shared/ui/kit";
import { apply, S } from "../state";

let draw: () => void = () => undefined;
/** Spotify is on this Mac; until told, taken as so. */
let there = true;

export function musicPart(page: HTMLElement): void {
  const error = errorLine();
  const turn = (what: MusicChoice, title: string, note: string, flipped = false) => switchRow(title, note, (on) => void apply(() => api.musicSet(what, on !== flipped), error, draw));
  const shown = turn("shown", t("music.shown"), t("music.shownNote"));
  const bars = turn("bars", t("music.bars"), t("music.barsNote"));
  const hidden = turn("window", t("music.hidden"), t("music.hiddenNote"), true);
  const closes = turn("closes", t("music.closes"), t("music.closesNote"));
  const rows = group(shown.root, bars.root, hidden.root, closes.root, error);
  const none = banner(t("music.none"), t("music.noneNote"));
  const site = siteSection();
  page.append(pageTitle(t("nav.music"), t("page.music")), none, rows, site.root);
  void api.musicView().then((now) => {
    there = now.installed;
    draw();
  }).catch(() => { /* The switches still say what you chose. */ });

  draw = () => {
    const prefs = S.island;
    none.hidden = there;
    rows.hidden = !prefs || !there;
    site.draw();
    if (!prefs) return;
    shown.control.set(prefs.music);
    bars.control.set(prefs.music_bars);
    hidden.control.set(!prefs.music_window);
    closes.control.set(prefs.music_closes);
  };
  draw();
}

/** The whole playlist: three steps to sign in, once; then, signed in. */
function siteSection(): { root: HTMLElement; draw: () => void } {
  const error = errorLine();
  const failed = (reason: unknown): void => setText(error, fromRust(String(reason)));

  const open = button("", t("music.site.open"), () => void api.musicApp("site").catch(failed));
  const address = el("div", "row-desc mono", MUSIC_BACK);
  const copied = button("", t("suggest.copy"), () => void copy(MUSIC_BACK).then((went) => {
    copied.textContent = t(went ? "suggest.copied" : "suggest.copyFailed");
    window.setTimeout(() => { copied.textContent = t("suggest.copy"); }, 1400);
  }));
  const input = el("input", "text-input");
  input.type = "text";
  input.maxLength = 64;
  input.spellcheck = false;
  input.autocomplete = "off";
  input.placeholder = "Client ID";
  input.setAttribute("aria-label", "Client ID");
  const enter = button("btn-primary", t("music.site.enter"), () => {
    setText(error, "");
    api.musicEnter(input.value).catch(failed);
  });
  input.addEventListener("input", () => { enter.disabled = input.value.trim() === ""; });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) enter.click();
  });
  const first = row(`1. ${t("music.site.first")}`, t("music.site.firstNote"), open);
  const second = row(`2. ${t("music.site.second")}`, "", copied);
  second.desc.replaceWith(address);
  const third = stackRow(el("div", "row-title", `3. ${t("music.site.third")}`));
  const line = el("div", "music-enter");
  line.append(input, enter);
  third.append(line, el("div", "row-desc", t("music.site.thirdNote")));

  const leave = button("", "", () => {
    setText(error, "");
    api.musicLeave().catch(failed);
  });
  const now = row("", "", leave);
  const root = section(t("music.site.title"));
  root.append(group(first.root, second.root, third, now.root, error));

  return {
    root,
    draw: () => {
      const link = S.music?.link ?? "off";
      root.hidden = !there || !S.music;
      for (const step of [first.root, second.root, third]) step.hidden = link !== "off";
      now.root.hidden = link === "off";
      setText(now.title, t(link === "on" ? "music.site.on" : "music.site.entering"));
      setText(now.desc, t(link === "on" ? "music.site.onNote" : "music.site.enteringNote"));
      leave.textContent = t(link === "on" ? "music.site.leave" : "music.site.giveUp");
      if (input.value === "" && document.activeElement !== input && S.music?.client) input.value = S.music.client;
      enter.disabled = input.value.trim() === "";
    },
  };
}

export const drawMusic = (): void => draw();
