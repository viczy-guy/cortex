/**
 * Notices arriving (#258), worked out apart from the island: a line, so a
 * phrase never replaces another, and groups, so notices alike that come
 * before you look are one. Time is an argument. No imports but types:
 * `scripts/check-notices.mjs` runs it in Node.
 */

import type { Tone } from "../notch";

/**
 * How urgent each color is: the island's order (notch.ts takes it from
 * here). Atlantis's turquoise (#173): a plan of yours ready asks less than a
 * review does.
 */
export const RANK: Record<Tone, number> = { gray: 0, green: 1, atlantis: 2, blue: 3, amber: 4, red: 5 };

/** A phrase alone shows this long. */
export const SAY_MS = 5000;
/** With another waiting, a phrase shows this long, no more. */
export const SAY_SHORT_MS = 2500;
/** With this many calm ones waiting, one phrase for them all: "4 new notices". */
export const MANY = 3;
/** A group stops taking notices this long after it opened: the next one rings again. */
export const GROUP_MS = 10 * 60_000;

/** What waits its turn: a notice (its key), a group (its id), or "4 new notices". */
export interface Entry {
  id: string;
  tone: Tone;
  /** "4 new notices": the keys of the notices it counts. */
  many?: string[];
}

/** The phrase on screen: from when it was first drawn (`null` until then), and for how long. */
export interface Said {
  entry: Entry;
  start: number | null;
  ms: number;
}

/** Notices alike that came before you looked: their kind, their keys, when the first came. */
export interface Group {
  id: string;
  kind: string;
  keys: string[];
  at: number;
}

/** Nothing is said while nothing waits: `saying` is `null` only with `waiting` empty. */
export interface Arrivals {
  saying: Said | null;
  waiting: Entry[];
  groups: Group[];
}

/** Nothing said, nothing waiting, no group: as after you looked. */
export const EMPTY: Arrivals = { saying: null, waiting: [], groups: [] };

/** A notice as it arrives: `kind` names the ones that join (`null`: it never joins, or joining is off). */
export interface Arrival {
  key: string;
  tone: Tone;
  kind: string | null;
}

const urgent = (tone: Tone): boolean => RANK[tone] >= RANK.amber;
const shownFor = (said: Said, now: number): number => (said.start === null ? 0 : now - said.start);
/** Most urgent first; alike, in the order they came. */
const inLine = (entries: Entry[]): Entry[] => [...entries].sort((a, b) => RANK[b.tone] - RANK[a.tone]);

/** When the phrase on screen ends: never, until it is drawn. */
export const ends = (said: Said): number => (said.start === null ? Infinity : said.start + said.ms);

/** An entry's notices: a notice's own key, a group's keys, or the ones "4 new notices" counts. */
export const members = (state: Arrivals, entry: Entry): string[] =>
  entry.many ?? state.groups.find((group) => group.id === entry.id)?.keys ?? [entry.id];

/**
 * A notice came. One of a kind that joins goes into the open group of its
 * kind (`joined`: it does not ring): the group's phrase, on screen, stays
 * for the new count to be read while nothing else waits; else the group
 * speaks again. Red and amber never join. Anything else waits its turn.
 * `standing` tells the notices still there, as for `next`.
 */
export function arrive(state: Arrivals, notice: Arrival, now: number, standing: (key: string) => boolean = () => true): { state: Arrivals; joined: boolean } {
  const queued = (id: string): boolean => state.saying?.entry.id === id || state.waiting.some((entry) => entry.id === id);
  const kind = notice.kind !== null && !urgent(notice.tone) ? notice.kind : null;
  // A closed group goes once nothing waits to say it.
  const kept = state.groups.filter((group) => now - group.at < GROUP_MS || queued(group.id));
  const open = kind === null ? undefined : kept.find((group) => group.kind === kind && now - group.at < GROUP_MS);
  // A notice that comes again (an agent that finished, then failed) is said
  // where it goes now: it leaves any other group and "4 new notices", and,
  // going into a group, its own place; what is left with nothing to say goes,
  // as what went meanwhile.
  const others = (keys: string[]): string[] => keys.filter((key) => key !== notice.key);
  const groups = kept.map((group) => (group === open || !group.keys.includes(notice.key) ? group : { ...group, keys: others(group.keys) }));
  const rest = (entry: Entry): Entry[] => {
    if (kind !== null && entry.id === notice.key) return [];
    const left = entry.many ? { ...entry, many: others(entry.many) } : entry;
    return members({ ...state, groups }, left).some(standing) ? [left] : [];
  };
  const [said] = state.saying ? rest(state.saying.entry) : [];
  const left: Arrivals = { saying: state.saying && said ? { ...state.saying, entry: said } : null, waiting: state.waiting.flatMap(rest), groups };
  if (open) {
    // One already in it came again (the same agent finished once more): that is news, it rings.
    const joined = !open.keys.includes(notice.key);
    const group = joined ? { ...open, keys: [...open.keys, notice.key] } : open;
    const next = { ...left, groups: groups.map((g) => (g === open ? group : g)) };
    const shown = next.saying;
    if (shown?.entry.id === group.id) {
      const ms = next.waiting.length > 0 ? shown.ms : Math.max(shown.ms, shownFor(shown, now) + SAY_SHORT_MS);
      return { state: { ...next, saying: { ...shown, ms } }, joined };
    }
    return { state: line(next, { id: group.id, tone: notice.tone }, now), joined };
  }
  if (kind !== null) {
    const group: Group = { id: `group:${kind}:${now}:${notice.key}`, kind, keys: [notice.key], at: now };
    return { state: line({ ...left, groups: [...groups, group] }, { id: group.id, tone: notice.tone }, now), joined: false };
  }
  return { state: line(left, { id: notice.key, tone: notice.tone }, now), joined: false };
}

