/**
 * Music (#314): the Spotify already on the Mac, shown and controlled. View
 * helpers only: what plays, and what is asked of Spotify, are Rust's. The
 * Mac asks whether Ferlo may, on the first click.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type IslandPrefs, type MusicAsk, type MusicChoice, type MusicList, type MusicSite, type MusicTrack, type MusicView, REPEATS } from "../../shared/ipc";
import { segmented, switchRow } from "../../shared/ui/kit";
import { memory } from "../cleanup/cleanup";
import { keepFocus } from "../history/history";
import { sectionIcon } from "../side/side";

type Choices = Pick<IslandPrefs, "music" | "music_bars" | "music_window" | "music_closes">;
let choices: Choices = { music: true, music_bars: true, music_window: false, music_closes: false };
let view: MusicView = { installed: false, running: false, access: "ask", silent: false, opening: false, now: { playing: false, track: null, position: 0, at: 0 }, volume: null, shuffle: null, repeat: "off", cover: null, played: [], bytes: null };
/** The whole list that plays, from Spotify's site, once you signed in there (#315). */
let site: MusicSite = { client: null, link: "off", list: null, loading: false, problem: null, said: null };
let asking: number | undefined;
/** Spotify's site takes this long to know of a new song. */
const TOLD_MS = 1200;
/** Why the last one asked did not go. */
let failed: string | null = null;
let timer: number | undefined;
/** Paused longer than this, it leaves the peek. */
const PAUSED_MS = 10 * 60 * 1000;

/** `seen`: its section is in sight, where another song may be of another list. */
export function setMusic(now: MusicView, seen = false): void {
  const other = now.now.track?.id !== view.now.track?.id;
  view = now;
  if (!seen || !other || !now.now.track) return;
  window.clearTimeout(asking);
  asking = window.setTimeout(() => readList(false), TOLD_MS);
}
/** The same list told again is the one already drawn. */
export function setMusicSite(now: MusicSite): void {
  const same = now.list && site.list && JSON.stringify(now.list) === JSON.stringify(site.list);
  site = same ? { ...now, list: site.list } : now;
}
function readList(more: boolean): void {
  if (site.link === "on" && view.running) void api.musicList(more).catch(() => { /* It shows what it had. */ });
}
/** Whether something of it changed. */
export function setMusicPrefs({ music, music_bars, music_window, music_closes }: Choices): boolean {
  const before = JSON.stringify(choices);
  choices = { music, music_bars, music_window, music_closes };
  return JSON.stringify(choices) !== before;
}

/** Its section is there: Spotify is on this Mac, and you did not hide it. */
export const musicThere = (): boolean => view.installed && choices.music;
const playing = (): boolean => musicThere() && view.now.playing;
const said = (track: MusicTrack): string => [track.name, track.artist].filter(Boolean).join(" · ");

/** What the closed island shows of it; "" when nothing plays. */
export const musicKey = (): string => (playing() && choices.music_bars && view.now.track ? said(view.now.track) : "");
/** Under the pointer, it has a line of its own. */
export const musicSays = (): boolean => musicThere() && view.running && view.now.track !== null && (view.now.playing || Date.now() - view.now.at < PAUSED_MS);

export function musicOpened(): void {
  failed = null;
  void api.musicLook().catch(() => { /* It shows what it had. */ });
  readList(false);
}

/** Asks it; refused by the Mac before, its section says how to let it. */
/** A song was just asked for: Spotify takes the window's focus for a moment. */
let pickedAt = 0;
export const musicPicked = (): boolean => Date.now() - pickedAt < 4000;

function ask(what: MusicAsk, go?: () => void): void {
  // The Mac is asking you, or it is on its way: pressed again, it would do it twice.
  if (view.access === "asking" || view.opening) return;
  if (view.access === "denied" && go) return go();
  failed = null;
  if (what.do === "track") pickedAt = Date.now();
  void api.musicDo(what).catch((reason: unknown) => void (failed = fromRust(String(reason))));
}

