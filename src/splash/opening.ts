/**
 * The opening (#192): an assembly in 3D (#264), the tools Ferlo follows
 * coming in, turning and becoming the user's mascot; after an update, the
 * update's road at dawn (#265), the car coming in and its parcel opening. It
 * then waits for a click, a minute at most, and never takes the keyboard.
 * The assembly's frames are in `timeline.ts`, drawn here one per animation
 * frame; the arrival's times are in `road.css`. The Aurora sound follows
 * both.
 */

import { button, el, shape } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type IslandPosition } from "../shared/ipc";
import { hop, momentMascot, smile } from "../shared/mascot-moments";
import type { Mascot } from "../shared/mascots";
import { playSound, stopSound } from "../shared/sounds";
import { road } from "./road";
import { CENTER, END, type Piece, type Pose, pose, SMILE, SPARKS } from "./timeline";

/** When the animation has shown its buttons, and the arrival's (road.css). */
const PLAY_MS = END * 1000;
const PLAY_ARRIVAL_MS = 3400;
/** The arrival: the mascot smiles as its parcel opens; leaving, the car takes a second (road.css). */
const SMILE_ARRIVAL_MS = 1500;
const CAR_GOES_MS = 1000;
/** How long it waits for a click: `OPENING_WAIT_SECS` in src-tauri/src/windows.rs. */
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
/**
 * The tools on the ring, in order, each a color token and a glyph on a
 * 16-point grid: drawn by us, as the island's icons (#195), no maker's logo.
 * The three agents are the island's own (src/island/notch.ts).
 */
const TOOLS: readonly [color: string, kind: "" | "solid" | "pixel", path: string][] = [
  // GitHub: a pull request.
  ["--tool-github", "", "M4 1.75a1.75 1.75 0 1 1 0 3.5a1.75 1.75 0 1 1 0-3.5zM4 11a1.75 1.75 0 1 1 0 3.5a1.75 1.75 0 1 1 0-3.5zM12 11a1.75 1.75 0 1 1 0 3.5a1.75 1.75 0 1 1 0-3.5zM4 5.25V11M12 11V7a2.5 2.5 0 0 0-2.5-2.5H7M8.5 2.75L6.75 4.5L8.5 6.25"],
  // CI/CD: the loop.
  ["--tool-ci", "", "M8 8C6.6 6.2 5.5 5.25 4.25 5.25a2.75 2.75 0 0 0 0 5.5C5.5 10.75 6.6 9.8 8 8s2.5-2.75 3.75-2.75a2.75 2.75 0 0 1 0 5.5C10.5 10.75 9.4 9.8 8 8z"],
  // Deploy: the cloud with its arrow.
  ["--tool-deploy", "", "M5 12.5H4.25a3 3 0 0 1-.35-5.98A4.25 4.25 0 0 1 12.1 5.7a3.4 3.4 0 0 1-.6 6.8H11M8 14.25V8.5M6 10.25l2-2l2 2"],
  // Atlantis: the plan, + and −.
  ["--tool-atlantis", "", "M2.5 5h5M5 2.5v5M8.5 11h5M11.75 3.25l-7.5 9.5"],
  // The checks.
  ["--tool-checks", "", "M8 1.75a6.25 6.25 0 1 1 0 12.5a6.25 6.25 0 1 1 0-12.5zM5.25 8.1l1.9 1.9l3.6-3.85"],
  ["--agent-claude-code", "pixel", "M2 3h12v8H2zM5 5h1.5v3H5zM9.5 5h1.5v3H9.5zM0 6.5h2v2H0zM14 6.5h2v2h-2zM3 11h1.5v2.5H3zM6 11h1.5v2.5H6zM8.5 11h1.5v2.5H8.5zM11.5 11h1.5v2.5h-1.5z"],
  ["--agent-codex", "", "M4 5.5H12A2.5 2.5 0 0 1 12 10.5H4A2.5 2.5 0 0 1 4 5.5zM8.165 3.286L12.165 10.214A2.5 2.5 0 0 1 7.835 12.714L3.835 5.786A2.5 2.5 0 0 1 8.165 3.286zM12.165 5.786L8.165 12.714A2.5 2.5 0 0 1 3.835 10.214L7.835 3.286A2.5 2.5 0 0 1 12.165 5.786z"],
  ["--agent-gemini", "solid", "M8 2.5C8 6 10 8 13.5 8C10 8 8 10 8 13.5C8 10 6 8 2.5 8C6 8 8 6 8 2.5z"],
];

export interface Opening {
  /** After an update: the road at dawn, and the offer to see what is new. */
  updated: boolean;
  /** The version that came, for the balloon after an update; unknown, it says no number. */
  version: string | null;
  /** The island's mascot. */
  mascot: Mascot | null;
  position: IslandPosition;
  /** Off, or unknown: a silent opening. */
  sound: boolean;
  /** The opening is turned off (#194): after an update, its last frame at once. */
  still: boolean;
  /** Opens What's new in this window; `null` with nothing to show, and on a new install. */
  news: (() => void) | null;
}

