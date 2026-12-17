/**
 * The mascot in a window (#244, with the volume of #254), at its moments:
 * in Settings small beside the name, floating on the Overview and in About,
 * asleep on an empty list, smiling at a success, never by an error; big in
 * the opening (#264). It turns its face
 * toward the mouse only while the mouse is in the window, blinks, and a
 * click makes it happy, dizzy or angry, as on the island; asleep, a click
 * startles it. Floating stops with the window hidden or the mascot out of
 * sight (mascot.css); with Reduce motion it stands still and looks ahead.
 */

import { t } from "./i18n";
import { onClick } from "./mascot-ladder";
import { aim, endReaction, type LayerOptions, type Layered, layeredMascot, play, REACTION_MS, showReaction, sulking } from "./mascot-layers";
import type { Mascot } from "./mascots";
import { playSound } from "./sounds";

export type Moment = "brand" | "hero" | "about" | "empty" | "done" | "gallery" | "pill" | "island" | "opening" | "road" | "news";
type Mood = "happy" | "wide" | "dizzy" | "angry" | "asleep";

interface Look extends LayerOptions {
  /** A click makes it react. */
  poke: boolean;
  /** It looks at the mouse. */
  follow: boolean;
  mood?: Mood;
}

const LOOK: Record<Moment, Look> = {
  brand: { w: 44, turn: 0.8, poke: true, follow: true },
  hero: { w: 92, float: "always", floatPx: 4, floatS: 4.2, turn: 0.7, shine: true, shadow: true, poke: true, follow: true },
  about: { w: 120, float: "always", floatPx: 7, shine: true, shadow: true, poke: true, follow: true },
  empty: { w: 64, float: "always", floatPx: 1.5, floatS: 5.2, turn: 0.6, gray: true, poke: true, follow: true, mood: "asleep" },
  done: { w: 52, float: "always", floatPx: 2.5, turn: 0.8, poke: true, follow: true, mood: "happy" },
  gallery: { w: 40, poke: false, follow: false },
  pill: { w: 26, island: true, turn: 0.8, poke: false, follow: false },
  island: { w: 30, island: true, float: "near", floatPx: 1, turn: 0.8, poke: true, follow: true },
  opening: { w: 168, float: "always", floatPx: 6, floatS: 3.6, shine: true, shadow: true, poke: true, follow: true },
  // At the wheel of the update's car (#265): it looks ahead, down the road.
  road: { w: 48, turn: 0.5, poke: false, follow: false },
  // What's new (#265): smiling over the list.
  news: { w: 46, turn: 0.7, poke: true, follow: true, mood: "happy" },
};

interface Live {
  host: HTMLElement;
  look: Look;
  /** A fixed mascot (a gallery's); otherwise the user's pick. */
  own: Mascot | null;
  l: Layered | null;
  /** Where it looks: the 5 × 3 steps of the island, or a fixed gaze. */
  step: [number, number];
  gaze: [number, number] | null;
  near: boolean;
  base: Mood | null;
  mood: Mood | null;
  clicks: number[];
  moodTimer: number | undefined;
  sleepTimer: number | undefined;
}

const all: Live[] = [];
let picked: Mascot = "sticker";
const calm = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
// The same spreads as the island's eyes (cortex-core/src/gaze.rs).
const SPREAD_X = 260;
const SPREAD_Y = 200;
const NEAR = 120;
const BLINK_MS = 120;

/** Out of sight (scrolled away): its floating stops. */
const seen = new IntersectionObserver((entries) => {
  for (const entry of entries) entry.target.classList.toggle("paused", !entry.isIntersecting);
});

function draw(live: Live): void {
  if (live.l) {
    endReaction(live.l);
    seen.unobserve(live.l.root);
  }
  const mascot = live.own ?? picked;
  live.l = layeredMascot(mascot, live.look, "m-moment");
  live.host.replaceChildren(live.l?.root ?? Object.assign(document.createElement("span"), { className: "m-none" }));
  if (live.l) seen.observe(live.l.root);
  paint(live);
}

/** The mood's lids and brows, and where it looks. */
function paint(live: Live): void {
  const root = live.l?.root;
  if (!root) return;
  for (const mood of ["happy", "wide", "dizzy", "angry", "asleep"] as const) root.classList.toggle(mood, live.mood === mood);
  root.classList.toggle("near", live.near && live.mood !== "asleep");
  // Dizzy, its eyes roll on their own (mascot.css).
  if (live.mood === "dizzy") return;
  // With Reduce motion only the island's eyes still look, as on the island.
  const still = calm();
  const [x, y] = live.mood === "asleep" ? [0, 0.5] : still && !live.look.island ? [0, 0] : live.gaze ?? live.step;
  aim(live.l!, x, y, { turn: !still, mood: live.mood !== null && live.mood !== "asleep" });
}

function feel(live: Live, mood: Mood | null, ms?: number, after: Mood | null = live.base): void {
  window.clearTimeout(live.moodTimer);
  live.mood = mood;
  paint(live);
  if (ms) {
    live.moodTimer = window.setTimeout(() => {
      live.mood = after;
      paint(live);
    }, ms);
  }
}

function poke(live: Live): void {
  if (!live.l) return;
  const now = Date.now();
  const { reaction, clicks } = onClick(live.clicks, now, { asleep: live.mood === "asleep", dizzy: live.mood === "dizzy", sulking: sulking(live.l) });
  live.clicks = clicks;
  if (!reaction) return;
  showReaction(live.l, reaction, calm(), () => { live.clicks = []; });
  playSound(reaction);
  if (reaction !== "startle") {
    feel(live, reaction, REACTION_MS[reaction]);
    return;
  }
  // Woken up: eyes wide, then awake a while, then asleep again if it was.
  feel(live, "wide", REACTION_MS.startle, null);
  window.clearTimeout(live.sleepTimer);
  if (live.base === "asleep") {
    live.sleepTimer = window.setTimeout(() => {
      if (!live.mood) feel(live, "asleep");
    }, 4000);
  }
}

