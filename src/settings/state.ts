/**
 * What Settings has loaded (#244), shared by its pages: the Overview and the
 * sidebar read every part, each page keeps its own up to date and calls
 * `changed()`. And how a page changes a setting (`apply`).
 */

import type { AlwaysRule, AutostartStatus, GithubStatus, HooksStatus, IslandPrefs, UpdateStatus } from "../shared/ipc";
import { fromRust } from "../shared/i18n";
import { saved, setText } from "../shared/ui/kit";

export type PageId = "overview" | "agents" | "skills" | "island" | "look" | "notices" | "github" | "general" | "about";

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
};

const watchers: (() => void)[] = [];
/** Told after any part of `S` changes. */
export const onChange = (watcher: () => void): void => {
  watchers.push(watcher);
};
export const changed = (): void => {
  for (const watcher of watchers) watcher();
};

let goTo: (id: PageId) => void = () => undefined;
/** The sidebar's: opens a page, its item focused. */
export const setGo = (go: (id: PageId) => void): void => {
  goTo = go;
};
export const go = (id: PageId): void => goTo(id);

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
