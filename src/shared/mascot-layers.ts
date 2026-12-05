/**
 * The mascot with volume (#254): flat drawings stacked (back, body, shine,
 * face, symbols) that slide by different amounts, as from a car's window a
 * post goes by fast and a hill slowly. Each layer is an SVG of its own, slid
 * by a CSS transform: the compositor moves it, nothing is drawn again. The
 * styles are in `src/theme/mascot.css`.
 *
 * And the reactions to clicks: happy (a heart), dizzy (blue, spiral eyes,
 * stars), angry (red, the anger mark, steam, then a sulk) and startled (a
 * "!"). Blue and red only there, always with their symbol: on the island,
 * red alone means an error.
 */

import { DESIGNS, type Mascot, placeShapes, type Shape } from "./mascot-designs";
import { shapeNode } from "./mascots";
import type { Reaction } from "./mascot-ladder";

const SVG = "http://www.w3.org/2000/svg";

type Attrs = Record<string, string | number>;

function node<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Attrs = {}, className?: string): SVGElementTagNameMap[K] {
  const n = document.createElementNS(SVG, tag);
  if (className) n.setAttribute("class", className);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, String(v));
  return n;
}

export interface LayerOptions {
  /** Width in px; the height is 0.6 of it, as the 40 × 24 grid. */
  w: number;
  /** The island's: no shine, no shadow, no perspective; its eyes still look with Reduce motion. */
  island?: boolean;
  /** A soft light on the body: only the big ones show it. */
  shine?: boolean;
  /** A soft patch under it, in the main color, that shrinks as it rises. */
  shadow?: boolean;
  /** "always" floats; "near" only with the mouse near; "none" never. */
  float?: "always" | "near" | "none";
  /** How high it floats, px, and how long one rise and fall takes, s. */
  floatPx?: number;
  floatS?: number;
  /** How much it turns, 0 to 1. */
  turn?: number;
  gray?: boolean;
}

export interface Layered {
  readonly mascot: Mascot;
  readonly options: LayerOptions;
  /** The element to place; it carries the mood classes (`happy`, `blink`…). */
  readonly root: HTMLDivElement;
  /** What the moves play on (`boop`, `wobble`, `hop`, `shake`). */
  readonly react: HTMLDivElement;
  readonly stack: HTMLDivElement;
  reaction: Reaction | "calm" | null;
  reactionAt: number;
  reactionTimer: number | undefined;
}

/** A layer: an SVG on the grid, leaning as the drawing does. Returns it and where its shapes go. */
function layer(name: string, tilt?: number): [SVGSVGElement, SVGSVGElement | SVGGElement] {
  const s = node("svg", { viewBox: "0 0 40 24", "aria-hidden": "true" }, `layer ${name}`);
  if (!tilt) return [s, s];
  return [s, s.appendChild(node("g", { transform: `rotate(${tilt} 20 12)` }))];
}

const BARE = new Set(["fill", "stroke", "stroke-width", "stroke-linecap", "opacity"]);
const bare = (attrs: Attrs): Attrs => Object.fromEntries(Object.entries(attrs).filter(([k]) => !BARE.has(k)));

let uid = 0;