const SVG = "http://www.w3.org/2000/svg";
/** Filled, on the 16-point grid. */
const SIGNS = {
  play: "M4.6 2.9v10.2l8.4-5.1z",
  pause: "M4.2 3h2.7v10H4.2zM9.1 3h2.7v10H9.1z",
  next: "M3.4 3.2v9.6l6.8-4.8zM10.9 3.2h1.9v9.6h-1.9z",
  previous: "M12.6 3.2v9.6L5.8 8zM3.2 3.2h1.9v9.6H3.2z",
};

/** A round button with its sign alone. */
function control(sign: keyof typeof SIGNS, key: string, go?: () => void): HTMLElement {
  const node = keepFocus(button(`music-btn${sign === "play" || sign === "pause" ? " music-btn--main" : ""}`, "", () => ask({ do: sign }, go)), `music ${key} ${sign === "pause" ? "play" : sign}`);
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", SIGNS[sign]);
  svg.append(path);
  node.append(svg);
  node.title = t(`music.${sign}`);
  node.setAttribute("aria-label", node.title);
  return node;
}
const toggle = (key: string, go?: () => void): HTMLElement => control(view.now.playing ? "pause" : "play", key, go);

/** The album's cover, or a note on its color until there is one. */
function cover(side: number): HTMLElement {
  const node = el("span", "music-cover sec-music");
  node.style.setProperty("--side", `${side}px`);
  node.setAttribute("aria-hidden", "true");
  if (view.cover && view.now.track) {
    const image = el("img");
    image.src = view.cover;
    image.alt = "";
    image.draggable = false;
    node.append(image);
  } else node.append(sectionIcon("music"));
  return node;
}

/** What it is doing, in two lines. */
function words(): HTMLElement {
  const { track } = view.now;
  const node = el("span", "music-words");
  const [title, small] = view.opening ? [t("music.opening"), t("music.wait")]
    : !view.running ? ["Spotify", t("music.closed")]
    : track ? [track.name, track.artist]
    : ["Spotify", t(view.access === "allowed" ? "music.nothing" : "music.unknown")];
  node.append(el("b", undefined, title), el("small", undefined, small));
  return node;
}

/** Cover and words, a click away from its section, with the controls beside them. */
function strip(name: string, side: number, go: () => void): HTMLElement {
  const node = el("div", name);
  const see = keepFocus(button("music-go", "", go), `music ${name}`);
  see.append(cover(side), words());
  see.title = view.now.track ? said(view.now.track) : t("tabs.music");
  see.setAttribute("aria-label", `${t("tabs.music")} · ${see.title}`);
  node.append(see);
  if (!view.opening) node.append(toggle(name, go));
  if (view.running && view.now.track) node.append(control("next", name, go));
  return node;
}

/** At the sidebar's foot. */
export function musicFoot(shown: boolean, go: () => void): HTMLElement {
  const node = strip("music-foot", 26, go);
  if (shown) node.querySelector(".music-go")?.setAttribute("aria-current", "page");
  return node;
}

/** Under the pointer, on the closed island. */
export const musicRow = (go: () => void): HTMLElement => strip("music-row", 30, go);

/** Three bars on the closed island while it plays. */
export function musicBars(go: () => void): HTMLElement {
  const node = button("music-bars sec-music", "", go);
  node.append(el("i"), el("i"), el("i"));
  node.title = musicKey();
  node.setAttribute("aria-label", `${t("tabs.music")} · ${node.title}`);
  return node;
}

