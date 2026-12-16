// The mascot with volume (#254): no shape of the 21 is lost in its layers,
// and the clicks climb happy › dizzy › angry. Run by `npm run check`; Node
// strips the types of the files it imports.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

import { DESIGNS, MASCOTS, placeShapes } from "../src/shared/mascot-designs.ts";
import { ANGRY_CLICKS, onClick } from "../src/shared/mascot-ladder.ts";

const drawn = MASCOTS.filter((m) => m !== "none");
assert.equal(drawn.length, 21);
assert.deepEqual(Object.keys(DESIGNS).sort(), [...drawn].sort());
for (const name of drawn) {
  const d = DESIGNS[name];
  const placed = placeShapes(d);
  assert.equal(placed.length, d.shapes.length, `${name}: every shape placed`);
  for (const i of [...(d.look ?? []), ...(d.lids ?? []), ...(d.face ?? [])]) assert.ok(i >= 0 && i < d.shapes.length, `${name}: shape ${i} exists`);
  for (const i of d.look ?? []) assert.ok(placed[i].face, `${name}: the eyes are on the face`);
  for (const [i, part] of Object.entries(d.parts ?? {})) if (part === "brow" || part === "stache") assert.ok(placed[+i].face, `${name}: the ${part} is on the face`);
  assert.ok(placed.every((p) => !(p.face && p.depth)), `${name}: the face casts no thickness`);
}

const awake = { asleep: false, dizzy: false, sulking: false };
let clicks = [];
const click = (at, state = awake) => {
  const r = onClick(clicks, at, state);
  clicks = r.clicks;
  return r.reaction;
};
assert.equal(click(0), "happy");
assert.equal(click(400), "happy");
assert.equal(click(800), "dizzy", "three quick ones");
assert.equal(click(1200, { ...awake, dizzy: true }), null, "dizzy, a click does nothing more");
assert.equal(click(1600, { ...awake, dizzy: true }), null);
assert.equal(click(2000, { ...awake, dizzy: true }), "angry", `${ANGRY_CLICKS} in four seconds`);
assert.equal(click(2100, { ...awake, sulking: true }), null, "sulking");
assert.equal(click(9000), "happy", "after the sulk, from the start");
clicks = [];
assert.equal(click(0), "happy");
assert.equal(click(2000), "happy", "slow clicks stay happy");
assert.equal(click(4000), "happy");
assert.equal(click(0, { ...awake, asleep: true }), "startle", "asleep");

// The mascot wears its mood as a class: a style on that name alone would dress the mascot too (the open
// island's height went to it with its eyes wide, and pushed the sidebar down).
const alone = /(?<![^\s,{}>+~])\.(happy|wide|dizzy|angry|asleep|near|blink|gray|paused|bare|inked)(?![\w-])/;
assert.match(".a, .wide { height: 1px }", alone);
assert.doesNotMatch(".m3d.wide .m-lid { opacity: 0 }", alone);
for (const file of readdirSync("src", { recursive: true }).filter((f) => f.endsWith(".css"))) {
  const css = readFileSync(`src/${file}`, "utf8").replace(/\/\*[^]*?\*\//g, "").replace(/:(not|is)\([^()]*\)/g, "");
  assert.equal(alone.exec(css)?.[0], undefined, `${file}: a mood's name styled alone`);
}
