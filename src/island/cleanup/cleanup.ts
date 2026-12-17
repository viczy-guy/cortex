/**
 * Cleaning (#310): the disk and the memory, each a way into its own part
 * (#312); what you mark to go, and the questions before it does. View helpers only: what may be listed,
 * marked or stopped, and the cleaning itself, are Rust's.
 */

import { button, el } from "../../shared/dom";
import { fromRust, language, t } from "../../shared/i18n";
import { api, type Cleaned, type CleanupFolder, type CleanupView, type CleanupWarning, type IslandPrefs } from "../../shared/ipc";
import { switchRow } from "../../shared/ui/kit";
import { waited } from "../github/reviews";
import { focusOnDraw, keepFocus } from "../history/history";
import { sectionIcon } from "../side/side";
import { chosen, type Chosen, cleanable, DOCKER, forGood, isNothing, isPicked, marks, size, sum, TRASH } from "./choice";

type Kind = CleanupFolder["kind"];
const DEV: readonly Kind[] = ["xcode", "rust", "node", "downloaded"];

let view: CleanupView = { turn: 0, mac: false, measuring: false, measured: false, disk: null, memory: null, left: [], apps: [], folders: [], unread: null, docker: null, trash: null, downloads: null, warnings: { memory: false, disk: false, left: [] } };
type Tab = "disk" | "memory";
let tab: Tab = "disk";
type Choices = Pick<IslandPrefs, "warn_memory" | "warn_disk" | "warn_left" | "warn_disk_under">;
let choices: Choices = { warn_memory: true, warn_disk: true, warn_left: false, warn_disk_under: 20 };
const picks = new Map<string, boolean>();
const unfolded = new Set<Kind>();
/** What you are asked about: first what goes, then, again, what is gone for good. */
let asking: { what: Chosen; sure: boolean } | null = null;
let cleaning = false;
/** What became of it, until you put it away. */
let done: Cleaned | "failed" | null = null;
/** Asked to end or to quit: on its way, or still there. */
const ending = new Map<number, "asked" | "stayed">();
let looking: "asked" | "refused" | null = null;

export function setCleanup(now: CleanupView): void {
  if (now.turn < view.turn) return;
  view = now;
  const there = new Set([...now.left, ...now.apps].map((one) => one.pid));
  for (const [pid, state] of ending) if (state === "stayed" && !there.has(pid)) ending.delete(pid);
}

/** Whether one changed. */
export function setCleanupPrefs({ warn_memory, warn_disk, warn_left, warn_disk_under }: Choices): boolean {
  const before = JSON.stringify(choices);
  choices = { warn_memory, warn_disk, warn_left, warn_disk_under };
  return JSON.stringify(choices) !== before;
}

const locale = (): string => (language() === "pt" ? "pt-BR" : "en-US");
const space = (bytes: number): string => size(bytes, 1000, locale());
const ago = (ms: number): string => waited(new Date(ms).toISOString());
export const memory = (bytes: number): string => size(bytes, 1024, locale());

/** Its section opened: the programs are looked at again, and the folders when it is time. */
export function cleanupOpened(): void {
  asking = null;
  void api.cleanupLook(false).catch(() => { /* It shows what it had. */ });
}

/** The part a warning is about, before its section opens. */
export function cleanupTab(about: CleanupWarning): void {
  tab = about === "disk" ? "disk" : "memory";
}

/** A warning that stands, as a line: what, and one thing to know. */
export interface Warned {
  about: CleanupWarning;
  title: string;
  small: string;
}

export function cleanupWarned(): Warned[] {
  const { memory: short, disk: full, left } = view.warnings;
  const all: Warned[] = [];
  if (short) {
    const most = view.apps[0];
    all.push({ about: "memory", title: t("cleanup.told.memory"), small: most ? t("cleanup.told.memoryBy", most.name, memory(most.bytes)) : t("cleanup.told.memoryWhy") });
  }
  if (full) {
    const free = t("cleanup.free", space(view.disk?.free ?? 0));
    const most = cleanable(view);
    all.push({ about: "disk", title: t("cleanup.told.disk"), small: view.measured && most > 0 ? t("cleanup.told.diskUpTo", free, space(most)) : free });
  }
  const running = view.left.filter((one) => left.includes(one.pid));
  const first = running[0];
  if (first) all.push({ about: "left", title: t("cleanup.told.left"), small: [named(first), memory(first.bytes), ...(running.length > 1 ? [t("cleanup.told.more", running.length - 1)] : [])].join(" · ") });
  return all;
}

