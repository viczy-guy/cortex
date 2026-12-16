/**
 * Settings → Notices & sounds: the sounds on or off; how they sound, the
 * family and the volume (#259); what each color means (#78, #131), each with
 * its sound to try; when they play, for what and the quiet hours (#259); and
 * notices alike joining until you look (#258); and the tasks' reminders (#307).
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, MEETING_LEADS, SOUND_FAMILIES, SOUND_SCOPES, URGENT_AGAIN } from "../../shared/ipc";
import { playSound, setSoundPrefs } from "../../shared/sounds";
import { choices, errorLine, group, icon, pageTitle, row, section, sectionFoot, segmented, setText, stackRow, switchRow } from "../../shared/ui/kit";
import { apply, S } from "../state";

// The colors, each with its sound to try (#131): Atlantis's turquoise too (#173).
const TONES = ["green", "atlantis", "blue", "amber", "red", "pink"] as const;

let draw: () => void = () => undefined;

export function noticesPage(page: HTMLElement): void {
  const soundsError = errorLine();
  const sounds = switchRow(t("block.sounds"), t("notices.soundsNote"), (on) => void apply(() => api.islandSetSound(on), soundsError, draw));

  // How it sounds: picking a family or letting go of the volume plays "Done" in it.
  const howError = errorLine();
  const families = choices(t("notices.family"), SOUND_FAMILIES.map((value) => ({ value, label: t(`notices.family.${value}`), sub: t(`notices.familySub.${value}`) })), (family) => {
    if (S.island) setSoundPrefs({ ...S.island, sound_family: family });
    playSound("green", true);
    void apply(() => api.islandSetSoundFamily(family), howError, draw);
  });
  const volume = el("input", "volume");
  volume.type = "range";
  volume.min = "0";
  volume.max = "100";
  volume.step = "5";
  volume.setAttribute("aria-label", t("notices.volume"));
  const volumeValue = el("span", "volume-value");
  volume.addEventListener("input", () => setText(volumeValue, `${volume.value}%`));
  volume.addEventListener("change", () => {
    const level = Number(volume.value);
    if (S.island) setSoundPrefs({ ...S.island, sound_volume: level });
    playSound("green", true);
    void apply(() => api.islandSetSoundVolume(level), howError, draw);
  });
  const how = section(t("notices.how"));
  how.append(group(stackRow(el("div", "row-title", t("notices.family")), families.el, el("p", "choice-about", t("notices.familyAbout"))), row(t("notices.volume"), t("notices.volumeNote"), volume, volumeValue).root, howError));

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
  meaning.append(group(...tones), sectionFoot(t("notices.playNote")));

  // When they play: for everything, only what needs you, or nothing; and the quiet hours.
  const whenError = errorLine();
  const scopes = segmented(t("notices.for"), SOUND_SCOPES.map((scope) => [scope, t(`notices.for.${scope}`)] as const), (scope) => void apply(() => api.islandSetSoundFor(scope), whenError, draw));
  const quiet = switchRow(t("notices.quiet"), t("notices.quietNote"), (on) => void apply(() => api.islandSetQuietHours(on), whenError, draw));
  const when = section(t("notices.when"));
  when.append(group(row(t("notices.for"), t("notices.forNote"), scopes.el).root, quiet.root, whenError), sectionFoot(t("notices.whenNote")));

  const joinError = errorLine();
  const joining = switchRow(t("notices.join"), t("notices.joinNote"), (on) => void apply(() => api.islandSetJoinNotices(on), joinError, draw));
  const join = el("div", "section");
  join.append(group(joining.root, joinError));

  // The tasks' reminders (#307).
  const tasksError = errorLine();
  const lead = segmented(t("tasks.setLead"), MEETING_LEADS.map((n) => [n, n === 0 ? t("tasks.lead.none") : `${n} min`] as const), (n) => void apply(() => api.tasksSetLead(n), tasksError, draw));
  const again = segmented(t("tasks.setAgain"), URGENT_AGAIN.map((n) => [n, `${n} min`] as const), (n) => void apply(() => api.tasksSetAgain(n), tasksError, draw));
  const atNight = switchRow(t("tasks.setQuiet"), t("tasks.setQuietNote"), (on) => void apply(() => api.tasksSetQuiet(on), tasksError, draw));
  const tasks = section(t("tasks.settings"));
  tasks.append(group(row(t("tasks.setLead"), t("tasks.setLeadNote"), lead.el).root, row(t("tasks.setAgain"), t("tasks.setAgainNote"), again.el).root, atNight.root, tasksError), sectionFoot(t("tasks.setFoot")));

  const content = el("div", "page-body");
  content.append(how, meaning, when, join, tasks);
  page.append(pageTitle(t("nav.notices"), t("page.notices")), group(sounds.root, soundsError), content);

  let unread = false;
  draw = () => {
    const prefs = S.island;
    // Without the prefs there is nothing to set: the page says why, until they come.
    sounds.root.hidden = !prefs;
    content.hidden = !prefs;
    if (prefs) {
      setSoundPrefs(prefs);
      sounds.control.set(prefs.sound);
      families.set(prefs.sound_family);
      volume.value = String(prefs.sound_volume);
      setText(volumeValue, `${prefs.sound_volume}%`);
      scopes.set(prefs.sound_for);
      quiet.control.set(prefs.quiet_hours);
      joining.control.set(prefs.join_notices);
      lead.set(prefs.task_lead as (typeof MEETING_LEADS)[number]);
      again.set(prefs.task_again as (typeof URGENT_AGAIN)[number]);
      atNight.control.set(prefs.task_quiet);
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
