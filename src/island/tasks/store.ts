/**
 * The tasks as Rust last said them (#307), and what changes them. The file is
 * Rust's: each change goes there and comes back as the whole view.
 */

import { fromRust } from "../../shared/i18n";
import { api, type Task, type TaskChange, type TasksView } from "../../shared/ipc";
import { moment } from "./when";

export type SeenTask = TasksView["tasks"][number];

let view: TasksView = { tasks: [], due: [], agenda: [], next: "", added: null };
/** Why the last one did not go, in words. */
let failed: string | null = null;
/** One at a time, in the order asked: an answer never comes after a newer one's. */
let last: Promise<unknown> = Promise.resolve();

export const tasksNow = (): TasksView => view;
export const tasksFailed = (): string | null => failed;
export const nowHere = (): string => moment(Date.now());
export const taskOf = (id: string): SeenTask | undefined => view.tasks.find((t) => t.id === id);
/** The reminders standing, the most urgent first. */
export const dueTasks = (): SeenTask[] => view.due.flatMap((id) => taskOf(id) ?? []);

/** The task alone, as Rust keeps it. */
export function plain(seen: SeenTask): Task {
  const { when, ...task } = seen;
  void when;
  return task;
}

/** What Rust answers becomes what is shown; `null` when it could not. */
function ask(call: () => Promise<TasksView>): Promise<TasksView | null> {
  const asked = last.then(call).then((next) => {
    view = next;
    failed = null;
    return next;
  }).catch((error: unknown) => {
    failed = fromRust(String(error));
    return null;
  });
  last = asked;
  return asked;
}

export const loadTasks = (): Promise<TasksView | null> => ask(() => api.tasksView(nowHere()));
/** One change; as a function, made once the ones before it are in. */
export const changeTasks = (change: TaskChange | (() => TaskChange)): Promise<TasksView | null> =>
  ask(async () => {
    try {
      return await api.tasksChange(typeof change === "function" ? change() : change, nowHere());
    } catch (error) {
      // The file may have changed under it: what is there now is what is shown.
      await api.tasksView(nowHere()).then((now) => { view = now; }).catch(() => { /* The same failure. */ });
      throw error;
    }
  });

/** A reminder's moment came, or a day turned: what is shown is no longer so. */
export const tasksStale = (): boolean => nowHere() >= view.next;