/** Its line, on the pill, in the peek and on Home. */
export function warnedLine({ title, small }: Warned): HTMLElement[] {
  const sign = el("span", "say-sign");
  sign.append(sectionIcon("cleanup"));
  const text = el("span", "say-text");
  text.append(el("b", undefined, title), el("small", undefined, small));
  return [sign, text];
}

/** What is marked, for the sidebar; none before it was measured. */
export function cleanupSays(): string | undefined {
  const { bytes } = chosen(view, picks);
  return view.measured && bytes > 0 ? space(bytes) : undefined;
}

/** Esc: the question goes first. */
export function cleanupEscape(): boolean {
  if (!asking) return false;
  asking = null;
  focusOnDraw("cleanup ask");
  return true;
}

export function cleanupItems(redraw: () => void): HTMLElement[] {
  // Only a Mac says its memory and its programs.
  if (tab === "memory" && view.mac) return [head(), ...tiles(redraw), ...memoryItems(redraw)];
  const of = (kind: Kind): CleanupFolder[] => view.folders.filter((folder) => folder.kind === kind);
  const dev = [...DEV.flatMap((kind) => group(kind, of(kind), redraw)), ...(view.docker === null ? [] : [gone(DOCKER, view.docker, redraw)])];
  const system = [...group("apps", of("apps"), redraw), ...(view.mac ? [gone(TRASH, view.trash, redraw)] : []), downloads(redraw)];
  const waits = view.unread ? el("p", "clean-none clean-unread", fromRust(view.unread)) : el("p", "clean-none", t(view.measured ? "cleanup.clean" : "cleanup.measuring"));
  return [
    head(),
    ...tiles(redraw),
    title(t("cleanup.dev")),
    ...(view.unread ? [waits] : []),
    ...(dev.length > 0 || view.unread ? dev : [waits]),
    title(t("cleanup.system")),
    ...system,
    ...(view.disk ? warnings("disk") : []),
    foot(redraw),
  ];
}

/** What the agents left running, and every open app. */
function memoryItems(redraw: () => void): HTMLElement[] {
  const none = (): HTMLElement => el("p", "clean-none", t(view.memory ? "cleanup.leftNone" : "cleanup.measuring"));
  const most = view.apps[0]?.bytes ?? 0;
  return [
    title(t("cleanup.left", view.left.length)),
    ...(view.left.length > 0 ? view.left.map((one) => leftRow(one, redraw)) : [none()]),
    ...(view.apps.length > 0 ? [title(t("cleanup.apps", view.apps.length)), ...view.apps.map((one) => appRow(one, most, redraw)), el("p", "clean-hint", t("cleanup.ram"))] : []),
    ...warnings("memory", "left"),
  ];
}

/** Its switches, the same ones Settings has. */
function warnings(...all: CleanupWarning[]): HTMLElement[] {
  const rows = el("div", "kit clean-warn");
  rows.append(...all.map((about) => {
    const note = about === "disk" ? t("cleanup.warn.diskNote", choices.warn_disk_under) : t(`cleanup.warn.${about}Note`);
    const line = switchRow(t(`cleanup.warn.${about}`), note, (on) => void api.cleanupWarn(about, on).catch(() => line.control.set(!on)));
    line.control.set(choices[`warn_${about}`]);
    keepFocus(line.control.el, `cleanup warn ${about}`);
    return line.root;
  }));
  return [title(t("cleanup.warnings")), rows];
}

function head(): HTMLElement {
  const node = el("div", "main-head");
  const words = el("div");
  words.append(el("h2", undefined, t("tabs.cleanup")), el("p", undefined, t(view.mac ? "side.about.cleanup" : "cleanup.aboutDisk")));
  const again = keepFocus(button("btn-neutral clean-again", t(view.measuring ? "cleanup.measuring" : "cleanup.again"), () => void api.cleanupLook(true).catch(() => { /* It shows what it had. */ })), "cleanup again");
  // Not `disabled`, which would lose the keys: the second one does nothing.
  again.setAttribute("aria-disabled", String(view.measuring));
  node.append(words, again);
  return node;
}

