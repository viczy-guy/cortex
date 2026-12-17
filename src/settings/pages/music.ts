/**
 * Settings → Music (#314): whether the Spotify on this Mac shows on the
 * island, and how Ferlo opens and closes it.
 */

import { t } from "../../shared/i18n";
import { api, type MusicChoice } from "../../shared/ipc";
import { banner, errorLine, group, pageTitle, switchRow } from "../../shared/ui/kit";
import { apply, S } from "../state";

let draw: () => void = () => undefined;

export function musicPart(page: HTMLElement): void {
  const error = errorLine();
  const turn = (what: MusicChoice, title: string, note: string, flipped = false) => switchRow(title, note, (on) => void apply(() => api.musicSet(what, on !== flipped), error, draw));
  const shown = turn("shown", t("music.shown"), t("music.shownNote"));
  const bars = turn("bars", t("music.bars"), t("music.barsNote"));
  const hidden = turn("window", t("music.hidden"), t("music.hiddenNote"), true);
  const closes = turn("closes", t("music.closes"), t("music.closesNote"));
  const rows = group(shown.root, bars.root, hidden.root, closes.root, error);
  const none = banner(t("music.none"), t("music.noneNote"));
  none.hidden = true;
  page.append(pageTitle(t("nav.music"), t("page.music")), none, rows);
  void api.musicView().then((now) => void (none.hidden = now.installed)).catch(() => { /* The switches still say what you chose. */ });

  draw = () => {
    const prefs = S.island;
    rows.hidden = !prefs;
    if (!prefs) return;
    shown.control.set(prefs.music);
    bars.control.set(prefs.music_bars);
    hidden.control.set(!prefs.music_window);
    closes.control.set(prefs.music_closes);
  };
  draw();
}

export const drawMusic = (): void => draw();
