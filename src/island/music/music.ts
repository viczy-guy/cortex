/**
 * Music (#314): the Spotify already on the Mac, shown and controlled. View
 * helpers only: what plays, and what is asked of Spotify, are Rust's. The
 * Mac asks whether Ferlo may, on the first click.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type IslandPrefs, type MusicAsk, type MusicChoice, type MusicSite, type MusicTrack, type MusicView, REPEATS, type RollSong } from "../../shared/ipc";
import { segmented, switchRow } from "../../shared/ui/kit";
import { memory } from "../cleanup/cleanup";
import { keepFocus } from "../history/history";
import { sectionIcon } from "../side/side";
import { artDrawn, artNode, artTo, glowNode } from "./art";
import { artBefore, picture, rollBack, rollDrawn, rollLeft, rollNode, rollOpened, rollTo, setRoll, smallCover, time, whenCoverComes } from "./roll";

type Choices = Pick<IslandPrefs, "music" | "music_bars" | "music_window" | "music_closes">;
let choices: Choices = { music: true, music_bars: true, music_window: false, music_closes: false };
let view: MusicView = { installed: false, running: false, access: "ask", silent: false, opening: false, now: { playing: false, track: null, position: 0, at: 0 }, volume: null, shuffle: null, repeat: "off", cover: null, cover_of: null, played: [], skipped: [], bytes: null };
/** What Rust told last; `view` is it with the play or pause just clicked. */
let told = view;
/** Play or pause shows on the click (#316), until Spotify says so or the moment passes. */
let wanted: { playing: boolean; position: number; at: number; until: number } | null = null;
const WANTED_MS = 3000;
const shown = (): MusicView => (wanted ? { ...told, now: { ...told.now, playing: wanted.playing, position: wanted.position, at: wanted.at } } : told);
/** What comes next, from Spotify's site, once you signed in there (#315). */
let site: MusicSite = { client: null, link: "off", list: null, roll: { songs: [], at: null }, again: false, loading: false, problem: null, said: null };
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
  told = now;
  // Closed, refused or another song meanwhile: what it tells stands.
  if (wanted && (now.now.playing === wanted.playing || Date.now() > wanted.until || !now.running || now.access !== "allowed" || other)) wanted = null;
  view = shown();
  if (!seen || !other || !now.now.track) return;
  window.clearTimeout(asking);
  asking = window.setTimeout(() => readList(false), TOLD_MS);
}
/** The same order told again is the one already drawn. */
export function setMusicSite(now: MusicSite): void {
  if (JSON.stringify(now.roll) !== JSON.stringify(site.roll)) setRoll(now.roll);
  site = now;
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
  rollOpened();
  void api.musicLook().catch(() => { /* It shows what it had. */ });
  readList(false);
}

/** A song was just asked for: Spotify takes the window's focus for a moment. */
let pickedAt = 0;
export const musicPicked = (): boolean => Date.now() - pickedAt < 4000;

/** Asks it; refused by the Mac before, its section says how to let it. */
function ask(what: MusicAsk, go?: () => void): void {
  // The Mac is asking you, or it is on its way: pressed again, it would do it twice.
  if (view.access === "asking" || view.opening) return;
  if (view.access === "denied" && go) return go();
  failed = null;
  if (what.do === "track") pickedAt = Date.now();
  if ((what.do === "play" || what.do === "pause") && view.access === "allowed" && view.running && view.now.track) want(what.do === "play");
  // Another order: what comes next is read again.
  if (what.do === "shuffle" || what.do === "repeat") {
    window.clearTimeout(asking);
    asking = window.setTimeout(() => readList(false), TOLD_MS);
  }
  void api.musicDo(what).catch((reason: unknown) => {
    failed = fromRust(String(reason));
    if (wanted) unwant();
  });
}