/**
 * The mascot of a moment: the user's pick (drawn again by `setMascot`), or
 * `own` for a gallery's. `gaze` holds its eyes still, as the preview of one
 * reading.
 */
export function momentMascot(moment: Moment, own: Mascot | null = null, gaze: [number, number] | null = null): HTMLElement {
  const look = LOOK[moment];
  const host = document.createElement(look.poke ? "button" : "span");
  host.className = `m-host m-host-${moment}`;
  if (host instanceof HTMLButtonElement) {
    host.type = "button";
    host.setAttribute("aria-label", t("settings.mascotPoke"));
  } else {
    host.setAttribute("aria-hidden", "true");
  }
  const live: Live = { host, look, own, l: null, step: [0, 0], gaze, near: false, base: look.mood ?? null, mood: look.mood ?? null, clicks: [], moodTimer: undefined, sleepTimer: undefined };
  if (look.poke) {
    host.addEventListener("click", (event) => {
      event.stopPropagation();
      poke(live);
    });
  }
  all.push(live);
  if (!blinking) blinkSoon();
  draw(live);
  return host;
}

/** The user picked another mascot: every moment drawn again with it. */
export function setMascot(mascot: Mascot): void {
  if (mascot === picked) return;
  picked = mascot;
  for (const live of all) if (!live.own) draw(live);
}

/** At rest, smiling (all done) or not. */
export const setHappy = (host: HTMLElement, happy: boolean): void => setBase(host, happy ? "happy" : null);

/** Its mood at rest: smiling (all done), eyes wide (the road's car stopped, #265), or none. */
export function setBase(host: HTMLElement, mood: "happy" | "wide" | null): void {
  const live = all.find((l) => l.host === host);
  if (!live || live.base === mood) return;
  live.base = mood;
  if (!live.l?.reaction) feel(live, live.base);
}

/** A smile with its heart that no click asked for: no sound (the opening's arrival, under its chord). */
export function smile(host: HTMLElement): void {
  const live = all.find((l) => l.host === host);
  if (!live?.l) return;
  showReaction(live.l, "happy", calm());
  feel(live, "happy", REACTION_MS.happy);
}

/** A hop of the whole mascot: the opening's way out. */
export function hop(host: HTMLElement): void {
  const live = all.find((l) => l.host === host);
  if (live?.l && !calm()) play(live.l, "hop");
}

/** Another width (the island's preview of each size). */
export function resize(host: HTMLElement, width: number): void {
  const live = all.find((l) => l.host === host);
  if (!live || live.look.w === width) return;
  live.look = { ...live.look, w: width };
  draw(live);
}

// ---- The mouse, only inside the window --------------------------------------
let mouse: { x: number; y: number } | null = null;
let queued = false;

function look(): void {
  queued = false;
  for (const live of all) {
    if (!live.look.follow || live.gaze || !live.l) continue;
    const box = live.l.root.getBoundingClientRect();
    // On a page not shown: nothing to aim.
    if (box.width === 0) continue;
    const dx = mouse ? mouse.x - (box.left + box.width / 2) : 0;
    const dy = mouse ? mouse.y - (box.top + box.height / 2) : 0;
    const step: [number, number] = [Math.round(Math.tanh(dx / SPREAD_X) * 2) / 2, Math.round(Math.tanh(dy / SPREAD_Y))];
    const near = mouse !== null && Math.hypot(dx, dy) < NEAR;
    if (step[0] === live.step[0] && step[1] === live.step[1] && near === live.near) continue;
    live.step = step;
    live.near = near;
    paint(live);
  }
}

function queue(): void {
  if (queued) return;
  queued = true;
  requestAnimationFrame(look);
}

window.addEventListener("pointermove", (event) => {
  mouse = { x: event.clientX, y: event.clientY };
  queue();
}, { passive: true });
// Out of the window: they look ahead again.
document.documentElement.addEventListener("mouseleave", () => {
  mouse = null;
  queue();
});
window.addEventListener("resize", queue);
document.addEventListener("scroll", queue, { capture: true, passive: true });
/** A page shown: its mascots aim from where they are, and blink again if they had all gone. */
export function lookAgain(): void {
  if (!blinking) blinkSoon();
  queue();
}
/** The ones in `host` are never shown again. */
export function dropMascots(host: HTMLElement): void {
  for (const live of all.filter((one) => host.contains(one.host))) {
    window.clearTimeout(live.moodTimer);
    window.clearTimeout(live.sleepTimer);
    if (live.l) seen.unobserve(live.l.root);
    all.splice(all.indexOf(live), 1);
  }
}

// ---- Blinks, only while the window is seen --------------------------------
// They run while a mascot is on the page: none yet, or none left (What's new
// took the opening's place), means no timer until the next one is drawn.
let blinking = false;
function blinkSoon(): void {
  blinking = true;
  window.setTimeout(() => {
    if (!all.some((live) => live.host.isConnected)) {
      blinking = false;
      return;
    }
    if (!document.hidden) {
      for (const live of all) {
        const root = live.l?.root;
        if (!root?.isConnected || live.mood) continue;
        root.classList.add("blink");
        window.setTimeout(() => root.classList.remove("blink"), BLINK_MS);
      }
    }
    blinkSoon();
  }, 2500 + Math.random() * 3500);
}

document.addEventListener("visibilitychange", () => document.body.classList.toggle("hidden-page", document.hidden));
