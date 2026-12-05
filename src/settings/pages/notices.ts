/**
 * Settings → Notices & sounds: what each color means (#78, #131), each with
 * its sound to try, the sounds on or off, and notices alike joining until
 * you look (#258).
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api } from "../../shared/ipc";
import { playSound } from "../../shared/sounds";
import { errorLine, group, icon, pageTitle, row, section, sectionFoot, setText, switchRow } from "../../shared/ui/kit";
import { apply, S } from "../state";

// The colors, each with its sound to try (#131): Atlantis's turquoise too (#173).
const TONES = ["green", "atlantis", "blue", "amber", "red", "pink"] as const;

let draw: () => void = () => undefined;

export function noticesPage(page: HTMLElement): void {
  const soundsError = errorLine();
  const sounds = switchRow(t("block.sounds"), t("notices.soundsNote"), (on) => void apply(() => api.islandSetSound(on), soundsError, draw));
  const joining = switchRow(t("notices.join"), t("notices.joinNote"), (on) => void apply(() => api.islandSetJoinNotices(on), soundsError, draw));

  const tones = TONES.map((tone) => {
    const name = t(`tone.${tone}`);
    const swatch = el("span", `row-icon tone-${tone}`);
    swatch.append(el("i"));
    const play = button("btn-ghost", t("colors.play"), () => playSound(tone, true));
    play.prepend(icon("M5 3.5v9l7-4.5z", "icon icon-play"));
    play.setAttribute("aria-label", t("colors.playLabel", name));
    const line = row(name, t(`tone.${tone}.text`), play);
    line.root.prepend(swatch);
    return line.root;
  });
  const meaning = section(t("notices.meaning"));
  meaning.append(group(...tones), sectionFoot(t("colors.note")));

  page.append(pageTitle(t("nav.notices"), t("page.notices")), group(sounds.root, joining.root, soundsError), meaning);

  let unread = false;
  draw = () => {
    const prefs = S.island;
    // Without the prefs there is no switch: the page says why, until they come.
    sounds.root.hidden = !prefs;
    joining.root.hidden = !prefs;
    if (prefs) {
      sounds.control.set(prefs.sound);
      joining.control.set(prefs.join_notices);
      if (unread) setText(soundsError, "");
      unread = false;
    } else if (S.islandError) {
      setText(soundsError, S.islandError);
      unread = true;
    }
  };
  draw();
}

export const drawNotices = (): void => draw();