function want(playing: boolean): void {
  const at = Date.now();
  wanted = { playing, position: position(), at, until: at + WANTED_MS };
  view = shown();
  redraw();
  // Spotify said nothing that agrees: what it told last shows again.
  window.setTimeout(() => {
    if (wanted && Date.now() > wanted.until) unwant();
  }, WANTED_MS + 50);
}
function unwant(): void {
  wanted = null;
  view = shown();
  redraw();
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
  if (view.cover && view.now.track) node.append(picture(view.cover));
  else node.append(sectionIcon("music"));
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

let redraw: () => void = () => { /* Given once. */ };
/** `draw`: the island again, as a click on play or pause shows at once. */
export function whenMusicChanges(draw: () => void): void {
  redraw = draw;
}

/** `connect`: where you sign in for what comes next. */
export function musicItems(connect: () => void): HTMLElement[] {
  const top = el("div", "main-head");
  const about = el("div");
  about.append(el("h2", undefined, t("tabs.music")), el("p", undefined, t("side.about.music")));
  top.append(about);
  if (view.running) top.append(keepFocus(button("btn-neutral clean-again", t("music.window"), () => void api.musicApp("open").catch(() => { /* Nothing opened. */ })), "music window"));
  // First: the player's cover leaves from its place in the list.
  const coming = next(connect);
  return [top, player(), ...allowance(), ...(failed ? [el("p", "clean-none tone-red", failed)] : []), ...coming, ...order(), ...house()];
}

/** The small cover while the larger one is on its way; with none, the last song's stays until it comes. */
function drawArt(): void {
  const { track } = view.now;
  if (!track) return artTo("", null, undefined, () => sectionIcon("music"));
  const here = smallCover(track);
  const its = view.cover_of === track.id;
  if (!its && !here && view.access === "allowed" && artNode().hasChildNodes()) return;
  artTo(track.id || track.name, (its && view.cover) || here, artBefore(), () => sectionIcon("music"));
}
whenCoverComes(drawArt);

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
  drawArt();
  node.append(glowNode(), artNode(), side);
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

/** What played and what comes next (#315); before you signed in, the way to it. */
function next(connect: () => void): HTMLElement[] {
  if (!view.running) return [];
  const { list, loading, problem } = site;
  if (site.link !== "on") {
    return [offer(t(site.link === "entering" ? "music.site.enteringNote" : problem === "over" ? "music.site.over" : "music.site.offer"), "music.site.connect", connect), ...played()];
  }
  const there = rollTo(view.now.track, view.now.playing, pick, view.skipped);
  const rest: HTMLElement[] = site.again ? [offer(t("music.roll.again"), "music.site.enter", enterAgain)] : [];
  // Of no list, or of one it does not tell: no matter, with what comes next there.
  if (!loading && problem && problem !== "over" && !(there && (problem === "single" || problem === "own"))) {
    if (problem === "refused") rest.push(offer(t("music.site.refused"), "music.site.change", connect, site.said && t("music.site.said", site.said)));
    else rest.push(el("p", `clean-none${there ? " tone-amber" : ""}`, t(`music.site.${problem}`)));
  }
  if (!there) return [title(t("music.roll.title")), ...(rest.length > 0 ? rest : [el("p", "clean-none", t(loading ? "music.site.reading" : "music.site.none"))]), ...played()];
  const head = title("");
  const unread = list ? list.total - list.read : 0;
  const left = rollLeft();
  const name = [t("music.roll.title"), list ? list.name ?? t(`music.site.${list.kind}`) : t("music.roll.spotify"), left ? t("music.roll.left", left + unread) : ""];
  head.classList.add("roll-head");
  head.append(el("span", "music-list-name", name.filter(Boolean).join(" · ")), rollBack());
  if (list) head.append(keepFocus(button("btn-neutral", t("music.site.see"), () => void api.musicApp("list").catch(() => { /* Nothing opened. */ })), "music list"));
  const more = unread > 0 && !loading ? [keepFocus(button("btn-neutral music-more", t("music.site.more", unread), () => readList(true)), "music more")] : [];
  return [head, rollNode(), ...rest, ...more];
}

/** A line with what to do about it. */
function offer(text: string, label: "music.site.connect" | "music.site.enter" | "music.site.change", go: () => void, small: string | null = null): HTMLElement {
  const node = el("div", "clean-row music-allow");
  const why = el("p", undefined, text);
  if (small) why.append(el("small", undefined, small));
  node.append(why, keepFocus(button("btn-neutral", t(label), go), "music connect"));
  return node;
}

function enterAgain(): void {
  if (!site.client) return;
  failed = null;
  void api.musicEnter(site.client).catch((reason: unknown) => {
    failed = fromRust(String(reason));
    redraw();
  });
}

/** `ahead`: of the song on, `past` times the same one on the way. It pauses or goes on; one that comes next is gone on to, and another is asked for by its name. */
function pick(song: RollSong, ahead: number, past: number): void {
  if (view.now.track && ahead === 0) ask({ do: view.now.playing ? "pause" : "play" });
  else if (song.by === "skip" && ahead > 0) ask({ do: "skip", to: song.id, by: Math.min(ahead, 20), past });
  else if (song.by === "list" && site.list) ask({ do: "track", id: song.id, list: site.list.uri });
  else ask({ do: "track", id: song.id });
}

/** The last ones since Ferlo opened; a click plays it again. */
function played(): HTMLElement[] {
  if (!view.running || view.played.length === 0) return [];
  const list = el("div", "music-list");
  list.append(...view.played.map((track) => {
    const row = keepFocus(button(`music-one${view.skipped.includes(track.id) ? " music-one--skipped" : ""}`, "", () => ask({ do: "track", id: track.id })), `music one ${track.id}`);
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
export function musicDrawn(root: ParentNode | null, away: boolean): void {
  artDrawn(root, away);
  rollDrawn(root, away);
  window.clearInterval(timer);
  const line = root?.querySelector<HTMLInputElement>(".music-place");
  if (away || !line || !view.now.playing) return;
  timer = window.setInterval(() => {
    if (!line.isConnected) return window.clearInterval(timer);
    if (line.matches(":active")) return;
    line.value = String(position());
    line.dispatchEvent(new Event("input"));
  }, 1000);
}
