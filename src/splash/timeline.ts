/**
 * The opening's assembly (#264), frame by frame: where each piece is at `t`
 * seconds. The eyes come up in the dark and grow; the tools come in turning
 * on a tilted ring, which whirls them into the middle as the deploy's rocket
 * hits it; a flash, a wave and sparks; then the mascot, its name, the bubble
 * and the buttons. Pure, so `scripts/check-opening.mjs` plays it without a
 * page; `opening.ts` writes each frame on the scene. The Aurora sound
 * (`src/shared/sounds.ts`) keeps the same marks: its chord falls at ARRIVAL.
 */

/** The sparks of the hit. */
export const SPARKS = 16;
/** The mascot comes, on the chord; it smiles; the bubble; the buttons are up. */
export const ARRIVAL = 4.9;
export const SMILE = 5.05;
export const BUBBLE = 6.5;
export const END = 7.3;
/** Where everything meets, on the scene's 460 × 300 points. */
export const CENTER: readonly [number, number] = [230, 120];
const [CX, CY] = CENTER;
/** The sizes of a tile, the rocket and a spark (splash.css). */
const TILE = 44;
const ROCKET: [number, number] = [46, 22];
const SPARK = 7;

export interface Piece {
  opacity: number;
  transform: string;
}
/** A tile in front of the mascot's place, or behind it. */
export interface Tile extends Piece {
  front: boolean;
}
export interface Pose {
  halo: Piece;
  eyes: Piece;
  tiles: Tile[];
  /** With its trail, longer as it speeds up. */
  rocket: Piece & { trail: string };
  flash: number;
  wave: { opacity: number; size: number };
  sparks: Piece[];
  hero: Piece;
  word: Piece;
  bubble: Piece;
  acts: Piece;
}

const span = (t: number, a: number, b: number): number => Math.min(1, Math.max(0, (t - a) / (b - a)));
const lerp = (a: number, b: number, u: number): number => a + (b - a) * u;
const outCubic = (u: number): number => 1 - (1 - u) ** 3;
const outBack = (u: number): number => 1 + 2.7 * (u - 1) ** 3 + 1.7 * (u - 1) ** 2;
/** The ring's turn: slow while the tools come in, then a whirl. */
const turn = (t: number): number => 0.9 + 1.1 * Math.max(0, t - 1.35) + 3.2 * Math.max(0, t - 3.6) ** 2;
const HIDDEN: Piece = { opacity: 0, transform: "" };