/** A scene: its animation runs, it stops on its last frame, it goes (how long it takes, in ms). */
interface Scene {
  play(): void;
  rest(): void;
  leave(): number;
}

export function opening(root: HTMLElement, { updated, version, mascot, position, sound, still, news }: Opening): void {
  const calm = still || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  let timer: number | undefined;
  let leaving = false;
  const ring = (kind: Parameters<typeof playSound>[0]): void => {
    if (sound) playSound(kind, true);
  };

  const acts = el("div", "acts");
  if (updated && news) acts.append(button("", t("opening.later"), work), button("btn-primary", t("opening.see"), show));
  else if (news) acts.append(button("", t("opening.news"), show), button("btn-primary", t("opening.work"), work));
  else acts.append(button("btn-primary", t("opening.work"), work));
  // Not there yet for the eye: not there for a pointer or a screen reader either.
  acts.inert = true;

  const arrived = version ? t(news ? "opening.arrived" : "opening.arrivedWork", version) : t(news ? "opening.updated" : "splash.updated");
  const scene = updated ? arrival(root, mascot, arrived, acts) : assembly(root, mascot, t("opening.today"), acts);
  const [x, y] = FLY[position];
  root.style.setProperty("--fly-x", x);
  root.style.setProperty("--fly-y", y);

  // A click during the animation skips to its last frame.
  root.addEventListener("click", () => {
    if (!root.classList.contains("play")) return;
    stopSound();
    rest();
  });

  // Rust closes a page that never answers after 10 s: this one waits longer.
  api.splashWaits().catch(() => { /* Its fallback closes the window sooner. */ });
  if (calm) rest();
  else {
    root.classList.add("play");
    scene.play();
    ring(updated ? "arrival" : "opening");
    timer = window.setTimeout(rest, updated ? PLAY_ARRIVAL_MS : PLAY_MS);
  }

  function rest(): void {
    window.clearTimeout(timer);
    root.classList.remove("play");
    root.classList.add("rest");
    scene.rest();
    acts.inert = false;
    timer = window.setTimeout(work, WAIT_MS);
  }

  /** What's new takes the window over, with its own buttons, in the look it had (#265 brings the theme). */
  function show(): void {
    if (leaving || !news) return;
    window.clearTimeout(timer);
    stopSound();
    root.removeAttribute("style");
    delete root.dataset.scheme;
    news();
  }

  /** "Time to work!" (or "Not now"): the scene goes, and the island arrives. */
  function work(): void {
    if (leaving) return;
    leaving = true;
    window.clearTimeout(timer);
    acts.inert = true;
    const done = (): void => {
      api.splashDone(!calm).catch(() => { /* Rust closes the splash if IPC fails. */ });
    };
    if (calm) return done();
    ring(updated ? "vrum" : "done");
    window.setTimeout(done, scene.leave());
  }
}

// ---- The assembly (#264): in the windows' look, dark or light as the system --

/** The deploy's rocket, pointing right, its flame at the back. */
const rocketArt = (): SVGElement =>
  shape("svg", { viewBox: "0 0 46 22", "aria-hidden": "true" },
    shape("g", { class: "fire" }, shape("path", { class: "fire-out", d: "M9 7L0 11L9 15Z" }), shape("path", { class: "fire-in", d: "M9 9L4 11L9 13Z" })),
    shape("path", { class: "rocket-trim", d: "M12 6L7 0H13L19 6ZM12 16L7 22H13L19 16Z" }),
    shape("path", { class: "rocket-body", d: "M10 6H30C37 6 42 8.5 45.5 11C42 13.5 37 16 30 16H10A1.5 1.5 0 0 1 8.5 14.5V7.5A1.5 1.5 0 0 1 10 6Z" }),
    shape("path", { class: "rocket-trim", d: "M35 6.9C39.2 7.9 43 9.6 45.5 11C43 12.4 39.2 14.1 35 15.1Z" }),
    shape("circle", { class: "rocket-window", cx: 26, cy: 11, r: 2.7 }));