/** The drawing in its layers: back (the thickness), body, shine, face. */
function layers(mascot: Exclude<Mascot, "none">, withShine: boolean) {
  const d = DESIGNS[mascot];
  const placed = placeShapes(d);
  const [back, backG] = layer("l-back", d.tilt);
  const [body, bodyG] = layer("l-body", d.tilt);
  const [shine, shineG] = layer("l-shine", d.tilt);
  const [front, faceG] = layer("l-face", d.tilt);
  const clip = node("clipPath", { id: `m-clip${++uid}` });
  let look: SVGGElement | null = null;
  let follow: SVGGElement | null = null;
  // Consecutive shapes of one part go in one group (an ear with its inner ear).
  let run: { name: string; parent: Element; g: SVGGElement; i: number } | null = null;
  const group = (parent: Element, name: string, i: number): SVGGElement => {
    if (!run || run.name !== name || run.parent !== parent || run.i !== i - 1) {
      run = { name, parent, g: node("g", {}, `m-${name}`), i };
      parent.append(run.g);
    }
    run.i = i;
    return run.g;
  };
  d.shapes.forEach((shape: Shape, i) => {
    const [, tag, attrs] = shape;
    const n = shapeNode(shape, d.lids?.includes(i) ? "m-lid" : undefined);
    const part = d.parts?.[i];
    const { face, depth } = placed[i] ?? { face: false, depth: null };
    if (d.look?.includes(i)) (look ??= faceG.appendChild(node("g", {}, "m-look"))).append(n);
    else if (part === "brow") group((follow ??= faceG.appendChild(node("g", {}, "m-follow"))), part, i).append(n);
    else if (part) group(face ? faceG : bodyG, part, i).append(n);
    else (face ? faceG : bodyG).append(n);
    if (!depth) return;
    const copy = node(tag, bare(attrs), depth === "line" ? "m-depth-line" : "m-depth");
    if (depth === "line") copy.setAttribute("stroke-width", String(attrs["stroke-width"] ?? (shape[0] === "t" ? 1.3 : 2)));
    backG.append(copy);
    if (depth === "fill" || tag !== "path") clip.append(node(tag, bare(attrs)));
  });
  for (const alt of ["closed", "happy"] as const) {
    const shapes = d[alt];
    if (!shapes) continue;
    const g = faceG.appendChild(node("g", {}, `m-alt m-${alt}`));
    for (const shape of shapes) g.append(shapeNode(shape));
  }
  const z = front.appendChild(node("text", { x: 33, y: 5 }, "m-z"));
  z.textContent = "z";
  const nodes: SVGSVGElement[] = [back, body];
  if (withShine && clip.childNodes.length) {
    const grad = node("radialGradient", { id: `m-shine${uid}` });
    grad.append(node("stop", { offset: 0, "stop-color": "var(--white)", "stop-opacity": 0.5 }), node("stop", { offset: 1, "stop-color": "var(--white)", "stop-opacity": 0 }));
    const defs = node("defs");
    defs.append(clip, grad);
    shine.prepend(defs);
    shineG.appendChild(node("g", { "clip-path": `url(#${clip.id})` })).append(node("circle", { r: 0, fill: `url(#m-shine${uid})` }, "shine-dot"));
    nodes.push(shine);
  }
  nodes.push(front);
  return { nodes, bodyG, closed: Boolean(d.closed), happy: Boolean(d.happy) };
}

// ---- Where the face is, for the symbols ------------------------------------

interface Eye { cx: number; cy: number; w: number; h: number; r: number; ink: string }
interface Box { x: number; y: number; w: number; h: number }
interface Geometry { box: Box; face: Box; eyes: Eye[]; brows: boolean }

const GEO = new Map<Mascot, Geometry>();
const span = (bs: { x: number; y: number; width: number; height: number }[]): Box => {
  const x = Math.min(...bs.map((b) => b.x));
  const y = Math.min(...bs.map((b) => b.y));
  return { x, y, w: Math.max(...bs.map((b) => b.x + b.width)) - x, h: Math.max(...bs.map((b) => b.y + b.height)) - y };
};