const title = (text: string): HTMLElement => el("div", "main-title", text);

interface Tile {
  used: number;
  total: number;
  words: (bytes: number) => string;
  /** How it is, in a word, and its color. */
  side: string;
  tone: string;
  /** At its limit. */
  hot: boolean;
  /** What a click leads to. */
  go: string;
}

/** The disk and the memory, each the way into its part; with no memory to show, only the disk's numbers. */
function tiles(redraw: () => void): HTMLElement[] {
  const { disk, memory: ram } = view;
  const most = cleanable(view);
  const full = disk !== null && disk.free < choices.warn_disk_under * 1e9;
  const of: Record<Tab, Tile | null> = {
    disk: disk && { used: disk.total - disk.free, total: disk.total, words: space, side: t("cleanup.free", space(disk.free)), tone: full ? "tone-amber" : "", hot: full, go: view.measured && most > 0 ? t("cleanup.upTo", space(most)) : t("cleanup.see") },
    memory: ram && { used: ram.used, total: ram.total, words: memory, side: t(`cleanup.pressure.${ram.pressure}`), tone: ram.pressure === "normal" ? "" : "tone-amber", hot: ram.pressure === "critical", go: view.apps.length > 0 ? t("cleanup.appsCount", view.apps.length) : t("cleanup.see") },
  };
  if (!view.mac && !disk) return [];
  const node = el("div", "clean-bars");
  node.append(...(["disk", "memory"] as const).filter((id) => view.mac || id === "disk").map((id) => tile(id, of[id], redraw)));
  return [node];
}

function tile(id: Tab, is: Tile | null, redraw: () => void): HTMLElement {
  const on = tab === id;
  const node = view.mac
    ? keepFocus(button(`clean-bar clean-tile${on ? " clean-tile--on" : ""}${is?.hot ? " clean-tile--hot" : ""}`, "", () => {
        if (on) return;
        // What you were asked about is not in sight any more.
        asking = null;
        tab = id;
        if (id === "memory") void api.cleanupLook(false).catch(() => { /* It shows what it had. */ });
        redraw();
      }), `cleanup tab ${id}`)
    : el("div", "clean-bar");
  if (view.mac) node.setAttribute("aria-pressed", String(on));
  const top = el("span", "clean-bar-top");
  top.append(el("b", undefined, t(`cleanup.${id}`)), el("span", is?.tone, is?.side ?? t("cleanup.measuring")));
  const track = el("span", "clean-track");
  const fill = el("i");
  fill.style.width = `${is ? Math.min(100, (is.used / is.total) * 100) : 0}%`;
  track.append(fill);
  const under = el("small", "clean-bar-under");
  under.append(el("span", undefined, is ? t("cleanup.of", is.words(is.used), is.words(is.total)) : ""));
  if (view.mac && is) under.append(el("b", undefined, `${is.go} ›`));
  node.append(top, track, under);
  return node;
}

function words(name: string, small: string, tone = ""): HTMLElement {
  const node = el("span", "clean-words");
  node.append(el("b", undefined, name), el("small", tone, small));
  return node;
}

/** A row you mark: all of it is the click. */
function markRow(key: string, checked: "all" | "some" | "none", text: HTMLElement, bytes: number | null, toggle: (() => void) | null, redraw: () => void, ...after: HTMLElement[]): HTMLElement {
  const row = el("div", `clean-row${checked === "none" ? "" : " clean-row--on"}`);
  const mark = keepFocus(button("clean-mark", "", () => {
    toggle?.();
    redraw();
  }), `cleanup ${key}`);
  mark.disabled = toggle === null || cleaning;
  mark.setAttribute("role", "checkbox");
  mark.setAttribute("aria-checked", checked === "some" ? "mixed" : String(checked === "all"));
  const box = el("span", "clean-box", checked === "all" ? "✓" : checked === "some" ? "–" : "");
  box.setAttribute("aria-hidden", "true");
  mark.append(box, text);
  if (bytes !== null) mark.append(el("span", "clean-size", space(bytes)));
  row.append(mark, ...after);
  return row;
}

const kindName = (kind: Kind, count: number): string => (kind === "xcode" || kind === "downloaded" ? t(`cleanup.kind.${kind}`) : t(`cleanup.kind.${kind}`, count));

