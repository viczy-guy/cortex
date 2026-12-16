/**
 * The day as the island keeps it (#305): what happened, and the notices
 * marked done. On disk, in Ferlo's own folder, so neither goes with a
 * restart: a title, a time and where it leads, never a conversation's words.
 */

import { api, type Day, type DayEntry } from "../../shared/ipc";
import { isAtlantis, type ViewNotice } from "../notices/notices";
import { withEntry } from "./count";

/** As `cortex_core::day::MAX_ENTRIES` cuts it. */
const MAX_ENTRIES = 200;
/** As `cortex_core::day::KEPT_MS`: the island may stay open for weeks. */
const KEPT_MS = 48 * 3_600_000;
/** Several changes in a row are one write. */
const SAVE_MS = 800;

let day: Day = { entries: [], seen_ms: 0, done: [] };
/** The marked ones, as last kept. */
let done = "";
let timer: number | undefined;

/** Before the first notice is heard. Not read, the day starts empty, and its file stays as it is (Rust refuses to write over it). */
export async function loadDay(): Promise<void> {
  day = await api.dayLoad().catch(() => day);
  done = day.done.join("\n");
}

export const dayNow = (): Readonly<Day> => day;

/** You saw Home, last `at`: what had come by then is not new anymore. */
export function sawDay(at: number): void {
  if (!day.entries.some((entry) => entry.came_ms > day.seen_ms && entry.came_ms <= at)) return;
  day = { ...day, seen_ms: at };
  save();
}

/** The notices marked done, whenever they changed. */
export function keepDone(keys: ReadonlySet<string>): void {
  const now = [...keys].join("\n");
  if (now === done) return;
  done = now;
  day = { ...day, done: [...keys] };
  save();
}

/** A notice came: it happened. An agent that waits for you is not here: it is over once answered. */
export function happened(notice: ViewNotice): void {
  const entry = entryOf(notice);
  if (!entry || day.entries.some((e) => e.key === entry.key && e.at_ms === entry.at_ms)) return;
  day = { ...day, entries: withEntry(day.entries.filter((e) => e.at_ms > Date.now() - KEPT_MS), entry, MAX_ENTRIES) };
  save();
}

/** The name a notice has in the day: an agent's, once per turn. */
export const dayKey = (notice: ViewNotice): string => (notice.session ? `${notice.key}@${notice.session.last_event_ms}` : notice.key);

function entryOf(notice: ViewNotice): DayEntry | null {
  const now = Date.now();
  const base = { key: dayKey(notice), came_ms: now, tone: notice.tone, say: notice.say, place: notice.where ?? notice.detail };
  if (notice.github) {
    const at = Date.parse(notice.github.at ?? "");
    return { ...base, at_ms: Number.isFinite(at) ? Math.min(at, now) : now, area: isAtlantis(notice) ? "infra" : "prs", url: notice.github.url };
  }
  if (notice.tone === "amber") return null;
  return { ...base, at_ms: notice.session?.last_event_ms ?? now, area: "agents", agent: notice.agent, session: notice.session?.key.session_id ?? notice.conversation };
}

function save(): void {
  timer ??= window.setTimeout(() => {
    timer = undefined;
    void api.daySave(day).catch(() => { /* The next change tries again. */ });
  }, SAVE_MS);
}