/** The drawing's box and each eye on the grid (a glint inside an eye is not one), measured once. */
function geometry(mascot: Exclude<Mascot, "none">): Geometry {
  const known = GEO.get(mascot);
  if (known) return known;
  const d = DESIGNS[mascot];
  const s = document.body.appendChild(node("svg", { width: 40, height: 24, style: "position:absolute;left:0;top:0;visibility:hidden" }));
  const boxes = d.shapes.map(([, tag, a]) => s.appendChild(node(tag, a)).getBBox());
  s.remove();
  const eyes: Eye[] = [];
  for (const i of d.lids ?? []) {
    const b = boxes[i];
    const shape = d.shapes[i];
    if (!b || !shape) continue;
    const cx = b.x + b.width / 2;
    const cy = b.y + b.height / 2;
    if (eyes.some((e) => Math.abs(cx - e.cx) < e.w / 2 && Math.abs(cy - e.cy) < e.h / 2)) continue;
    const [kind, , a] = shape;
    const ink = "hk".includes(kind) ? "var(--mascot-hole)" : kind === "c" ? String(a.fill) : "currentColor";
    eyes.push({ cx, cy, w: b.width, h: b.height, r: 0, ink });
  }
  for (const e of eyes) {
    const gap = Math.min(99, ...eyes.filter((o) => o !== e).map((o) => Math.hypot(o.cx - e.cx, o.cy - e.cy)));
    e.r = Math.min(4.2, Math.max(2.2, (e.w + e.h) / 4), gap / 2 - 0.4);
  }
  const face = span(eyes.map((e) => ({ x: e.cx - e.w / 2, y: e.cy - e.h / 2, width: e.w, height: e.h })));
  const geo = { box: span(boxes), face, eyes, brows: Object.values(d.parts ?? {}).includes("brow") };
  GEO.set(mascot, geo);
  return geo;
}

// ---- The symbols, drawn around (0, 0): the same on a Mac and on Windows ------

type Mark = [keyof SVGElementTagNameMap, Attrs, string?];
/** The anger mark of comics: four arcs, outlined in dark. */
const VEIN = "M-3.6-1.2Q-1.2-1.2-1.2-3.6M1.2-3.6Q1.2-1.2 3.6-1.2M3.6 1.2Q1.2 1.2 1.2 3.6M-1.2 3.6Q-1.2 1.2-3.6 1.2";
const SYM: Record<"heart" | "bang" | "vein" | "star" | "dots", Mark[]> = {
  heart: [["path", { d: "M0 3.2C-.6 2.6-4 .6-4-1.4-4-2.7-3-3.5-2-3.5-1-3.5-.3-2.9 0-2.1.3-2.9 1-3.5 2-3.5 3-3.5 4-2.7 4-1.4 4 .6.6 2.6 0 3.2z" }]],
  bang: [["rect", { x: -1.2, y: -5.2, width: 2.4, height: 6.2, rx: 1.2 }], ["circle", { cy: 3.2, r: 1.3 }]],
  vein: [["path", { d: VEIN }, "o"], ["path", { d: VEIN }]],
  star: [["path", { d: "M0-2.1.6-.75 2.05-.65.95.3 1.3 1.75 0 .95-1.3 1.75-.95.3-2.05-.65-.6-.75z" }]],
  dots: [["rect", { x: -4.2, y: -2.3, width: 8.4, height: 4.6, rx: 2.3 }], ["circle", { cx: -2, r: 0.65 }], ["circle", { r: 0.65 }], ["circle", { cx: 2, r: 0.65 }]],
};
const draw = (parent: Element, marks: Mark[]): void => {
  for (const [tag, attrs, cls] of marks) parent.append(node(tag, attrs, cls));
};
function puff(parent: Element): void {
  const g = parent.appendChild(node("g", {}, "fx-puff"));
  draw(g, [["circle", { r: 1.25 }], ["circle", { cx: 1.15, cy: -0.8, r: 0.95 }], ["circle", { cx: -1.05, cy: -0.7, r: 0.85 }]]);
}

/** Half turns growing from the middle: a dizzy eye. */
function spiral(cx: number, cy: number, r: number): string {
  const s = r / 2;
  let d = `M${cx.toFixed(2)} ${cy.toFixed(2)}`;
  for (let i = 1; i <= 4; i++) {
    const rr = ((i * s) / 2).toFixed(2);
    d += `A${rr} ${rr} 0 0 1 ${(cx + (i % 2 ? 1 : -1) * Math.ceil(i / 2) * s).toFixed(2)} ${cy.toFixed(2)}`;
  }
  return d;
}

/**
 * The symbols' layer, hidden until a reaction. Small (the island), they sit on
 * the mascot or against it and grow a little to stay legible; big, above the head.
 */
