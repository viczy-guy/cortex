/**
 * What is marked to go, and sizes in words (#310). Only types are imported:
 * `scripts/check-cleanup.mjs` runs it as it is.
 */

import type { CleanupFolder, CleanupView } from "../../shared/ipc";

/** What you marked or unmarked by hand: a folder by its path, or what is gone for good. */
export type Picks = ReadonlyMap<string, boolean>;
export const DOCKER = "docker";
export const TRASH = "trash";

/** What goes, once confirmed: kept as it was shown to you. */
export interface Chosen {
  folders: CleanupFolder[];
  docker: boolean;
  trash: boolean;
  /** Of what goes to the Trash, and of what is gone for good where that is known. */
  bytes: number;
}

/** As you left it, else as Ferlo says; never what is in use. */
export const isPicked = (folder: CleanupFolder, picks: Picks): boolean => !folder.busy && (picks.get(folder.path) ?? folder.marked);

export function chosen(view: CleanupView, picks: Picks): Chosen {
  const folders = view.folders.filter((folder) => isPicked(folder, picks));
  // Gone for good: only by your own hand.
  const docker = view.docker !== null && picks.get(DOCKER) === true;
  const trash = view.mac && picks.get(TRASH) === true;
  return { folders, docker, trash, bytes: sum(folders) + (docker ? view.docker ?? 0 : 0) + (trash ? view.trash ?? 0 : 0) };
}

/** All that could be cleaned now, marked or not. */
export const cleanable = (view: CleanupView): number => sum(view.folders.filter((folder) => !folder.busy)) + (view.docker ?? 0) + (view.trash ?? 0);

export const sum = (all: readonly { bytes: number }[]): number => all.reduce((bytes, one) => bytes + one.bytes, 0);
export const forGood = (all: Chosen): boolean => all.docker || all.trash;
export const isNothing = (all: Chosen): boolean => all.folders.length === 0 && !forGood(all);

/** How much of a group is marked; a click marks the rest, or none when all of it is. */
export function marks(folders: readonly CleanupFolder[], picks: Picks): { state: "all" | "some" | "none"; next: boolean; free: CleanupFolder[] } {
  const free = folders.filter((folder) => !folder.busy);
  const on = free.filter((folder) => isPicked(folder, picks)).length;
  const state = on === 0 ? "none" : on === free.length ? "all" : "some";
  return { state, next: state !== "all", free };
}

/** "18,4 GB", "620 MB": a disk counts by 1000, as the Finder; memory by 1024, as the Activity Monitor. */
export function size(bytes: number, per: 1000 | 1024, locale: string): string {
  const mega = bytes / per / per;
  const giga = mega / per;
  // What would be read as "1000 MB" is a GB.
  const [value, unit] = mega >= per * 0.995 ? [giga, "GB"] : [Math.max(mega, bytes > 0 ? 1 : 0), "MB"];
  return `${value.toLocaleString(locale, { maximumFractionDigits: unit === "GB" && value < 100 ? 1 : 0 })} ${unit}`;
}
