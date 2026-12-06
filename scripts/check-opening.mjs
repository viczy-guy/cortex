// The opening's assembly (#264), frame by frame: it starts in the dark,
// reaches its last frame by the end of its play, and stays there; that
// frame, the one a skip or Reduce motion shows at once, has the mascot,
// its name, the bubble and the buttons, and nothing else. Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { ARRIVAL, END, pose as at, SPARKS } from "../src/splash/timeline.ts";

// The opening's eight tools (src/splash/opening.ts).
const pose = (t) => at(t, 8);
const shown = (p) => [p.halo, p.eyes, ...p.tiles, p.rocket, ...p.sparks, p.hero, p.word, p.bubble, p.acts];
// Finite numbers, and no NaN or Infinity inside a transform (JSON would turn a NaN number into null).
const drawable = (value, where) => {
  if (typeof value === "number") assert.ok(Number.isFinite(value), where);
  else if (typeof value === "string") assert.ok(!/NaN|Infinity/.test(value), `${where}: ${value}`);
  else if (value && typeof value === "object") for (const [key, inner] of Object.entries(value)) drawable(inner, `${where}.${key}`);
};

// In the dark: nothing shows yet.
for (const piece of shown(pose(0))) assert.equal(piece.opacity, 0, JSON.stringify(piece));

// Every frame is drawable: numbers only, opacities between 0 and 1.
for (let t = 0; t <= END + 1; t += 1 / 60) {
  const p = pose(t);
  drawable(p, `t=${t}`);
  assert.equal(p.tiles.length, 8);
  assert.equal(p.sparks.length, SPARKS);
  for (const piece of [...shown(p), { opacity: p.flash }, p.wave]) assert.ok(piece.opacity >= 0 && piece.opacity <= 1, `t=${t}: ${piece.opacity}`);
}

// The mascot comes on the Aurora's chord: not a frame before.
assert.equal(pose(ARRIVAL - 0.01).hero.opacity, 0);
assert.ok(pose(ARRIVAL + 0.06).hero.opacity > 0);

// The last frame comes by the end of the play, and nothing moves after it.
const last = pose(END);
for (const t of [END + 0.5, END + 5, 99]) assert.deepEqual(pose(t), last, `t=${t}`);
// It is the one the skip and Reduce motion show: the mascot, its name, the bubble and the buttons, in place.
assert.deepEqual(last.hero, { opacity: 1, transform: "scale(1)" });
assert.deepEqual(last.word, { opacity: 1, transform: "translateY(0px)" });
assert.deepEqual(last.bubble, { opacity: 1, transform: "translateX(-50%) scale(1)" });
assert.deepEqual(last.acts, { opacity: 1, transform: "translateY(0px)" });
for (const piece of [last.halo, last.eyes, ...last.tiles, last.rocket, ...last.sparks, last.wave]) assert.equal(piece.opacity, 0);
assert.equal(last.flash, 0);

console.log("opening: ok");
