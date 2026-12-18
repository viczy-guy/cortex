/**
 * The player's cover (#315): a new song's flies to it from the list, over the
 * light of its colors. Both are the same nodes across redraws.
 */

import { el } from "../../shared/dom";
import { picture, tintRoll } from "./roll";

const MOVE_MS = 620;
const WORDS_MS = 380;
/** When the song on changed in sight: its name slides in. */
let changedAt = -Infinity;
const calm = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const art = el("span", "music-art");
art.setAttribute("aria-hidden", "true");
const glow = el("span", "music-glow");
let shown: { key: string; src: string | null; layer: HTMLElement } | null = null;
/** The one that comes in once it is drawn, and the one it takes the place of. */
let coming: { layer: HTMLElement; old: HTMLElement | null; from: DOMRect | undefined } | null = null;
/** The one on its way. */
let flying: HTMLElement | null = null;

export const artNode = (): HTMLElement => art;
export const glowNode = (): HTMLElement => glow;

/** `key`: the song; `from`: where its cover was in the list; `empty`: what shows with no cover. */
export function artTo(key: string, src: string | null, from: DOMRect | undefined, empty: () => Element): void {
  if (shown?.key === key && shown.src === src) return;
  const old = shown?.layer ?? null;
  const same = shown?.key === key;
  // The same song's, larger or at last here: it goes on with the trip of the first.
  if (same && old && (coming?.layer === old || flying === old)) {
    shown = { key, src, layer: old };
    void swap(old, src, empty);
  } else {
    const layer = el("span", "music-cover sec-music");
    layer.append(src ? picture(src) : empty());
    art.append(layer);
    shown = { key, src, layer };
    if (same) fade(layer, old);
    else {
      coming?.old?.remove();
      coming = { layer, old, from };
    }
  }
  void light(src);
}

/** Once it can be drawn, for no empty moment between the two. */
async function swap(layer: HTMLElement, src: string | null, empty: () => Element): Promise<void> {
  const next = src ? picture(src) : empty();
  if (next instanceof HTMLImageElement) await next.decode().catch(() => { /* It shows as it can. */ });
  if (shown?.layer === layer && shown.src === src) layer.replaceChildren(next);
}

function fade(layer: HTMLElement, old: HTMLElement | null): void {
  if (calm()) return void old?.remove();
  layer.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 240, easing: "ease-out" }).finished.then(() => old?.remove(), () => old?.remove());
}

export function artDrawn(root: ParentNode | null, away: boolean): void {
  const now = coming;
  coming = null;
  glow.style.setProperty("--beat", `${-Math.round(performance.now() % 600_000)}ms`);
  if (now?.old) changedAt = performance.now();
  slideWords(root, away);
  if (!now) return;
  const { layer, old, from } = now;
  if (!old || !root?.contains(art) || away || calm()) return void old?.remove();
  const here = art.getBoundingClientRect();
  // The island may be drawn larger or smaller than it is laid out.
  const scale = here.width / art.offsetWidth || 1;
  const start = from
    ? { transform: `translate(${(from.left - here.left) / scale}px, ${(from.top - here.top) / scale}px) scale(${from.width / here.width})` }
    : { opacity: 0, transform: "translateX(34px) scale(0.9)" };
  flying = layer;
  const lands = (): void => { if (flying === layer) flying = null; };
  layer.animate([start, {}], { duration: MOVE_MS, easing: "cubic-bezier(0.3, 0.9, 0.3, 1)" }).finished.then(lands, lands);
  const gone = old.animate([{}, { opacity: 0, transform: "translate(8%, 8%) scale(0.84)" }], { duration: MOVE_MS * 0.8, easing: "ease-out", fill: "forwards" });
  gone.finished.then(() => old.remove(), () => old.remove());
}

/** The island draws the words anew each time: they go on from where they were. */
function slideWords(root: ParentNode | null, away: boolean): void {
  const since = performance.now() - changedAt;
  if (!root || since > WORDS_MS + 150 || away || calm()) return;
  for (const [i, line] of root.querySelectorAll(".music-card .music-words > *").entries()) {
    const moving = line.animate([{ opacity: 0, transform: "translateY(10px)" }, {}], { duration: WORDS_MS, delay: i * 50, easing: "ease-out", fill: "backwards" });
    moving.currentTime = since;
  }
}

/** The colors of its two halves. */
async function colors(src: string): Promise<[string, string] | null> {
  const image = new Image();
  image.src = src;
  await image.decode();
  const canvas = el("canvas");
  canvas.width = 2;
  canvas.height = 1;
  const to = canvas.getContext("2d");
  if (!to) return null;
  to.imageSmoothingQuality = "high";
  to.drawImage(image, 0, 0, 2, 1);
  const [r, g, b, , r2, g2, b2] = to.getImageData(0, 0, 2, 1).data;
  return [`rgb(${r} ${g} ${b})`, `rgb(${r2} ${g2} ${b2})`];
}

/** The player takes the light of the cover, one over the other. */
async function light(src: string | null): Promise<void> {
  const pair = src ? await colors(src).catch(() => null) : null;
  if (shown?.src !== src) return;
  tintRoll(pair?.[0] ?? null);
  const old = [...glow.children];
  const layer = el("i");
  if (pair) {
    layer.style.setProperty("--one", pair[0]);
    layer.style.setProperty("--two", pair[1]);
    glow.append(layer);
  }
  const done = (): void => old.forEach((one) => one.remove());
  if (!pair || calm()) return done();
  layer.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 900, easing: "ease-out" }).finished.then(done, done);
}