/**
 * An entry takes its place in line. With nothing said, the line starts
 * again, the most urgent first; red and amber go before a calmer phrase,
 * which, cut short, takes its turn again. Anything else waits, and the
 * phrase on screen keeps its 2.5 s, no more. One there already in another
 * color (a notice that came again) leaves its old place for the new one.
 */
function line(state: Arrivals, entry: Entry, now: number): Arrivals {
  const same = (e: Entry): boolean => e.id === entry.id && e.tone === entry.tone;
  if (state.saying && (same(state.saying.entry) || state.waiting.some(same))) return state;
  const waiting = state.waiting.filter((e) => e.id !== entry.id);
  const said = state.saying?.entry.id === entry.id ? null : state.saying;
  if (!said) {
    // One waiting already keeps its place.
    const placed = state.waiting.some((e) => e.id === entry.id) ? state.waiting.map((e) => (e.id === entry.id ? entry : e)) : [...waiting, entry];
    return pick(state, inLine(placed), (e) => members(state, e));
  }
  if (urgent(entry.tone) && RANK[entry.tone] > RANK[said.entry.tone]) {
    const back = inLine([...(shownFor(said, now) < SAY_SHORT_MS ? [said.entry] : []), ...waiting]);
    return { ...state, saying: { entry, start: null, ms: back.length > 0 ? SAY_SHORT_MS : SAY_MS }, waiting: back };
  }
  return { ...state, saying: { ...said, ms: Math.min(said.ms, Math.max(SAY_SHORT_MS, shownFor(said, now))) }, waiting: inLine([...waiting, entry]) };
}

/** The phrase is on screen: its seconds count from now. */
export function drawn(state: Arrivals, now: number): Arrivals {
  const said = state.saying;
  return said?.start === null ? { ...state, saying: { ...said, start: now } } : state;
}

/** A card covered the island: the phrase is said again, whole, once it folds. */
export function covered(state: Arrivals): Arrivals {
  const said = state.saying;
  return said && said.start !== null ? { ...state, saying: { ...said, start: null } } : state;
}

/**
 * The phrase on screen ended, or its notices went: the next in line, those
 * whose notices went left out. Several calm ones waiting speak as one, "4
 * new notices"; red and amber always alone. `standing` tells the notices
 * still there.
 */
export function next(state: Arrivals, now: number, standing: (key: string) => boolean): Arrivals {
  const left = (entry: Entry): string[] => members(state, entry).filter(standing);
  const said = state.saying;
  if (said && now < ends(said) && left(said.entry).length > 0) return state;
  return pick(state, state.waiting.filter((entry) => left(entry).length > 0), left);
}

/** The first in line speaks, or, for three or more calm ones, "4 new notices"; `left` tells what each still says. */
function pick(state: Arrivals, waiting: Entry[], left: (entry: Entry) => string[]): Arrivals {
  const [first, ...rest] = waiting;
  if (!first) return { ...state, saying: null, waiting: [] };
  if (!urgent(first.tone) && waiting.length >= MANY) {
    // A group said in "4 new notices" may have grown and come back: each notice once.
    const many = [...new Set(waiting.flatMap(left))];
    return { ...state, saying: { entry: { id: `many:${many.join("|")}`, tone: first.tone, many }, start: null, ms: SAY_MS }, waiting: [] };
  }
  return { ...state, saying: { entry: first, start: null, ms: rest.length > 0 ? SAY_SHORT_MS : SAY_MS }, waiting: rest };
}