function group(kind: Kind, folders: CleanupFolder[], redraw: () => void): HTMLElement[] {
  if (folders.length === 0) return [];
  const { state, next, free } = marks(folders, picks);
  const busy = folders.length - free.length;
  const toggle = (): void => {
    // Asked about already: what you are asked is what you marked then.
    asking = null;
    for (const folder of free) picks.set(folder.path, next);
  };
  const open = unfolded.has(kind);
  const small = [t(`cleanup.why.${kind}`), ...(busy > 0 ? [t("cleanup.busyCount", busy)] : [])].join(" · ");
  // One folder, always the same: nothing to choose in it.
  if (kind === "xcode" && folders[0]) return [markRow(kind, state, words(kindName(kind, 1), small), sum(folders), free.length > 0 ? toggle : null, redraw, showButton(folders[0]))];
  const fold = keepFocus(button("btn-text clean-fold", `${t(open ? "prs.hideAgain" : "prs.see")} ${open ? "▴" : "▾"}`, () => {
    if (open) unfolded.delete(kind);
    else unfolded.add(kind);
    redraw();
  }), `cleanup fold ${kind}`);
  fold.setAttribute("aria-expanded", String(open));
  fold.setAttribute("aria-label", `${fold.textContent} ${kindName(kind, folders.length)}`);
  const row = markRow(kind, state, words(kindName(kind, folders.length), small), sum(folders), free.length > 0 ? toggle : null, redraw, fold);
  if (!open) return [row];
  const list = el("div", "clean-list");
  list.append(...folders.map((folder) => folderRow(folder, redraw)));
  return [row, list];
}

function folderRow(folder: CleanupFolder, redraw: () => void): HTMLElement {
  const used = folder.busy ? t("cleanup.busy") : folder.used_ms === null ? "" : t("cleanup.used", ago(folder.used_ms));
  const on = isPicked(folder, picks);
  const toggle = (): void => {
    asking = null;
    picks.set(folder.path, !on);
  };
  const text = words(folder.name, [folder.place, used].filter(Boolean).join(" · "));
  text.title = folder.place;
  return markRow(folder.path, on ? "all" : "none", text, folder.bytes, folder.busy ? null : toggle, redraw, showButton(folder));
}

function showButton(folder: CleanupFolder): HTMLElement {
  const show = keepFocus(button("btn-text clean-show", "↗", () => void api.cleanupShow(folder.path).catch(() => { /* Gone from there. */ })), `cleanup show ${folder.path}`);
  show.title = t("cleanup.show");
  show.setAttribute("aria-label", `${t("cleanup.show")}: ${folder.name}`);
  return show;
}

/** What does not go through the Trash: never marked for you. */
function gone(what: typeof DOCKER | typeof TRASH, bytes: number | null, redraw: () => void): HTMLElement {
  const on = picks.get(what) === true;
  const toggle = (): void => {
    asking = null;
    picks.set(what, !on);
  };
  return markRow(what, on ? "all" : "none", words(t(`cleanup.${what}`), t(`cleanup.${what}Why`), "tone-red"), bytes, toggle, redraw);
}

function downloads(redraw: () => void): HTMLElement {
  const old = view.downloads;
  const row = el("div", "clean-row");
  const small = old ? t("cleanup.downloadsCount", old.count) : looking === "refused" ? t("cleanup.downloadsRefused") : t(view.mac ? "cleanup.downloadsAsk" : "cleanup.downloadsWhy");
  row.append(el("span", "clean-space"), words(t("cleanup.downloads"), small));
  if (old) row.append(el("span", "clean-size", space(old.bytes)));
  else {
    const measure = keepFocus(button("btn-neutral clean-act", t(looking === "asked" ? "cleanup.measuring" : "cleanup.measure"), () => {
      if (looking === "asked") return;
      looking = "asked";
      redraw();
      void api.cleanupDownloads().then(() => { looking = null; }, () => { looking = "refused"; }).then(redraw);
    }), "cleanup measure");
    row.append(measure);
  }
  row.append(keepFocus(button("btn-neutral clean-act", `${t("cleanup.open")} ↗`, () => void api.cleanupShow("downloads").catch(() => { /* No such folder. */ })), "cleanup downloads"));
  return row;
}

