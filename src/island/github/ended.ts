/**
 * The pull requests that merged: today's, and the ones before, behind a
 * click. Plain logic, checked by `scripts/check-reviews.mjs`.
 */

import type { PullRequest } from "../../shared/ipc";

type Merged = Pick<PullRequest, "merged_at">;

/** Whether it merged today, where you are; one GitHub gave no time for did not. */
export const mergedToday = (pull: Merged, now: number): boolean => new Date(pull.merged_at ?? "").toDateString() === new Date(now).toDateString();

/** The last one first. */
export function endedByDay<T extends Merged>(pulls: T[], now: number): { today: T[]; before: T[] } {
  const last = [...pulls].sort((a, b) => (b.merged_at ?? "").localeCompare(a.merged_at ?? ""));
  return { today: last.filter((pull) => mergedToday(pull, now)), before: last.filter((pull) => !mergedToday(pull, now)) };
}