function fxLayer(mascot: Exclude<Mascot, "none">, o: LayerOptions): SVGSVGElement {
  const d = DESIGNS[mascot];
  const { box: b, face: f, eyes, brows } = geometry(mascot);
  const K = Math.min(1.6, Math.max(1, 48 / o.w));
  const near = Boolean(o.island) || o.w < 40;
  const [s, g] = layer("l-fx", d.tilt);
  const put = (x: number, y: number, name: string, style?: string): SVGGElement => {
    const p = g.appendChild(node("g", { transform: `translate(${x.toFixed(2)} ${y.toFixed(2)}) scale(${K.toFixed(2)})` }, `fx fx-${name}`));
    if (style) p.setAttribute("style", style);
    return p.appendChild(node("g", {}, "fx-mv"));
  };
  // On the island the corner sits further out, so the heart and the mark leave the right eye in sight.
  const fx = f.x + f.w / 2;
  const top = b.y;
  const corner: [number, number] = near ? [f.x + f.w + 2.6 * K, f.y - 2.6 * K] : [f.x + f.w + 1.6, f.y - 2];
  draw(put(...corner, "heart", `--up:${near ? 1.5 : 6}`), SYM.heart);
  draw(put(...(near ? corner : ([fx, top - 5.5] as [number, number])), "bang"), SYM.bang);
  draw(put(...corner, "vein"), SYM.vein);
  draw(put(...(near ? corner : ([b.x + b.w + 1, top - 3] as [number, number])), "dots"), SYM.dots);
  const sy = near ? top + 3 : top + b.h * 0.28;
  const sides: [number, number][] = [[near ? b.x + 0.5 : b.x - 1, -2.6], [near ? b.x + b.w - 0.5 : b.x + b.w + 1, 2.6]];
  for (const [x, dx] of sides) {
    const steam = put(x, sy, "steam", `--dx:${dx}`);
    puff(steam);
    puff(steam);
  }
  // Dizzy: spirals where the eyes are (in each eye's ink) and three stars around the head.
  for (const e of eyes) {
    const r = Math.min(e.r * K, e.r + 1.2);
    const p = g.appendChild(node("g", {}, "fx fx-spiral")).appendChild(node("path", { d: spiral(e.cx, e.cy, r) }, "fx-mv"));
    p.setAttribute("style", `stroke:${e.ink};stroke-width:${(0.8 * K).toFixed(2)};transform-origin:${e.cx.toFixed(2)}px ${e.cy.toFixed(2)}px`);
  }
  const rx = (near ? f.w * 0.55 + 1 : Math.min(11, Math.max(5, f.w * 0.6 + 2))) / K;
  const ry = (near ? 1.2 : 2) / K;
  const stars = put(fx, near ? top + 1.2 : top - 2.6, "stars", `--rx:${rx.toFixed(2)};--ry:${ry.toFixed(2)}`);
  for (let i = 0; i < 3; i++) {
    // Standing still (Reduce motion): on an arc above the head.
    const a = Math.PI * (1.12 + i * 0.38);
    const ox = stars.appendChild(node("g", { style: `--d:${-i * 0.4}s;--sx:${(Math.cos(a) * rx).toFixed(2)}px` }, "fx-ox"));
    draw(ox.appendChild(node("g", { style: `--sy:${(Math.sin(a) * ry).toFixed(2)}px` }, "fx-oy")), SYM.star);
  }
  // Angry: eyebrows sloping to the middle, in the eyes' ink (one that has eyebrows uses its own).
  if (!brows && eyes.length) {
    let p = "";
    for (const e of eyes) {
      const ty = e.cy - e.h / 2 - 0.6 * K;
      const half = Math.max(e.w / 2, 1.6) + 0.5;
      const lean = Math.abs(e.cx - fx) < 1 ? 0 : e.cx < fx ? 1 : -1;
      const [x0, x1] = [e.cx - half, e.cx + half].map((x) => x.toFixed(2));
      if (!lean) p += `M${x0} ${(ty - 1.6).toFixed(2)}L${e.cx.toFixed(2)} ${(ty - 0.2).toFixed(2)}L${x1} ${(ty - 1.6).toFixed(2)}`;
      else p += `M${x0} ${(ty - (lean > 0 ? 1.6 : 0)).toFixed(2)}L${x1} ${(ty - (lean > 0 ? 0 : 1.6)).toFixed(2)}`;
    }
    g.appendChild(node("g", {}, "fx fx-brow")).append(node("path", { d: p, style: `stroke:${eyes[0]?.ink ?? "currentColor"};stroke-width:${(1.1 * K).toFixed(2)}` }));
  }
  return s;
}

