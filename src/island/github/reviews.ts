/**
 * Review requests (#179): every pull request waiting for the user's review,
 * in order, and the words its rows and boxes share. The facts come from
 * GitHub through Rust.
 */

import { t } from "../../shared/i18n";
import type { PullRequest } from "../../shared/ipc";
import type { ViewNotice } from "../notices/notices";

/** A review request's notice, as `githubNotice` keys it. */
export const isReview = (notice: ViewNotice): boolean => notice.key.startsWith("github:review:");

/** The newest request first; one GitHub gave no time for goes last. */
const newestFirst = (a: PullRequest, b: PullRequest): number => (b.requested_at ?? "").localeCompare(a.requested_at ?? "") || b.number - a.number;

/** "#1258", "#1258 and #1257", "#1258, #1257 and #1248"; from four on, "#1258, #1257 and 2 more". */
export const listed = (numbers: number[]): string => words(numbers.map((n) => `#${n}`));

/** "api", "api and web", "api, web and docs"; from four on, "api, web and 2 more". */
export function words(tags: string[]): string {
  if (tags.length > 3) return t("reviews.andMore", tags.slice(0, 2).join(", "), tags.length - 2);
  return tags.length > 1 ? t("reviews.and", tags.slice(0, -1).join(", "), tags.at(-1) ?? "") : (tags[0] ?? "");
}

/**
 * "now", "3 min ago", "4 h ago", "2 days ago": how long a review waits.
 * shortcut: worked out when drawn, so it stands still while the list stays open without a redraw; tick it like Atlantis's clocks if that shows.
 */
export function waited(iso: string | undefined, now = Date.now()): string {
  const ms = iso ? now - Date.parse(iso) : NaN;
  if (!Number.isFinite(ms)) return "";
  const minutes = Math.floor(Math.max(0, ms) / 60_000);
  if (minutes < 1) return t("ago.now");
  if (minutes < 60) return t("ago.min", minutes);
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? t("ago.h", hours) : t("ago.day", Math.floor(hours / 24));
}

export interface ReviewRow {
  pull: PullRequest;
  /** Its notice's key: a click clears it. */
  key: string;
  /** It came while Cortex was running (or while it was closed), and is not opened yet. */
  fresh: boolean;
}

/** By when each was asked: the one waiting the longest first; one GitHub gave no time for goes last. */
export function longestFirst(x: string | undefined, y: string | undefined): number {
  if (!x || !y) return x ? -1 : y ? 1 : 0;
  return x.localeCompare(y);
}

/** The new ones on top, the newest first; then the one waiting the longest. */
export function reviewOrder(rows: ReviewRow[]): ReviewRow[] {
  const waiting = (a: ReviewRow, b: ReviewRow): number => longestFirst(a.pull.requested_at, b.pull.requested_at);
  return [...rows].sort((a, b) => Number(b.fresh) - Number(a.fresh) || (a.fresh ? newestFirst(a.pull, b.pull) : waiting(a, b)));
}
