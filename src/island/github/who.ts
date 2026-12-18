/**
 * Who is in "Who notifies you" (#308), without a screen: whoever opened a
 * pull request in sight and whoever you chose, and what a search finds
 * among them. Checked by `scripts/check-reviews.mjs`.
 */

import type { GithubSummary, People, Person, PullRequest } from "../../shared/ipc";

export interface Known extends Person {
  /** Their pull requests that ask for your review now. */
  asks: number;
  /** You chose; else the choice for new ones holds. */
  chosen: boolean;
}

/** A person and a robot may have one login: they are two. */
export const whoKey = (who: { login: string; bot: boolean }): string => `${who.login.toLowerCase()}${who.bot ? "[bot]" : ""}`;

export function knownNow(summaries: Pick<GithubSummary, "review_requests" | "hidden" | "approved_merged">[], people: People): Known[] {
  const known = new Map<string, Known>();
  for (const person of people.chosen) known.set(whoKey(person), { ...person, asks: 0, chosen: true });
  const counted = new Set<string>();
  const add = (pull: PullRequest, asks: boolean): void => {
    if (!pull.author) return;
    const bot = pull.author_bot === true;
    const key = whoKey({ login: pull.author, bot });
    const one = known.get(key) ?? { login: pull.author, bot, tell: bot ? people.new_bots : people.new_people, asks: 0, chosen: false };
    one.name ??= pull.author_name;
    // Two accounts shown may both be asked for it.
    if (asks && !counted.has(pull.url)) {
      counted.add(pull.url);
      one.asks += 1;
    }
    known.set(key, one);
  };
  for (const summary of summaries) {
    for (const pull of [...summary.review_requests, ...(summary.hidden ?? [])]) add(pull, true);
    for (const pull of summary.approved_merged) add(pull, false);
  }
  return [...known.values()].sort((a, b) => b.asks - a.asks || (a.name ?? a.login).localeCompare(b.name ?? b.login));
}

/** Whether a search finds them, by name or login; `fold` drops the capitals and the accents. */
export const found = (who: { login: string; name?: string }, query: string, fold: (text: string) => string): boolean =>
  fold(`${who.login} ${who.name ?? ""}`).includes(fold(query.trim().replace(/^@/, "")));