// ---- The mascot ---------------------------------------------------------------

/** The mascot with volume, or `null` for "none". */
export function layeredMascot(mascot: Mascot, o: LayerOptions, className = ""): Layered | null {
  if (mascot === "none") return null;
  const root = document.createElement("div");
  root.className = ["m3d", className, o.gray && "gray", o.island && "m-island"].filter(Boolean).join(" ");
  root.dataset.float = o.float ?? "none";
  root.style.setProperty("--w", `${o.w}px`);
  if (o.turn !== undefined) root.style.setProperty("--sa", String(o.turn));
  if (o.floatPx !== undefined) root.style.setProperty("--fl", String(o.floatPx));
  if (o.floatS !== undefined) root.style.setProperty("--dur", `${o.floatS}s`);
  if (o.shadow) root.append(Object.assign(document.createElement("div"), { className: "m-shadow" }));
  const float = root.appendChild(Object.assign(document.createElement("div"), { className: "m-float" }));
  const react = float.appendChild(Object.assign(document.createElement("div"), { className: "m-react" }));
  const stack = react.appendChild(Object.assign(document.createElement("div"), { className: "m-stack" }));
  const L = layers(mascot, Boolean(o.shine) && !o.island);
  stack.append(...L.nodes, fxLayer(mascot, o));
  root.classList.toggle("has-closed", L.closed);
  root.classList.toggle("has-happy", L.happy);
  const d = DESIGNS[mascot];
  // No filled body (eyes only, or lines only): a reaction's color goes to the eyes and a glow around them.
  const isBare = !L.bodyG.querySelector('.m-fill, .m-own:not([fill="none"])');
  root.classList.toggle("bare", isBare);
  // A body of its own colors with eyes in the mascot's (the Sticker, the ferret): the body takes it.
  const ownBody = Boolean(L.bodyG.querySelector('.m-own:not([fill="none"])'));
  root.classList.toggle("inked", !isBare && ownBody && (d.lids ?? []).every((i) => d.shapes[i]?.[0] === "f"));
  react.addEventListener("animationend", (event) => {
    if (event.target === react) react.classList.remove(...MOVES);
  });
  const layered: Layered = { mascot, options: o, root, react, stack, reaction: null, reactionAt: 0, reactionTimer: undefined };
  // The shine sits on the body's upper left; measured once it is in a document.
  const dot = stack.querySelector<SVGCircleElement>(".shine-dot");
  if (dot) queueMicrotask(() => {
    const box = L.bodyG instanceof SVGGraphicsElement && L.bodyG.isConnected ? L.bodyG.getBBox() : null;
    if (!box?.width) return;
    dot.setAttribute("cx", String(box.x + box.width * 0.32));
    dot.setAttribute("cy", String(box.y + box.height * 0.26));
    dot.setAttribute("r", String(Math.max(box.width, box.height) * 0.42));
  });
  return layered;
}

const shift = (target: Element | null, x: number, y: number): void => {
  if (!(target instanceof SVGElement)) return;
  // Written as the browser reads it back ("1.9px", not "1.90px"): the same place is not written again.
  const transform = x === 0 && y === 0 ? "" : `translate(${+x.toFixed(2)}px, ${+y.toFixed(2)}px)`;
  if (target.style.transform !== transform) target.style.transform = transform;
};

/**
 * Toward a direction, -1..1 each way (the island's 5 × 3 steps). `turn`: the
 * layers slide and the stack turns; off (Reduce motion, the mascot not
 * lively), only the eyes move, by the whole reach, as before (#145).
 */