const title = (text: string): HTMLElement => el("div", "main-title", text);
const time = (ms: number): string => `${Math.floor(ms / 60_000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;

/** Where the song is at this moment, as `Playing::position_at`. */
function position(): number {
  const { now } = view;
  const at = now.position + (now.playing ? Math.max(0, Date.now() - now.at) : 0);
  return now.track && now.track.ms > 0 ? Math.min(at, now.track.ms) : at;
}

/** A thin line you may drag; `show` says what it is worth, beside it and aloud. */
function slider(key: string, label: string, max: number, value: number, show: (value: number) => [beside: string, aloud: string], beside: HTMLElement, pick: (value: number) => void): HTMLInputElement {
  const node = keepFocus(el("input", "music-line"), `music ${key}`);
  node.type = "range";
  node.min = "0";
  node.max = String(max);
  node.setAttribute("aria-label", label);
  const fill = (): void => {
    node.style.setProperty("--at", `${max > 0 ? Number(node.value) / max * 100 : 0}%`);
    const [text, aloud] = show(Number(node.value));
    beside.textContent = text;
    node.setAttribute("aria-valuetext", aloud);
  };
  node.value = String(value);
  node.addEventListener("input", fill);
  node.addEventListener("change", () => pick(Number(node.value)));
  fill();
  return node;
}

/** `connect`: where you sign in for the whole list. */
export function musicItems(connect: () => void): HTMLElement[] {
  const top = el("div", "main-head");
  const about = el("div");
  about.append(el("h2", undefined, t("tabs.music")), el("p", undefined, t("side.about.music")));
  top.append(about);
  if (view.running) top.append(keepFocus(button("btn-neutral clean-again", t("music.window"), () => void api.musicApp("open").catch(() => { /* Nothing opened. */ })), "music window"));
  return [top, player(), ...allowance(), ...(failed ? [el("p", "clean-none tone-red", failed)] : []), ...order(), ...whole(connect), ...played(), ...house()];
}

function player(): HTMLElement {
  const node = el("div", "music-card");
  const side = el("div", "music-side");
  const { track } = view.now;
  const name = words();
  if (track?.album) name.append(el("small", "music-album", track.album));
  const buttons = el("div", "music-buttons");
  if (!view.opening) buttons.append(...(track ? [control("previous", "card")] : []), toggle("card"), ...(track ? [control("next", "card")] : []));
  side.append(name);
  if (track && track.ms > 0) {
    const at = el("span", "music-at");
    const line = slider("place", t("music.place"), track.ms, position(), (ms) => [time(ms), t("music.of", time(ms), time(track.ms))], at, (ms) => ask({ do: "seek", ms }));
    line.step = "1000";
    line.classList.add("music-place");
    // Before the Mac allowed it there is nothing to drag: it only shows.
    line.disabled = view.access !== "allowed";
    const row = el("div", "music-time");
    row.append(at, line, el("span", undefined, time(track.ms)));
    side.append(row);
  }
  side.append(buttons);
  if (view.running && view.volume !== null) {
    const level = el("span");
    const row = el("div", "music-volume");
    row.append(el("span", undefined, t("music.volume")), slider("volume", t("music.volume"), 100, view.volume, (value) => [`${value}%`, `${value}%`], level, (value) => ask({ do: "volume", level: value })), level);
    side.append(row);
  }
  node.append(cover(132), side);
  return node;
}

/** What the Mac lets: before it asked you, what will happen; after a no, where that is changed. And a Spotify that does not answer. */
function allowance(): HTMLElement[] {
  const silent = view.silent ? [el("p", "clean-none tone-amber", t("music.silent"))] : [];
  if (!view.running || view.access === "allowed") return silent;
  const node = el("div", "clean-row music-allow");
  if (view.access === "asking") {
    node.append(el("p", undefined, t("music.asking")));
    return [node];
  }
  const denied = view.access === "denied";
  node.append(el("p", undefined, t(denied ? "music.denied" : "music.willAsk")), keepFocus(button("btn-neutral", t(denied ? "music.macSettings" : "music.allow"), () => void api.musicApp("allow").catch(() => { /* Nothing opened. */ })), "music allow"));
  return [node, ...silent];
}

/** Repeat and shuffle, once Spotify said how they are. */
function order(): HTMLElement[] {
  if (!view.running || view.shuffle === null) return [];
  const rows = el("div", "kit clean-warn music-order");
  const repeat = segmented(t("music.repeat"), REPEATS.map((mode) => [mode, t(`music.repeat.${mode}`)] as const), (mode) => ask({ do: "repeat", mode }));
  repeat.set(view.repeat);
  for (const [i, node] of repeat.el.querySelectorAll("button").entries()) keepFocus(node, `music repeat ${i}`);
  const line = el("div", "row");
  const about = el("div", "row-text");
  about.append(el("div", "row-title", t("music.repeat")), el("div", "row-desc", t(`music.repeat.${view.repeat}Note`)));
  line.append(about, repeat.el);
  const shuffle = switchRow(t("music.shuffle"), "", (on) => ask({ do: "shuffle", on }));
  shuffle.control.set(view.shuffle);
  keepFocus(shuffle.control.el, "music shuffle");
  rows.append(line, shuffle.root);
  return [rows];
}

/** The whole list that plays; before you signed in, the way to it. */
function whole(connect: () => void): HTMLElement[] {
  if (!view.running) return [];
  const { list, loading, problem } = site;
  if (site.link !== "on") {
    const node = el("div", "clean-row music-allow");
    node.append(el("p", undefined, t(site.link === "entering" ? "music.site.enteringNote" : problem === "over" ? "music.site.over" : "music.site.offer")), keepFocus(button("btn-neutral", t("music.site.connect"), connect), "music connect"));
    return [node];
  }
  const said = problem && problem !== "over" && !loading ? [el("p", `clean-none${list ? " tone-amber" : ""}`, t(`music.site.${problem}`))] : [];
  if (said.length > 0 && problem === "refused") {
    const node = el("div", "clean-row music-allow");
    const why = el("p", undefined, t("music.site.refused"));
    if (site.said) why.append(el("small", undefined, t("music.site.said", site.said)));
    node.append(why, keepFocus(button("btn-neutral", t("music.site.change"), connect), "music connect"));
    said.splice(0, 1, node);
  }
  if (!list) return [title(t("music.site.list")), ...(loading ? [el("p", "clean-none", t("music.site.reading"))] : said.length > 0 ? said : [el("p", "clean-none", t("music.site.none"))])];
  const head = title("");
  const name = el("span", "music-list-name", `${t(`music.site.${list.kind}`)}${list.name ? ` · ${list.name}` : ""} · ${t("music.site.songs", list.total)}`);
  head.append(name, keepFocus(button("btn-neutral", t("music.site.see"), () => void api.musicApp("list").catch(() => { /* Nothing opened. */ })), "music list"));
  const left = list.total - list.read;
  const more = left > 0 && !loading ? [keepFocus(button("btn-neutral music-more", t("music.site.more", left), () => readList(true)), "music more")] : [];
  return [head, songs(list), ...said, ...more];
}

/** Its songs, built once for each list: hundreds of them, and the island draws itself often. */
let built: { list: MusicList; node: HTMLElement; rows: HTMLButtonElement[] } | null = null;
/** Where it was, and the song the keys were on, as it was taken out to be drawn again. */
let scrolled = 0;
let hadKeys: HTMLElement | null = null;
/** The song last brought in sight. */
let inSight = "";

function songs(list: MusicList): HTMLElement {
  const old = built?.list.uri === list.uri ? built : null;
  const keysAt = old?.rows.findIndex((row) => row === document.activeElement) ?? -1;
  const keysOn = old?.list.songs[keysAt]?.id;
  if (built?.list !== list) {
    const node = el("div", "music-list music-songs");
    const rows = list.songs.map((track, i) => {
      const row = button("music-one", "", () => ask({ do: "track", id: track.id, list: list.uri }));
      row.append(el("i", undefined, String(i + 1)), el("b", undefined, track.name), el("small", undefined, track.artist), el("span", undefined, track.ms > 0 ? time(track.ms) : ""));
      row.disabled = track.id === "";
      row.title = track.id ? said(track) : t("music.site.yours");
      return row;
    });
    node.append(...rows);
    // One stop for Tab; the arrows go from song to song.
    node.addEventListener("keydown", (event) => {
      const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
      if (!step) return;
      event.preventDefault();
      const open = rows.filter((row) => !row.disabled);
      open[open.indexOf(document.activeElement as HTMLButtonElement) + step]?.focus();
    });
    // More of the same list: it stays where it was.
    if (built?.node.isConnected && built.list.uri === list.uri) scrolled = built.node.scrollTop;
    else scrolled = 0;
    built = { list, node, rows };
  }
  const { node, rows } = built;
  if (node.isConnected) scrolled = node.scrollTop;
  // On the song they were on, wherever it went.
  hadKeys = (keysOn && (list.songs[keysAt]?.id === keysOn ? rows[keysAt] : rows[list.songs.findIndex((one) => one.id === keysOn)])) || null;
  const on = songOn(list);
  // A file of yours cannot take the keys: then, the first that can.
  const stop = rows[on] && !rows[on].disabled ? on : rows.findIndex((row) => !row.disabled);
  for (const [i, row] of rows.entries()) {
    if (i === on) row.setAttribute("aria-current", "true");
    else row.removeAttribute("aria-current");
    row.tabIndex = i === stop ? 0 : -1;
  }
  return node;
}

/** Where the song on now is. Another edition of it plays under another id: then, by its name and length. */
function songOn(list: MusicList): number {
  const { track } = view.now;
  if (!track) return -1;
  const same = list.songs.findIndex((one) => one.id !== "" && one.id === track.id);
  return same >= 0 ? same : list.songs.findIndex((one) => one.name === track.name && Math.abs(one.ms - track.ms) < 2000);
}

/** Drawn: the keys back where they were, and a new song in sight, unless it already is. */
function songsDrawn(root: ParentNode | null): void {
  const node = built?.node;
  if (!built || !node || !root?.contains(node)) return void (inSight = "");
  node.scrollTop = scrolled;
  hadKeys?.focus({ preventScroll: true });
  hadKeys = null;
  const row = built.rows[songOn(built.list)];
  const key = `${built.list.uri} ${view.now.track?.id ?? ""}`;
  if (!row || key === inSight) return;
  inSight = key;
  const top = row.offsetTop - node.scrollTop;
  if (top < 0 || top + row.offsetHeight > node.clientHeight) node.scrollTop = row.offsetTop - (node.clientHeight - row.offsetHeight) / 2;
}

/** The last ones since Ferlo opened; a click plays it again. */
function played(): HTMLElement[] {
  if (!view.running || view.played.length === 0) return [];
  const list = el("div", "music-list");
  list.append(...view.played.map((track) => {
    const row = keepFocus(button("music-one", "", () => ask({ do: "track", id: track.id })), `music one ${track.id}`);
    row.append(el("b", undefined, track.name), el("small", undefined, track.artist), el("span", undefined, track.ms > 0 ? time(track.ms) : ""));
    row.title = t("music.playAgain");
    return row;
  }));
  return [title(t("music.played")), list];
}

/** Its memory, and the choices Settings has too. */
function house(): HTMLElement[] {
  const line = el("div", "clean-row");
  line.append(el("b", "music-memory", !view.running ? t("music.closedZero") : view.bytes ? t("music.memory", memory(view.bytes)) : t("music.running")));
  if (view.running) line.append(keepFocus(button("btn-neutral", t("music.quit"), () => void api.musicApp("quit").catch(() => { /* Still open: it shows. */ })), "music quit"));
  const rows = el("div", "kit clean-warn");
  rows.append(choice("window", "music.hidden", !choices.music_window, true), choice("closes", "music.closes", choices.music_closes));
  return [title(t("music.memoryTitle")), line, rows];
}

function choice(what: MusicChoice, text: "music.hidden" | "music.closes", is: boolean, flipped = false): HTMLElement {
  const row = switchRow(t(text), t(`${text}Note`), (on) => void api.musicSet(what, on !== flipped).catch(() => row.control.set(!on)));
  row.control.set(is);
  keepFocus(row.control.el, `music ${what}`);
  return row.root;
}

/** Drawn: the line goes on by itself while a song plays and somebody looks. */
export function musicDrawn(root: ParentNode | null): void {
  songsDrawn(root);
  window.clearInterval(timer);
  const line = root?.querySelector<HTMLInputElement>(".music-place");
  if (!line || !view.now.playing) return;
  timer = window.setInterval(() => {
    if (!line.isConnected) return window.clearInterval(timer);
    if (line.matches(":active")) return;
    line.value = String(position());
    line.dispatchEvent(new Event("input"));
  }, 1000);
}