/** Asks a program to end, or an app to quit, and says when it stays. */
function end(pid: number, ask: (pid: number) => Promise<boolean>, redraw: () => void): void {
  if (ending.get(pid) === "asked") return;
  ending.set(pid, "asked");
  redraw();
  void ask(pid).catch(() => false).then((went) => {
    if (went) ending.delete(pid);
    else ending.set(pid, "stayed");
    redraw();
  });
}

/** "npm run dev · api": what runs, and the folder it works in. */
function named(one: CleanupView["left"][number]): string {
  const folder = one.folder?.split("/").filter(Boolean).at(-1);
  return folder ? `${one.name} · ${folder}` : one.name;
}

function leftRow(one: CleanupView["left"][number], redraw: () => void): HTMLElement {
  const row = el("div", "clean-row");
  const small = ending.get(one.pid) === "stayed"
    ? t("cleanup.stayed")
    : t("cleanup.leftBy", one.agent === "claude" ? "Claude Code" : "Codex", ago(one.since_ms), one.open);
  const text = words(named(one), small, ending.get(one.pid) === "stayed" ? "tone-amber" : "");
  if (one.folder) text.title = one.folder;
  const sign = el("span", "clean-sign", "✻");
  sign.setAttribute("aria-hidden", "true");
  const stop = keepFocus(button("btn-neutral clean-act", t(ending.get(one.pid) === "asked" ? "cleanup.stopping" : "cleanup.stop"), () => end(one.pid, (pid) => api.cleanupStop(pid, one.name), redraw)), `cleanup stop ${one.pid}`);
  stop.setAttribute("aria-label", `${stop.textContent}: ${one.name}`);
  row.append(sign, text, el("span", "clean-size", memory(one.bytes)), stop);
  return row;
}

/** An app, and its memory beside the one that takes the `most`. */
function appRow(one: CleanupView["apps"][number], most: number, redraw: () => void): HTMLElement {
  const row = el("div", "clean-row clean-app");
  const text = el("span", "clean-words");
  text.append(el("b", undefined, one.name));
  if (ending.get(one.pid) === "stayed") text.append(el("small", "tone-amber", t("cleanup.appStayed")));
  const track = el("span", "clean-track");
  const fill = el("i");
  fill.style.width = `${Math.max(3, (one.bytes / most) * 100)}%`;
  track.append(fill);
  row.append(text, track, el("span", "clean-size", memory(one.bytes)));
  if (one.stays) {
    row.append(el("span", "clean-stays", t(`cleanup.stays.${one.stays}`)));
    return row;
  }
  const quit = keepFocus(button("btn-neutral clean-act", t(ending.get(one.pid) === "asked" ? "cleanup.quitting" : "cleanup.quit"), () => end(one.pid, (pid) => api.cleanupQuit(pid, one.name), redraw)), `cleanup quit ${one.pid}`);
  quit.setAttribute("aria-label", `${quit.textContent}: ${one.name}`);
  row.append(quit);
  return row;
}

/** Always in sight: what is marked, the questions, and what became of it. */
function foot(redraw: () => void): HTMLElement {
  const node = el("div", "clean-foot");
  if (done) node.append(doneBox(done, redraw));
  else if (asking) node.append(askBox(asking, redraw));
  else node.append(markedBar(redraw));
  return node;
}

function markedBar(redraw: () => void): HTMLElement {
  const now = chosen(view, picks);
  const node = el("div", "clean-bar clean-marked");
  const say = el("span", "clean-say");
  if (cleaning) say.append(t("cleanup.cleaning"));
  else if (isNothing(now)) say.append(t("cleanup.nothing"));
  else {
    say.append(`${t("cleanup.marked")} `, el("b", undefined, space(now.bytes)), " · ");
    say.append(forGood(now) ? el("span", "tone-red", t("cleanup.hasForGood")) : t("cleanup.toTrash"));
  }
  const clean = keepFocus(button("btn-allow clean-act", t("cleanup.go"), () => {
    asking = { what: now, sure: false };
    focusOnDraw("cleanup cancel");
    redraw();
  }), "cleanup ask");
  clean.disabled = isNothing(now) || cleaning;
  node.append(say, clean);
  return node;
}