export function aim(l: Layered, x: number, y: number, { turn, mood }: { turn: boolean; mood: boolean }): void {
  const d = DESIGNS[l.mascot as Exclude<Mascot, "none">];
  const gx = turn ? String(x) : "0";
  const gy = turn ? String(y) : "0";
  if (l.root.style.getPropertyValue("--gx") !== gx) l.root.style.setProperty("--gx", gx);
  if (l.root.style.getPropertyValue("--gy") !== gy) l.root.style.setProperty("--gy", gy);
  const [rx, ry] = d.reach ?? [2.2, 1.6];
  const k = turn ? 0.45 : 1;
  let ex = x * rx * k;
  let ey = y * ry * k;
  if (d.pixel) {
    ex = Math.round(x * 1.4 * k);
    ey = Math.round(y * 1.2 * k);
  }
  shift(l.stack.querySelector(".m-look"), ex, ey);
  // The eyebrows go with the eyes, like a face; only across while a mood lifts or sinks
  // them, which would push the ninja's into its mask.
  shift(l.stack.querySelector(".m-follow"), ex, mood ? 0 : ey < 0 ? ey : ey * (d.browDown ?? 1));
}

export const MOVES = ["boop", "wobble", "hop", "hop2", "shake"] as const;
export type Move = (typeof MOVES)[number];

/** A move, played once on the whole stack. */
export function play(l: Layered, move: Move): void {
  l.react.classList.remove(...MOVES);
  void l.react.offsetWidth;
  l.react.classList.add(move);
}

const SHOWN = ["e-happy", "e-startle", "e-dizzy", "e-angry", "e-calm"];
const MOVE_OF: Record<Reaction, Move> = { happy: "boop", startle: "hop", dizzy: "wobble", angry: "shake" };
/** How long each reaction's mood lasts, ms; the color fades back a little later. */
export const REACTION_MS: Record<Reaction, number> = { happy: 1000, startle: 700, dizzy: 1800, angry: 2000 };
const SHOWN_MS: Record<Reaction, number> = { happy: 1000, startle: 900, dizzy: 2600, angry: 2000 };
/** After angry, the sulk: a "…", and clicks are ignored. */
export const SULK_MS = 3000;

/**
 * A reaction now: its color and symbol, and its move unless `still`. The
 * mood (smiling eyes, wide eyes…) is the caller's. `onSulked` runs once an
 * angry mascot has sulked, to forget the clicks.
 */
export function showReaction(l: Layered, kind: Reaction, still: boolean, onSulked?: () => void): void {
  const now = Date.now();
  // The same click counted twice: one reaction.
  if (l.reaction === kind && now - l.reactionAt < 150) return;
  window.clearTimeout(l.reactionTimer);
  l.reaction = kind;
  l.reactionAt = now;
  // Happy or startled in the middle of the dizzy or angry color: the color ends fading, without a jump.
  const keep = kind === "happy" || kind === "startle" ? ["e-dizzy", "e-angry"] : [];
  l.root.classList.remove(...SHOWN.filter((c) => !keep.includes(c)));
  void l.root.offsetWidth;
  l.root.classList.add(`e-${kind}`);
  if (!still) play(l, MOVE_OF[kind]);
  const clear = (): void => {
    l.root.classList.remove(...SHOWN);
    l.reaction = null;
  };
  if (kind !== "angry") {
    l.reactionTimer = window.setTimeout(clear, SHOWN_MS[kind]);
    return;
  }
  l.reactionTimer = window.setTimeout(() => {
    l.reaction = "calm";
    l.root.classList.add("e-calm");
    l.reactionTimer = window.setTimeout(() => {
      clear();
      onSulked?.();
    }, SULK_MS);
  }, SHOWN_MS.angry);
}

/** Sulking after angry: clicks do nothing until it ends. */
export const sulking = (l: Layered): boolean => l.reaction === "angry" || l.reaction === "calm";

/** Cuts a reaction short, its color and symbol gone at once (the screen locked). */
export function endReaction(l: Layered): void {
  window.clearTimeout(l.reactionTimer);
  l.root.classList.remove(...SHOWN);
  l.reaction = null;
}
