/**
 * The roll (#315): what played, the song on now and what comes next, in one
 * list with a scroll of its own. Its rows and the player's cover are the same
 * nodes across redraws, so what moves goes on moving. View helpers only: the
 * order is Rust's (`cortex_core::music::roll`).
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type MusicRoll, type MusicTrack, type RollSong } from "../../shared/ipc";

interface Row {
  key: string;
  song: RollSong;
  node: HTMLButtonElement;
  art: HTMLElement;
  side: HTMLElement;
}
/** What it looked like before a change, for each thing to leave from where it was. */
interface Before {
  tops: Map<Row, number>;
  arts: Map<Row, DOMRect>;
  /** The song on was in sight, or you just picked one: the list follows it. */
  follows: boolean;
  anchor: { row: Row; top: number } | null;
  on: Row | undefined;
}

const SPRING = "cubic-bezier(0.22, 1.25, 0.36, 1)";
const MOVE_MS = 620;
/** Covers asked for at a time: `MAX_SMALL` in src-tauri's music.rs. */
const COVERS = 24;
/** Small ones kept: some 4 KB each. */
const KEPT = 600;

const calm = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
export const time = (ms: number): string => `${Math.floor(ms / 60_000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;

const box = el("div", "roll");
const back = button("btn-neutral roll-back", "", () => {
  homeUntil = Date.now() + 600;
  centre(true);
});
/** On its way back to the song on: a redraw does not stop it halfway. */
let homeUntil = 0;
const bars = el("span", "roll-bars");
bars.append(el("i"), el("i"), el("i"));
let rows: Row[] = [];
/** Where the song on now is; -1 when it is not in the list. */
let on = -1;
let coming: MusicRoll | null = null;
let before: Before | null = null;
let changed = false;
/** Its section was just opened: the songs come in one after the other. */
let opened = true;
let scrolled = 0;
let keys: Element | null = null;
/** The one you clicked, until it plays. */
let asked: Row | null = null;
let askedTimer: number | undefined;
let pick: (song: RollSong, ahead: number, past: number) => void = () => { /* Given with each drawing. */ };

/* The covers of the songs in sight. */
const covers = new Map<string, string | null>();
const wanted = new Set<string>();
let fetching: number | undefined;
/** One call at a time: each downloads several at once. */
let busy = false;
let came: () => void = () => { /* Given once. */ };
const rowOf = new WeakMap<Element, Row>();
const sight = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target } of entries) {
    const url = rowOf.get(target)?.song.cover;
    if (isIntersecting) want(url);
    // Scrolled by before its turn came.
    else if (url) wanted.delete(url);
  }
}, { root: box, rootMargin: "120px" });

function want(url: string | null | undefined): void {
  if (!url || covers.has(url)) return;
  wanted.add(url);
  fetchSoon();
}
function fetchSoon(): void {
  if (!busy && wanted.size > 0) fetching ??= window.setTimeout(fetchCovers, 30);
}

function fetchCovers(): void {
  fetching = undefined;
  const urls = [...wanted].slice(0, COVERS);
  if (urls.length === 0) return;
  busy = true;
  for (const url of urls) {
    wanted.delete(url);
    covers.set(url, null);
  }
  void api.musicCovers(urls).then((all) => {
    for (const [i, url] of urls.entries()) covers.set(url, all[i] ?? null);
    for (const url of covers.keys()) {
      if (covers.size <= KEPT) break;
      covers.delete(url);
    }
    for (const row of rows) if (row.song.cover && urls.includes(row.song.cover)) paint(row);
    came();
  }).catch(() => {
    for (const url of urls) covers.delete(url);
  }).finally(() => {
    busy = false;
    fetchSoon();
  });
}

/** `then`: a cover came, the player's may be one of them. */
export function whenCoverComes(then: () => void): void {
  came = then;
}
/** The small cover of the song on, when it is here; the larger one comes a moment later. */
export function smallCover(track: MusicTrack): string | null {
  const song = rows[on]?.song;
  const url = (song && (isIt(song, track) || isLike(song, track)) && song.cover) || track.cover;
  want(url);
  return (url && covers.get(url)) || null;
}

function paint({ art, song }: Row): void {
  const src = song.cover && covers.get(song.cover);
  if (!src || art.querySelector("img")) return;
  const image = picture(src);
  art.prepend(image);
  if (!calm()) image.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: "ease-out" });
}
export function picture(src: string): HTMLImageElement {
  const image = el("img");
  image.src = src;
  image.alt = "";
  image.draggable = false;
  return image;
}

function build(song: RollSong, key: string): Row {
  const node = button("roll-one", "", () => picked(row));
  const art = el("span", "roll-art");
  art.append(el("i", "roll-play"));
  const words = el("span", "music-words");
  words.append(el("b", undefined, song.name), el("small", undefined, song.artist));
  const side = el("span", "roll-side");
  node.append(art, words, side);
  node.disabled = song.id === "";
  const row: Row = { key, song, node, art, side };
  rowOf.set(node, row);
  sight.observe(node);
  return row;
}

function picked(row: Row): void {
  const at = rows.indexOf(row);
  asked?.node.classList.remove("roll-one--asked");
  asked = at === on ? null : row;
  asked?.node.classList.add("roll-one--asked");
  window.clearTimeout(askedTimer);
  askedTimer = window.setTimeout(() => {
    asked?.node.classList.remove("roll-one--asked");
    asked = null;
  }, 12_000);
  const past = on < 0 ? 0 : rows.slice(on + 1, Math.max(at, on + 1)).filter(({ song }) => song.id === row.song.id).length;
  pick(row.song, on < 0 ? -1 : at - on, past);
}

/** Another order came from the site. */
export function setRoll(now: MusicRoll): void {
  coming = now;
}
/** Its section opened. */
export function rollOpened(): void {
  opened = true;
  // One that did not come is asked for again.
  for (const [url, src] of covers) if (src === null) covers.delete(url);
}

/** Another edition of a song plays under another id: then, by its name and length. */
const isIt = (song: RollSong, track: MusicTrack): boolean => song.id !== "" && song.id === track.id;
const isLike = (song: RollSong, track: MusicTrack): boolean => song.name === track.name && Math.abs(song.ms - track.ms) < 2000;

/** Where the song on is: from where it was on, then before it. */
function find(track: MusicTrack | null, from: number): number {
  if (!track) return -1;
  for (const is of [isIt, isLike]) {
    const ahead = rows.findIndex((row, i) => i >= from && is(row.song, track));
    if (ahead >= 0) return ahead;
    for (let i = Math.min(from, rows.length) - 1; i >= 0; i--) if (is(rows[i]!.song, track)) return i;
  }
  return -1;
}

const topOf = (row: Row): number => row.node.offsetTop - box.scrollTop;
const inSight = (row: Row | undefined): boolean => row !== undefined && topOf(row) > -row.node.offsetHeight / 2 && topOf(row) < box.clientHeight - row.node.offsetHeight / 2;

/** How it looks, before anything changes. */
function look(): Before {
  const tops = new Map<Row, number>();
  const arts = new Map<Row, DOMRect>();
  let anchor: Before["anchor"] = null;
  for (const row of rows) {
    const top = topOf(row);
    if (top < -box.clientHeight || top > 2 * box.clientHeight) continue;
    tops.set(row, top);
    if (top < 0 || top > box.clientHeight - 20) continue;
    anchor ??= { row, top };
    arts.set(row, row.art.getBoundingClientRect());
  }
  return { tops, arts, anchor, on: rows[on], follows: asked !== null || on < 0 || inSight(rows[on]) };
}

function order(songs: RollSong[]): void {
  const old = new Map(rows.map((row) => [row.key, row]));
  const seen = new Map<string, number>();
  rows = songs.map((song) => {
    const name = song.id || `${song.name} ${song.ms}`;
    const nth = (seen.get(name) ?? 0) + 1;
    seen.set(name, nth);
    const key = `${name} ${nth}`;
    const row = old.get(key);
    if (!row) return build(song, key);
    old.delete(key);
    row.song = song;
    paint(row);
    // Its cover is known only now: seen again, it is asked for.
    if (song.cover && !row.art.querySelector("img")) {
      sight.unobserve(row.node);
      sight.observe(row.node);
    }
    return row;
  });
  for (const { node } of old.values()) sight.unobserve(node);
  box.replaceChildren(...rows.map((row) => row.node));
}

/** Says what each song is now; `true` when there is something to show. */
export function rollTo(track: MusicTrack | null, playing: boolean, choose: typeof pick, skipped: readonly string[]): boolean {
  pick = choose;
  const there = box.isConnected;
  if (there) scrolled = box.scrollTop;
  keys = there && box.contains(document.activeElement) ? document.activeElement : null;
  const was = there ? look() : null;
  const mine = rows[on];
  if (coming) {
    const { songs, at } = coming;
    coming = null;
    order(songs);
    const from = mine ? rows.indexOf(mine) : -1;
    const told = at === null ? undefined : rows[at]?.song;
    on = track && at !== null && told && (isIt(told, track) || isLike(told, track)) ? at : find(track, Math.max(from, 0));
    changed = true;
  } else on = find(track, Math.max(on, 0));
  if (rows[on] !== mine) changed = true;
  // Several changes before it is drawn: from how it first was.
  if (changed) before ??= was;
  if (asked && rows[on] === asked) {
    asked.node.classList.remove("roll-one--asked");
    asked = null;
  }
  const now = rows[on];
  if (changed) {
    const stop = now && !now.node.disabled ? on : rows.findIndex((row) => !row.node.disabled);
    for (const [i, row] of rows.entries()) {
      row.node.classList.toggle("roll-one--past", i < on);
      // A skip went over it (#316): it stays, fainter, where it was.
      const over = i < on && skipped.includes(row.song.id);
      row.node.classList.toggle("roll-one--skipped", over);
      row.node.tabIndex = i === stop ? 0 : -1;
      if (i === on) row.node.setAttribute("aria-current", "true");
      else row.node.removeAttribute("aria-current");
      const length = row.song.ms > 0 ? time(row.song.ms) : "";
      row.side.textContent = over ? t("music.roll.skipped") : i === on + 1 && on >= 0 ? t("music.roll.next", length) : length;
      const { song } = row;
      row.node.title = !song.id ? t("music.site.yours") : song.by === "alone" ? t("music.playAgain") : [song.name, song.artist].filter(Boolean).join(" · ");
    }
  }
  if (now) {
    now.side.textContent = t(playing ? "music.roll.now" : "music.roll.paused");
    now.art.append(bars);
  } else bars.remove();
  box.classList.toggle("roll--still", !playing);
  return rows.length > 0;
}

export const rollNode = (): HTMLElement => box;
/** Back to the song on, once you went far from it. */
export const rollBack = (): HTMLElement => {
  back.textContent = t("music.roll.back");
  return back;
};
/** How many come after the song on, when it is known to the end. */
export const rollLeft = (): number | null => (on >= 0 && rows.at(-1)?.song.by === "list" ? rows.length - 1 - on : null);

function centre(smooth = false): void {
  const now = rows[on]?.node;
  if (now) box.scrollTo({ top: now.offsetTop - (box.clientHeight - now.offsetHeight) / 2.6, behavior: smooth && !calm() ? "smooth" : "instant" });
}

box.addEventListener("scroll", () => void (back.hidden = on < 0 || inSight(rows[on])), { passive: true });
// One stop for Tab; the arrows go from song to song.
box.addEventListener("keydown", (event) => {
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (!step) return;
  event.preventDefault();
  const open = rows.filter((row) => !row.node.disabled);
  open[open.findIndex((row) => row.node === document.activeElement) + step]?.node.focus();
});

/** Drawn: each song goes from where it was to where it is. */
export function rollDrawn(root: ParentNode | null, away: boolean): void {
  if (!root?.contains(box)) {
    before = null;
    return;
  }
  // The bars were taken out and put back: they go on from where they were.
  box.style.setProperty("--beat", `${-Math.round(performance.now() % 600_000)}ms`);
  const was = before;
  const first = opened;
  const moves = changed && !away && !calm();
  if (changed || first) {
    if (first || !was || (was.follows && rows[on] !== was.on)) centre();
    else {
      box.scrollTop = scrolled;
      if (was.anchor && rows.includes(was.anchor.row)) box.scrollTop += topOf(was.anchor.row) - was.anchor.top;
      if (Date.now() < homeUntil) centre(true);
    }
    if (first && !away && !calm()) comeIn();
    else if (moves && was) slide(was);
    changed = opened = false;
    before = null;
  } else {
    box.scrollTop = scrolled;
    if (Date.now() < homeUntil) centre(true);
  }
  back.hidden = on < 0 || inSight(rows[on]);
  if (keys?.isConnected) (keys as HTMLElement).focus({ preventScroll: true });
  keys = null;
}

const near = (row: Row): boolean => topOf(row) > -80 && topOf(row) < box.clientHeight + 80;
/** Each a little after the one nearer to the song on. */
const later = (i: number, step: number): number => Math.min(Math.abs(i - Math.max(on, 0)), 12) * step;

function comeIn(): void {
  for (const [i, row] of rows.entries()) {
    if (near(row)) row.node.animate([{ opacity: 0, transform: "translateY(26px) scale(0.96)" }, {}], { duration: 420, delay: later(i, 40), easing: SPRING, fill: "backwards" });
  }
}

function slide(was: Before): void {
  for (const [i, row] of rows.entries()) {
    const old = was.tops.get(row);
    const top = topOf(row);
    if (!near(row) && (old === undefined || old < -80 || old > box.clientHeight + 80)) continue;
    const from = old === undefined ? { opacity: 0, transform: "translateY(18px)" } : { transform: `translateY(${old - top}px)` };
    if (old !== top) row.node.animate([from, {}], { duration: MOVE_MS, delay: later(i, 14), easing: SPRING, fill: "backwards" });
  }
  // The song on is the larger one: it grows, and the one before it shrinks.
  const now = rows[on];
  if (now === was.on) return;
  now?.art.animate([{ transform: "scale(0.73)" }, {}], { duration: MOVE_MS, easing: SPRING });
  was.on?.art.animate([{ transform: "scale(1.37)" }, {}], { duration: MOVE_MS, easing: SPRING });
}

/** Where the cover of the song on was in the list before it was on, for the player's to leave from. */
export function artBefore(): DOMRect | undefined {
  const now = rows[on];
  return now && now !== before?.on ? before?.arts.get(now) : undefined;
}
/** Its colors, for the song on. */
export const tintRoll = (color: string | null): void => void (color ? box.style.setProperty("--tint", color) : box.style.removeProperty("--tint"));