function askBox({ what, sure }: { what: Chosen; sure: boolean }, redraw: () => void): HTMLElement {
  const lost = new Intl.ListFormat(locale()).format([...(what.docker ? [t("cleanup.lost.docker")] : []), ...(what.trash ? [t("cleanup.lost.trash")] : [])]);
  const node = el("div", `clean-ask${sure ? " clean-ask--sure" : ""}`);
  node.setAttribute("role", "group");
  const question = sure ? t("cleanup.sure") : t("cleanup.ask", what.folders.length + Number(what.docker) + Number(what.trash), space(what.bytes));
  node.setAttribute("aria-label", question);
  node.append(el("b", undefined, question));
  if (!sure && what.folders.length > 0) {
    const places = el("ul", "clean-places");
    places.append(...what.folders.map((folder) => el("li", undefined, `${folder.place} · ${space(folder.bytes)}`)));
    node.append(places, el("p", undefined, t("cleanup.askTrash")));
  }
  if (lost) node.append(el("p", "tone-red", t(sure ? "cleanup.sureWhy" : "cleanup.askForGood", lost)));
  const row = el("div", "clean-buttons");
  const back = keepFocus(button("btn-neutral clean-act", t("common.cancel"), () => {
    asking = null;
    focusOnDraw("cleanup ask");
    redraw();
  }), "cleanup cancel");
  const again = forGood(what) && !sure;
  const go = keepFocus(button(`${sure ? "btn-deny" : "btn-allow"} clean-act`, t(sure ? "cleanup.sureGo" : again ? "cleanup.next" : "cleanup.move"), () => {
    if (again) {
      asking = { what, sure: true };
      // Twice in the same place is not twice asked: the keys go to Cancel.
      focusOnDraw("cleanup cancel");
      redraw();
    } else clean(what, redraw);
  }), `cleanup go ${sure ? "sure" : ""}`);
  row.append(back, go);
  node.append(row);
  return node;
}

function clean(what: Chosen, redraw: () => void): void {
  asking = null;
  cleaning = true;
  redraw();
  void api.cleanupClean(what.folders.map((folder) => folder.path), what.docker, what.trash).then((now) => {
    done = now;
    // Each time by your own hand: one made again there is another.
    for (const folder of what.folders) picks.delete(folder.path);
    picks.delete(DOCKER);
    picks.delete(TRASH);
  }, () => { done = "failed"; }).then(() => {
    cleaning = false;
    focusOnDraw("cleanup ok");
    redraw();
  });
}

function doneBox(what: Cleaned | "failed", redraw: () => void): HTMLElement {
  const node = el("div", "clean-ask clean-done");
  node.setAttribute("role", "status");
  const lines: [string, string?][] = [];
  if (what === "failed") lines.push([t("cleanup.failed"), "tone-red"]);
  else {
    if (what.trash !== null) lines.push([t(what.trash ? "cleanup.emptied" : "cleanup.notEmptied"), what.trash ? undefined : "tone-amber"]);
    if (what.count > 0) lines.push([t("cleanup.moved", what.count, space(what.bytes))]);
    if (what.docker !== null) lines.push([t(what.docker ? "cleanup.dockerDone" : "cleanup.dockerFailed"), what.docker ? undefined : "tone-amber"]);
    if (what.busy.length > 0) lines.push([t("cleanup.stayedBusy", what.busy.join(", ")), "tone-amber"]);
    if (what.failed.length > 0) lines.push([t("cleanup.notMoved", what.failed.join(", ")), "tone-amber"]);
    if (lines.length === 0) lines.push([t("cleanup.alreadyGone")]);
  }
  node.append(...lines.map(([text, tone], at) => el(at === 0 && !tone ? "b" : "p", tone, text)));
  const row = el("div", "clean-buttons");
  const moved = what !== "failed" && (what.count > 0 || what.trash === false);
  if (moved && view.mac) row.append(keepFocus(button("btn-neutral clean-act", `${t("cleanup.openTrash")} ↗`, () => void api.cleanupShow("trash").catch(() => { /* Nothing to show. */ })), "cleanup trash"));
  row.append(keepFocus(button("btn-neutral clean-act", t("cleanup.ok"), () => {
    done = null;
    // With nothing left marked, Clean takes no keys.
    focusOnDraw(isNothing(chosen(view, picks)) ? "cleanup again" : "cleanup ask");
    redraw();
  }), "cleanup ok"));
  node.append(row);
  return node;
}
