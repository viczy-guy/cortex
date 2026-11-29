/**
 * The opening (#192): the Earth, a flight straight ahead, and the mascot
 * landing with the others behind it; after an update, a parcel it springs out
 * of. It then waits for a click, a minute at most, and never takes the
 * keyboard. The scene is the markup in `splash.html`; its times are in
 * `splash.css`, and the Aurora sound follows them.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type IslandPosition } from "../shared/ipc";
import { type Mascot, mascotName } from "../shared/mascots";
import { playSound, stopSound } from "../shared/sounds";

/** The mascots drawn as stickers (`cast-*` in splash.html): one leads, the others follow. */
const CAST = ["sticker", "bandana", "bolt", "ferret", "pixel", "neon", "cursor", "monogram", "firefly"] as const satisfies readonly Mascot[];
type Member = (typeof CAST)[number];
/** Where each follower stands, across the scene's 460 points. */
const SPOTS = [24, 68, 112, 156, 304, 348, 392, 436];
/** When the animation has shown its buttons (splash.css), and the short one after an update. */
const PLAY_MS = 7300;
const PLAY_UPDATED_MS = 3600;
/** How long it waits for a click: `OPENING_WAIT_SECS` in src-tauri/src/main.rs. */
const WAIT_MS = 60_000;
/** The hop, then the scene shrinking toward the island (splash.css). */
const HOP_MS = 380;
const FLY_MS = 700;
/** Toward the island: where the scene goes as it shrinks. */
const FLY: Record<IslandPosition, [string, string]> = {
  top: ["0px", "-140px"],
  left: ["-215px", "0px"],
  right: ["215px", "0px"],
  "bottom-left": ["-215px", "140px"],
  "bottom-right": ["215px", "140px"],
};

export interface Opening {
  /** After an update: the parcel, and the offer to see what is new. */
  updated: boolean;
  /** The island's mascot; one that has no sticker leaves the Sticker in front, and stays the island's. */
  mascot: Mascot | null;
  position: IslandPosition;
  /** Off, or unknown: a silent opening. */
  sound: boolean;
  /** A click on a follower makes it the island's mascot (#194). */
  swap: boolean;
  /** The opening is turned off (#194): after an update, its last frame at once. */
  still: boolean;
  /** Opens What's new in this window; `null` with nothing to show. */
  news: (() => void) | null;
}

const stamp = (id: string): DocumentFragment | null => {
  const template = document.getElementById(id);
  return template instanceof HTMLTemplateElement ? template.content.cloneNode(true) as DocumentFragment : null;
};

function layer(className: string, ...templates: string[]): HTMLElement {
  const node = el("div", className);
  node.setAttribute("aria-hidden", "true");
  for (const id of templates) node.append(stamp(id) ?? "");
  return node;
}

export function opening(root: HTMLElement, { updated, mascot, position, sound, swap, still, news }: Opening): void {
  const calm = still || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  let lead: Member = CAST.find((member) => member === mascot) ?? "sticker";
  let timer: number | undefined;
  let leaving = false;
  const ring = (kind: Parameters<typeof playSound>[0]): void => {
    if (sound) playSound(kind, true);
  };

  const sky = el("div", "sky");
  sky.setAttribute("aria-hidden", "true");
  sky.append(layer("back", "opening-back"), layer("fly", "opening-fly"), layer("brand", "opening-brand"), layer("white"));
  const cast = el("div", "cast");
  const acts = el("div", "acts");
  const go = (): HTMLButtonElement => button("st go", t("opening.work"), work);
  if (updated && news) acts.append(button("st", t("opening.later"), work), button("st go", t("opening.see"), show));
  else if (news && !updated) acts.append(button("st", t("opening.news"), show), go());
  else acts.append(go());
  const bubble = el("div", "bubble", updated ? t(news ? "opening.updated" : "splash.updated") : t("opening.today"));
  // Not there yet for the eye: not there for a pointer or a screen reader either.
  cast.inert = true;
  acts.inert = true;

  root.className = `opening${updated ? " upd" : ""}${still ? " still" : ""}`;
  const [x, y] = FLY[position];
  root.style.setProperty("--fly-x", x);
  root.style.setProperty("--fly-y", y);
  root.replaceChildren(sky, layer("ring"), bubble, cast, acts);
  if (updated) root.append(layer("box", "opening-box"), el("div", "badge", t("opening.new")));
  else root.prepend(layer("world", "opening-world"));
  if (!updated && swap) root.append(el("p", "hint", t("opening.hint")));
  draw(false);

  // A click during the animation skips to its last frame.
  root.addEventListener("click", () => {
    if (!root.classList.contains("play")) return;
    stopSound();
    rest();
  });
  cast.addEventListener("click", (event) => {
    const pick = event.target instanceof Element ? event.target.closest<HTMLElement>(".fol") : null;
    const member = CAST.find((id) => id === pick?.dataset.id);
    if (!member || leaving || !root.classList.contains("rest")) return;
    // It comes forward once the island took it: the two never disagree.
    api.islandSetMascot(member).then(() => {
      if (leaving) return;
      lead = member;
      draw(true);
      ring("swap");
    }).catch(() => { /* Only a look: it stays as it was. */ });
  });

  // Rust closes a page that never answers after 10 s: this one waits longer.
  api.splashWaits().catch(() => { /* Its fallback closes the window sooner. */ });
  if (calm) rest();
  else {
    root.classList.add("play");
    ring(updated ? "arrival" : "opening");
    timer = window.setTimeout(rest, updated ? PLAY_UPDATED_MS : PLAY_MS);
  }

  /** The one in front and the others behind it, each a button that brings it forward. */
  function draw(swap: boolean): void {
    const front = el("div", swap ? "lead swap" : "lead");
    front.append(stamp(`cast-${lead}`) ?? "");
    const others = CAST.filter((member) => member !== lead).map((member, i) => {
      const follower = el("button", "fol");
      follower.type = "button";
      follower.dataset.id = member;
      follower.title = mascotName(member);
      follower.setAttribute("aria-label", t("opening.choose", mascotName(member)));
      follower.style.left = `${SPOTS[i]}px`;
      follower.style.setProperty("--i", String(i));
      follower.append(stamp(`cast-${member}`) ?? "");
      return follower;
    });
    cast.replaceChildren(front, ...others);
  }

  function rest(): void {
    window.clearTimeout(timer);
    root.classList.remove("play");
    root.classList.add("rest");
    cast.inert = !swap;
    acts.inert = false;
    timer = window.setTimeout(work, WAIT_MS);
  }

  /** What's new takes the window over, with its own buttons. */
  function show(): void {
    if (leaving || !news) return;
    window.clearTimeout(timer);
    stopSound();
    root.removeAttribute("style");
    news();
  }

  /** "Time to work!": a hop, the scene shrinks toward the island, and the island arrives. */
  function work(): void {
    if (leaving) return;
    leaving = true;
    window.clearTimeout(timer);
    cast.inert = true;
    acts.inert = true;
    const done = (): void => {
      api.splashDone(!calm).catch(() => { /* Rust closes the splash if IPC fails. */ });
    };
    if (calm) return done();
    root.classList.add("happy");
    ring("done");
    window.setTimeout(() => root.classList.add("closing"), HOP_MS);
    window.setTimeout(done, HOP_MS + FLY_MS);
  }
}
