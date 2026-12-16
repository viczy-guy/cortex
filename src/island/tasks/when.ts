/**
 * The tasks' clock and words for a moment (#307). Plain logic, checked by
 * `scripts/check-tasks.mjs`; what a task is and when it is told is Rust's.
 */

import type { Task, TasksView } from "../../shared/ipc";

type Seen = TasksView["tasks"][number];

const two = (n: number): string => String(n).padStart(2, "0");

/** The moment `ms` where you are: "2026-12-16T14:05". */
export function moment(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** A day's, or a moment's, own date; noon, so a change of the clocks moves no day. */
export const dateOf = (at: string): Date => new Date(`${at.slice(0, 10)}T${at.slice(11) || "12:00"}`);

/** How many days from `now` to `day`. */
export const daysTo = (day: string, now: string): number =>
  Math.round((dateOf(day.slice(0, 10)).getTime() - dateOf(now.slice(0, 10)).getTime()) / 86_400_000);

/** Minutes from `now` to when the task starts; below zero, it did. */
export const minutesTo = (task: Pick<Task, "day" | "time">, now: string): number | null =>
  task.day && task.time ? Math.round((dateOf(`${task.day}T${task.time}`).getTime() - dateOf(now).getTime()) / 60_000) : null;

/** An urgent reminder is heard again every `again` minutes. */
export interface Rings {
  /** When each reminder standing was last heard, by its task. */
  heard: Map<string, number>;
}

/**
 * The reminder to sound now, or `null`: each one once as it comes, an urgent
 * one again until it is answered. With nobody looking, only an urgent one,
 * once: the others, and its next ones, wait for somebody to be back.
 */
export function toRing(due: readonly Seen[], rings: Rings, now: number, again: number, away: boolean): Seen | null {
  const standing = new Set(due.map((t) => t.id));
  for (const id of rings.heard.keys()) if (!standing.has(id)) rings.heard.delete(id);
  const ready = due.filter((t) => {
    const at = rings.heard.get(t.id);
    if (at === undefined) return !away || t.priority === "urgent";
    return !away && t.priority === "urgent" && now - at >= again * 60_000;
  });
  for (const t of ready) rings.heard.set(t.id, now);
  return ready[0] ?? null;
}

/** The agenda's hours, the first and the last drawn. */
export const FIRST_HOUR = 7;
export const LAST_HOUR = 21;

/** How many hours down "14:30" is drawn; before the first and after the last, at their place. */
export function hourAt(time: string): number {
  const [h = 0, m = 0] = time.split(":").map(Number);
  return Math.min(Math.max(h + m / 60 - FIRST_HOUR, 0), LAST_HOUR - FIRST_HOUR);
}

/**
 * Tasks at the same hours stand side by side: each one's column, and how
 * many there are beside it. `size` is how much of an hour a block covers.
 */
export function columns(times: readonly string[], size: number): { at: number; of: number }[] {
  const tops = times.map(hourAt);
  const placed: { at: number; of: number }[] = [];
  let group: number[] = [];
  let free: number[] = [];
  const close = (): void => {
    for (const i of group) placed[i] = { at: placed[i]?.at ?? 0, of: free.length };
    group = [];
    free = [];
  };
  tops.forEach((top, i) => {
    if (free.every((end) => end <= top)) close();
    const open = free.findIndex((end) => end <= top);
    const at = open < 0 ? free.length : open;
    free[at] = top + size;
    placed[i] = { at, of: 1 };
    group.push(i);
  });
  close();
  return placed;
}
