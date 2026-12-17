/**
 * What Settings has loaded (#244), shared by its parts: the Overview, the
 * sidebar and the island's list read all of it, each part keeps its own up to
 * date and calls `changed()`. And how a part changes a setting (`apply`).
 */

import type { AlwaysRule, AutostartStatus, GithubStatus, HooksStatus, IslandPrefs, MusicSite, RequestsView, SettingsPage, UpdateStatus } from "../shared/ipc";
import { fromRust } from "../shared/i18n";
import { saved, setText } from "../shared/ui/kit";

/** Each part, and why it could not be read (`…Error`, as shown: already in the user's language). */
export const S = {
  hooks: null as HooksStatus | null,
  hooksFailed: false,
  rules: [] as AlwaysRule[],
  rulesLoad: "pending" as "pending" | "done" | "failed",
  github: null as GithubStatus | null,
  githubError: null as string | null,
  island: null as IslandPrefs | null,
  islandError: null as string | null,
  updates: null as UpdateStatus | null,
  updatesError: null as string | null,
  startup: null as AutostartStatus | null,
  startupError: null as string | null,
  version: null as string | null,
  requests: null as RequestsView | null,
  music: null as MusicSite | null,
};

let watchers: (() => void)[] = [];
/** Told after any part of `S` changes. */
export const onChange = (watcher: () => void): void => {
  watchers.push(watcher);
};
export const changed = (): void => {
  for (const watcher of watchers) watcher();
};

/** Every part is about to be built again (the island, in another language): the ones before it are told nothing more. */
export const forget = (): void => {
  watchers = [];
};

let goTo: (id: SettingsPage) => void = () => undefined;
/** The window's or the island's own: opens a part, in sight. */
export const setGo = (go: (id: SettingsPage) => void): void => {
  goTo = go;
};
export const go = (id: SettingsPage): void => goTo(id);

let aside: () => () => void = () => () => undefined;
/** The island steps aside for a question of the system, which it would cover; what it gives back brings it in again. */
export const setAside = (step: () => () => void): void => {
  aside = step;
};
/** A question or a picker the system draws. */
export async function asking<T>(run: () => Promise<T>): Promise<T> {
  const back = aside();
  try {
    return await run();
  } finally {
    back();
  }
}

let queue: Promise<unknown> = Promise.resolve();

/**
 * A change, one after the other (Rust runs commands on any thread: an older
 * one applied last would undo a newer click). Done, "Saved ✓": Rust's event
 * draws the page again (drawn here, from the state before it, a switch would
 * jump back). Failed, the error in `error`, where it happened, and `back`
 * sets the controls back.
 */
export function apply(run: () => Promise<unknown>, error: HTMLElement | null, back?: () => void): Promise<boolean> {
  const done = queue.then(run).then(
    () => {
      if (error) setText(error, "");
      saved();
      return true;
    },
    (reason: unknown) => {
      if (error) setText(error, fromRust(String(reason)));
      back?.();
      return false;
    },
  );
  queue = done;
  return done;
}
