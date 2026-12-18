/**
 * A reminder on the island (#307): the closed pill grows into it, with what
 * to do right there. A normal one goes to Home once it was in sight a moment;
 * the others stay until answered, or folded to their line by a click outside.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { IslandPrefs } from "../../shared/ipc";
import { playSound, playUrgent } from "../../shared/sounds";
import type { Tone } from "../notch";
import { changeTasks, dueTasks, nowHere, type SeenTask } from "./store";
import { setDone, type TaskActions, toTomorrow } from "./tasks";
import { type Rings, toRing } from "./when";
import { startWords, TONE } from "./words";

/** How long a normal reminder is in sight before it goes to Home. */
const SEEN_MS = 20_000;

/** Folded to its line: an urgent one's next ring brings its card back. */
const folded = new Set<string>();
const rings: Rings = { heard: new Map() };
/** The normal ones in sight, and since when. */
const sight = new Map<string, number>();
/** Settings: minutes between an urgent one's rings, and whether it rings in the quiet hours. */
let again = 5;
let atNight = true;

export function setTaskPrefs(prefs: Pick<IslandPrefs, "task_again" | "task_quiet">): void {
  again = prefs.task_again;
  atNight = prefs.task_quiet;
}

/** The reminder whose card is up, or none. */
export const reminderUp = (): SeenTask | null => dueTasks().find((task) => !folded.has(task.id)) ?? null;

/** Its color on the island: an important or an urgent one's while it stands, a normal one's while its card is up. */
export function reminderTones(): Tone[] {
  const up = reminderUp();
  return dueTasks().filter((task) => task.priority !== "normal" || task === up).map((task) => TONE[task.priority]);
}

/** What was just drawn: the reminders in sight count their time. */
export function inSight(tasks: SeenTask[]): void {
  const due = new Set(dueTasks().map((task) => task.id));
  for (const id of folded) if (!due.has(id)) folded.delete(id);
  const ids = tasks.filter((task) => task.priority === "normal").map((task) => task.id);
  for (const id of sight.keys()) if (!ids.includes(id)) sight.delete(id);
  for (const id of ids) if (!sight.has(id)) sight.set(id, Date.now());
}

/** The normal ones seen long enough go to Home; `busy` (the pointer is on it, or nobody looks), their time starts over. True when one went. */
export async function settleSeen(busy: boolean): Promise<boolean> {
  const now = Date.now();
  if (busy) for (const id of sight.keys()) sight.set(id, now);
  const gone = [...sight].filter(([, since]) => now - since >= SEEN_MS).map(([id]) => id);
  for (const id of gone) await told(id);
  return gone.length > 0;
}

/** Folded, by its button or a click outside: the normal ones in sight were seen, one not seen yet comes next, and the others keep their line on the pill. */
export function foldReminders(redraw: () => void): void {
  for (const task of dueTasks()) if (task.priority !== "normal" || sight.has(task.id)) folded.add(task.id);
  for (const id of sight.keys()) void told(id).then(redraw);
}

/** Sounds the reminder whose turn came, its card back up; its color, or none. */
export function ringReminder(away: boolean): Exclude<Tone, "gray"> | null {
  const task = toRing(dueTasks(), rings, Date.now(), again, away);
  if (!task) return null;
  folded.delete(task.id);
  const tone = TONE[task.priority];
  if (task.priority === "urgent") playUrgent(atNight);
  else playSound(tone);
  return tone;
}

const SVG = "http://www.w3.org/2000/svg";

/** An alarm clock, in the reminder's color. */
function clock(task: SeenTask): HTMLElement {
  const node = el("span", `say-sign remind-clock tone-${TONE[task.priority]}`);
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", "M8 4a5 5 0 1 0 0 10a5 5 0 0 0 0-10zM8 6.6V9l1.7 1.1M2.2 4.4l2-1.7M13.8 4.4l-2-1.7");
  svg.append(path);
  node.append(svg);
  return node;
}

/** The reminder as a line: the pill's, the peek's and Home's. */
export function reminderLine(task: SeenTask): HTMLElement[] {
  const words = el("span", "say-text");
  words.append(el("b", undefined, task.title), el("small", undefined, startWords(task, nowHere())));
  return [clock(task), words];
}

/** What it says now: the same, nothing to draw again. */
export const reminderKey = (task: SeenTask): string => `task ${task.id} ${task.title} ${task.priority} ${startWords(task, nowHere())}`;

/** The card: its name, when it starts, and Open, Put off and Done; `more`, how many wait behind it; `fold`, on the closed island. */
export function reminderCard(task: SeenTask, more: number, actions: TaskActions, show: () => void, fold?: () => void): HTMLElement {
  const card = el("div", `card remind tone-${TONE[task.priority]}`);
  card.setAttribute("role", "group");
  card.setAttribute("aria-label", `${t("tasks.reminder")} · ${task.title}`);
  const head = el("div", "card-head");
  head.append(clock(task), el("span", "title", t("tasks.reminder")));
  if (task.priority !== "normal") head.append(el("span", "task-tag", t(`tasks.priority.${task.priority}`)));
  head.append(el("span", "meta", startWords(task, nowHere())));
  if (fold) {
    const away = button("task-x", "–", fold);
    away.title = t("tasks.fold");
    away.setAttribute("aria-label", t("tasks.fold"));
    head.append(away);
  }
  const put = el("div", "remind-later");
  put.append(el("span", undefined, t("tasks.putOffLabel")));
  for (const [minutes, label] of [[10, "10 min"], [60, "1 h"]] as const) {
    put.append(button("btn-neutral", label, () => void changeTasks({ do: "later", id: task.id, minutes }).then(actions.redraw)));
  }
  put.append(button("btn-neutral", t("tasks.tomorrow"), () => void toTomorrow(task, actions)));
  const acts = el("div", "remind-acts");
  acts.append(button("btn-neutral", t("tasks.open"), show), put, button("btn-allow", t("needs.done"), () => void setDone(task, true, actions)));
  card.append(head, el("div", "remind-title", task.title), el("p", "remind-about", task.priority === "urgent" ? t("tasks.stays.urgent", again) : t(`tasks.stays.${task.priority}`)), acts);
  if (more > 0) card.append(el("p", "remind-about", t("tasks.moreReminders", more)));
  return card;
}

/** The reminder was seen: it is not told again. */
export const told = (id: string): Promise<unknown> => changeTasks({ do: "told", id });