/** The frame at `t` seconds, with `tools` tiles spread around the ring. */
export function pose(t: number, tools: number): Pose {
  // 1 · The eyes come up small and grow, blink twice and look around; in the whirl they squeeze.
  const eyesIn = outCubic(span(t, 0.15, 0.95));
  const whirl = span(t, 3.6, 4.75);
  const gone = t >= 4.78;
  const blink = (t > 1 && t < 1.1) || (t > 1.3 && t < 1.4) ? 0.12 : 1;
  const look = Math.cos(turn(t)) * 3 * span(t, 1.6, 2.2) * (1 - whirl);
  const grow = lerp(0.25, 1, eyesIn) + 0.3 * span(t, 0.95, 3.6) + 0.6 * whirl ** 2;

  // 2 · The tools come in one by one, turn around it and, at the end, are pulled into the middle.
  const angle = turn(t);
  const radius = 168 * (1 - whirl) ** 1.4;
  const tiles = Array.from({ length: tools }, (_, i): Tile => {
    const from = 1.35 + i * 0.2;
    if (t < from || t >= 4.75) return { ...HIDDEN, front: false };
    const u = outCubic(span(t, from, from + 0.9));
    const th = angle + (i * 2 * Math.PI) / tools;
    const depth = Math.sin(th);
    const r = lerp(560, radius, u);
    const x = CX + Math.cos(th) * r;
    const y = CY + Math.sin(th) * r * lerp(0.62, 0.27, u);
    const scale = (0.76 + 0.17 * (depth + 1)) * lerp(2.3, 1, u) * lerp(1, 0.3, whirl);
    const spin = (1 - u) * 540 + whirl ** 2 * 900 + Math.cos(th) * 20;
    return {
      opacity: Math.min(span(t, from, from + 0.3), 1 - span(t, 4.55, 4.75)) * (0.62 + 0.19 * (depth + 1)),
      transform: `translate3d(${x - TILE / 2}px, ${y - TILE / 2}px, 0) scale(${scale}) rotateY(${spin}deg) rotateX(${whirl * 240}deg)`,
      front: depth > 0,
    };
  });

  // 3 · The deploy's rocket comes from below on the left and hits the middle.
  const flight = span(t, 4.12, 4.75);
  let rocket: Pose["rocket"] = { ...HIDDEN, trail: "" };
  if (flight > 0 && flight < 1) {
    const e = flight ** 1.5;
    const bezier = (p0: number, p1: number, p2: number): number => (1 - e) ** 2 * p0 + 2 * (1 - e) * e * p1 + e * e * p2;
    const heading = Math.atan2(2 * (1 - e) * (250 - 270) + 2 * e * (CY - 250), 2 * (1 - e) * 150 + 2 * e * (CX - 110));
    rocket = {
      opacity: 1,
      transform: `translate(${bezier(-40, 110, CX) - ROCKET[0]}px, ${bezier(270, 250, CY) - ROCKET[1] / 2}px) rotate(${(heading * 180) / Math.PI}deg)`,
      trail: `scaleX(${0.4 + e})`,
    };
  }

  // 4 · The flash, the wave and the sparks, in the tools' colors.
  const wave = span(t, 4.78, 5.45);
  const burst = span(t, 4.78, 5.7);
  const sparks = Array.from({ length: SPARKS }, (_, i): Piece => {
    if (burst <= 0 || burst >= 1) return HIDDEN;
    const a = (i * Math.PI) / 8 + (i % 3) * 0.17;
    const reach = (120 + ((i * 37) % 70)) * outCubic(burst);
    const x = CX + Math.cos(a) * reach - SPARK / 2;
    const y = CY + Math.sin(a) * reach * 0.8 + 50 * burst * burst - SPARK / 2;
    return { opacity: 1 - burst, transform: `translate(${x}px, ${y}px) rotate(${burst * 540 + i * 30}deg)` };
  });

  // 5 · And the mascot comes, on the chord; then its name, the bubble and the buttons.
  const name = outCubic(span(t, 5.5, 5.95));
  const say = span(t, BUBBLE, BUBBLE + 0.35);
  const acts = outCubic(span(t, 6.7, 7));
  return {
    halo: { opacity: gone ? 0 : eyesIn * 0.9, transform: `scale(${0.35 + 0.65 * eyesIn + 0.4 * whirl})` },
    eyes: { opacity: gone ? 0 : eyesIn, transform: `translateX(${look}px) scale(${grow}) scaleY(${blink * (1 - 0.45 * whirl)})` },
    tiles,
    rocket,
    flash: Math.min(span(t, 4.72, 4.8), 1 - span(t, 4.82, 5.35)),
    wave: { opacity: wave > 0 && wave < 1 ? 1 - wave : 0, size: 48 + 420 * outCubic(wave) },
    sparks,
    hero: { opacity: span(t, ARRIVAL, ARRIVAL + 0.12), transform: `scale(${0.3 + 0.7 * outBack(span(t, ARRIVAL, ARRIVAL + 0.5))})` },
    word: { opacity: name, transform: `translateY(${(1 - name) * 10}px)` },
    bubble: { opacity: say > 0 ? 1 : 0, transform: `translateX(-50%) scale(${0.6 + 0.4 * outBack(say)})` },
    acts: { opacity: acts, transform: `translateY(${(1 - acts) * 8}px)` },
  };
}