function assembly(root: HTMLElement, mascot: Mascot | null, text: string, acts: HTMLElement): Scene {
  const piece = (className: string): HTMLElement => {
    const node = el("div", className);
    node.setAttribute("aria-hidden", "true");
    return node;
  };
  const halo = piece("halo");
  const eyes = piece("eyes");
  eyes.append(el("i"), el("i"));
  // Each tile has a face and a back: the thickness shows as it turns.
  const tiles = TOOLS.map(([color, kind, d]) => {
    const tile = piece("tile");
    tile.style.setProperty("--c", `var(${color})`);
    const face = el("i", "tile-face");
    face.append(shape("svg", { viewBox: "0 0 16 16", "aria-hidden": "true" }, shape("path", { class: `glyph ${kind}`, d })));
    tile.append(el("i", "tile-back"), face);
    return tile;
  });
  const trail = el("i", "trail");
  const rocket = piece("rocket");
  rocket.append(trail, rocketArt());
  const flash = piece("flash");
  const wave = piece("wave");
  const sparks = Array.from({ length: SPARKS }, (_, i) => {
    const spark = piece("spark");
    spark.style.setProperty("--c", `var(${TOOLS[i % TOOLS.length]?.[0] ?? "--brand"})`);
    return spark;
  });
  // The island's mascot, any of them; "No mascot" springs out as the Sticker, as it always did here.
  const host = momentMascot("opening", mascot && mascot !== "none" ? mascot : "sticker");
  const hero = el("div", "hero");
  hero.append(host);
  const word = el("div", "word", t("opening.name"));
  const say = el("div", "say", text);

  root.className = "assembly";
  root.dataset.scheme = "system";
  root.replaceChildren(halo, eyes, ...tiles, rocket, flash, wave, ...sparks, hero, word, say, acts);
  // Not there yet: no click, no focus.
  hero.inert = true;

  const put = (node: HTMLElement, at: Piece | undefined): void => {
    node.style.opacity = String(at?.opacity ?? 0);
    node.style.transform = at?.transform ?? "";
  };
  const draw = (p: Pose): void => {
    put(halo, p.halo);
    put(eyes, p.eyes);
    tiles.forEach((tile, i) => {
      const at = p.tiles[i];
      // On the faces, not the tile: an opacity on it would flatten its 3D.
      tile.style.setProperty("--o", String(at?.opacity ?? 0));
      tile.style.zIndex = at?.front ? "3" : "1";
      tile.style.transform = at?.transform ?? "";
    });
    put(rocket, p.rocket);
    trail.style.transform = p.rocket.trail;
    flash.style.opacity = String(p.flash);
    const size = p.wave.size;
    Object.assign(wave.style, { opacity: String(p.wave.opacity), width: `${size}px`, height: `${size}px`, left: `${CENTER[0] - size / 2}px`, top: `${CENTER[1] - size / 2}px` });
    sparks.forEach((spark, i) => put(spark, p.sparks[i]));
    put(hero, p.hero);
    put(word, p.word);
    put(say, p.bubble);
    put(acts, p.acts);
  };
  const frame = (at: number): Pose => pose(at, TOOLS.length);
  draw(frame(0));

  let request = 0;
  return {
    play() {
      const start = performance.now();
      let smiled = false;
      const step = (now: number): void => {
        const at = (now - start) / 1000;
        draw(frame(at));
        // It smiles once, a moment after it comes; skipped to the end, it just stands there.
        if (!smiled && at >= SMILE) {
          smiled = true;
          smile(host);
        }
        request = requestAnimationFrame(step);
      };
      request = requestAnimationFrame(step);
    },
    rest() {
      cancelAnimationFrame(request);
      draw(frame(END));
      hero.inert = false;
    },
    // A hop, then the scene shrinks toward the island.
    leave() {
      hero.inert = true;
      hop(host);
      window.setTimeout(() => root.classList.add("closing"), HOP_MS);
      return HOP_MS + FLY_MS;
    },
  };
}

// ---- After an update (#265): the update's road, at dawn ----------------------

/** The sparks that leave the opened parcel. */
const GLINTS = 6;

/** The car comes in and stops, its parcel opens: NEW, and the balloon with the version over the buttons. */
function arrival(root: HTMLElement, mascot: Mascot | null, text: string, acts: HTMLElement): Scene {
  const scene = road(mascot, true);
  const glints = Array.from({ length: GLINTS }, (_, i) => {
    const glint = el("i", "glint");
    const angle = (i / GLINTS) * 2 * Math.PI - Math.PI / 2;
    glint.style.setProperty("--gx", `${(Math.cos(angle) * 30).toFixed(1)}px`);
    glint.style.setProperty("--gy", `${(Math.sin(angle) * 22 - 10).toFixed(1)}px`);
    return glint;
  });
  const drawn = [el("div", "light"), ...glints, el("div", "stamp", t("opening.new"))];
  for (const node of drawn) node.setAttribute("aria-hidden", "true");
  const say = el("div", "say", text);
  // The road is a drawing, its driver too; the balloon and the buttons are in the windows' look.
  say.dataset.scheme = "system";
  acts.dataset.scheme = "system";
  scene.root.append(...drawn, say, acts);
  root.className = "arrival";
  root.replaceChildren(scene.root);
  let smiling: number | undefined;
  return {
    play() {
      smiling = window.setTimeout(() => smile(scene.driver), SMILE_ARRIVAL_MS);
    },
    // Skipped to the end, it just sits there.
    rest() {
      window.clearTimeout(smiling);
    },
    leave() {
      scene.leave();
      return CAR_GOES_MS;
    },
  };
}
