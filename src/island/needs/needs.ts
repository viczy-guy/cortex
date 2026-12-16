/**
 * What waits for you: one number, and one line per thing. A pull request is
 * one line with one reason, whatever GitHub and Atlantis said of it. Plain
 * logic, checked by `scripts/check-needs.mjs`.
 */

import type { GithubNotice } from "../../shared/ipc";
import type { ViewNotice } from "../notices/notices";

/**
 * Why a pull request waits for you, the strongest reason first. What is only
 * to know is not here: a merge, a plan ready, an apply done.
 */
const REASONS: Partial<Record<GithubNotice["kind"], number>> = {
  review: 0,
  failed: 1,
  action: 1,
  plan_failed: 2,
  apply_failed: 2,
  plan_destroys: 3,
  changes_requested: 4,
  mention: 5,
  assigned: 6,
  comment: 7,
  approved: 8,
  merged_unapplied: 9,
};

export interface Need {
  /** Its pull request's address, or its only notice's key. */
  key: string;
  /** The color of its most urgent notice. */
  tone: ViewNotice["tone"];
  /** The notice that says why. */
  lead: ViewNotice;
  /** Every notice it stands for: done, they all go. */
  notices: ViewNotice[];
}

/** The pull request an address is of, without its comment or its page; `null` for any other address. */
export const pullOf = (url: string): string | null => /^https:\/\/[^/]+\/[^/]+\/[^/]+\/pull\/\d+/.exec(url)?.[0] ?? null;

const reason = (notice: ViewNotice): number => (notice.github ? (REASONS[notice.github.kind] ?? Infinity) : 0);

/** A notice you have to do something about: an agent stopped or failed, what the island's reviewer found, or one of GitHub's above. */
export const waits = (notice: ViewNotice): boolean =>
  notice.github ? reason(notice) < Infinity : notice.tone === "amber" || notice.tone === "red" || notice.key.startsWith("request-review:");

/** What waits among `notices`, given the most urgent first, in that order. */
export function needsOf(notices: readonly ViewNotice[]): Need[] {
  const needs = new Map<string, Need>();
  for (const notice of notices) {
    if (!waits(notice)) continue;
    const key = (notice.github && pullOf(notice.github.url)) ?? notice.key;
    const need = needs.get(key);
    if (!need) {
      needs.set(key, { key, tone: notice.tone, lead: notice, notices: [notice] });
      continue;
    }
    need.notices.push(notice);
    if (reason(notice) < reason(need.lead)) need.lead = notice;
  }
  return [...needs.values()];
}
