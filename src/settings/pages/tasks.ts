/**
 * Settings → Tasks and agenda (#307): when a reminder comes, and where the
 * tasks are kept.
 */

import { button } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, MEETING_LEADS, URGENT_AGAIN } from "../../shared/ipc";
import { errorLine, group, pageTitle, row, section, sectionFoot, segmented, setText, switchRow } from "../../shared/ui/kit";
import { apply, S } from "../state";

let draw: () => void = () => undefined;

export function tasksPart(page: HTMLElement): void {
  const loadError = errorLine();
  const error = errorLine();
  const lead = segmented(t("tasks.setLead"), MEETING_LEADS.map((n) => [n, n === 0 ? t("tasks.lead.none") : `${n} min`] as const), (n) => void apply(() => api.tasksSetLead(n), error, draw));
  const again = segmented(t("tasks.setAgain"), URGENT_AGAIN.map((n) => [n, `${n} min`] as const), (n) => void apply(() => api.tasksSetAgain(n), error, draw));
  const atNight = switchRow(t("tasks.setQuiet"), t("tasks.setQuietNote"), (on) => void apply(() => api.tasksSetQuiet(on), error, draw));
  const reminders = section(t("tasks.reminders"));
  reminders.append(group(row(t("tasks.setLead"), t("tasks.setLeadNote"), lead.el).root, row(t("tasks.setAgain"), t("tasks.setAgainNote"), again.el).root, atNight.root, error), sectionFoot(t("tasks.setFoot")));

  const fileError = errorLine();
  const show = button("", t("tasks.fileShow"), () => {
    api.tasksShowFile().then(() => setText(fileError, ""), (reason: unknown) => setText(fileError, fromRust(String(reason))));
  });
  const kept = section(t("tasks.fileTitle"));
  kept.append(group(row("Tarefas.md", t("tasks.fileNote"), show).root, fileError));
  page.append(pageTitle(t("nav.tasks"), t("page.tasks")), loadError, reminders, kept);

  draw = () => {
    const prefs = S.island;
    setText(loadError, prefs ? "" : S.islandError ?? "");
    reminders.hidden = !prefs;
    if (!prefs) return;
    lead.set(prefs.task_lead as (typeof MEETING_LEADS)[number]);
    again.set(prefs.task_again as (typeof URGENT_AGAIN)[number]);
    atNight.control.set(prefs.task_quiet);
  };
  draw();
}

export const drawTasks = (): void => draw();
