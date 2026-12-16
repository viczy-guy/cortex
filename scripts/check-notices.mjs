// Notices arriving (#258): a line, never a phrase replacing another, and
// notices alike joining until you look. Run by `npm run check`; Node strips
// the types of the file it imports.
import assert from "node:assert/strict";

import { arrive, covered, drawn, EMPTY, ends, GROUP_MS, members, next, SAY_MS, SAY_SHORT_MS } from "../src/island/notices/arrivals.ts";

const all = () => true;
const come = (state, key, tone, at, kind = null) => arrive(state, { key, tone, kind }, at);
const saying = (state) => state.saying?.entry.id ?? null;

// Two agents done a second apart, joining off: the first speaks its 2.5 s,
// then the second its 5 s; neither replaces the other.
{
  let s = come(EMPTY, "a", "green", 0).state;
  s = drawn(s, 0);
  assert.equal(ends(s.saying), SAY_MS, "alone, 5 s");
  s = come(s, "b", "green", 1000).state;
  assert.equal(saying(s), "a", "the second waits");
  assert.equal(ends(s.saying), SAY_SHORT_MS, "the first keeps 2.5 s, no more");
  assert.equal(next(s, 2000, all), s, "not before its end");
  s = drawn(next(s, SAY_SHORT_MS, all), SAY_SHORT_MS);
  assert.equal(saying(s), "b");
  assert.equal(ends(s.saying), SAY_SHORT_MS + SAY_MS, "the last one in line, 5 s");
  s = next(s, SAY_SHORT_MS + SAY_MS, all);
  assert.equal(s.saying, null, "then nothing");
}

// A phrase read longer than 2.5 s ends as soon as another comes.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = come(s, "b", "blue", 4000).state;
  assert.equal(ends(s.saying), 4000);
}

// The seconds count from when the phrase is drawn: never, before that.
{
  const s = come(EMPTY, "a", "green", 0).state;
  assert.equal(ends(s.saying), Infinity);
  assert.equal(next(s, 60_000, all), s);
}

// Red goes before a calm phrase; the calm one, cut short, speaks after it.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = come(s, "r", "red", 500).state;
  assert.equal(saying(s), "r", "red at once");
  assert.deepEqual(s.waiting.map((e) => e.id), ["a"], "the green one back in line");
  // Amber does not go before red: it waits, before calmer ones.
  s = come(s, "y", "amber", 600).state;
  s = come(s, "g", "green", 700).state;
  assert.deepEqual(s.waiting.map((e) => e.id), ["y", "a", "g"]);
  // A phrase read 2.5 s already does not come back.
  let t = drawn(come(EMPTY, "a", "green", 0).state, 0);
  t = come(t, "r", "red", 3000).state;
  assert.deepEqual(t.waiting, []);
}

// Three or more calm ones waiting: one phrase, "4 new notices"; red always alone.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  for (const [key, tone] of [["b", "green"], ["c", "blue"], ["d", "atlantis"]]) s = come(s, key, tone, 100).state;
  s = next(s, SAY_SHORT_MS, all);
  assert.deepEqual(s.saying.entry.many, ["c", "d", "b"], "the most urgent first");
  assert.equal(s.saying.entry.tone, "blue", "in the color of the most urgent");
  let r = drawn(come(EMPTY, "a", "green", 0).state, 0);
  for (const [key, tone] of [["x", "red"], ["y", "red"], ["b", "green"], ["c", "green"]]) r = come(r, key, tone, 3000).state;
  assert.equal(saying(r), "x", "the first red at once");
  r = drawn(next(drawn(r, 3000), 3000 + SAY_SHORT_MS, all), 3000 + SAY_SHORT_MS);
  assert.equal(saying(r), "y", "the second red, alone, after it");
  r = next(r, 3000 + 2 * SAY_SHORT_MS, all);
  assert.equal(saying(r), "b", "two calm ones left: each its turn");
}

// Those whose notices went are left out; a phrase whose notices went ends.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = come(s, "b", "green", 100).state;
  s = come(s, "c", "green", 200).state;
  s = next(s, 300, (key) => key === "c");
  assert.equal(saying(s), "c");
}

// Joining (#258): three review requests in 40 s are one notice that grows,
// and only the first rings.
{
  let { state: s, joined } = come(EMPTY, "r1", "blue", 0, "review");
  assert.equal(joined, false);
  s = drawn(s, 0);
  const group = saying(s);
  ({ state: s, joined } = come(s, "r2", "blue", 1000, "review"));
  assert.equal(joined, true, "the second joins: no ring");
  assert.equal(saying(s), group, "the same phrase, grown");
  assert.deepEqual(members(s, s.saying.entry), ["r1", "r2"]);
  assert.equal(ends(s.saying), SAY_MS, "it stays for the new count to be read");
  s = next(s, SAY_MS, all);
  assert.equal(s.saying, null);
  ({ state: s, joined } = come(s, "r3", "blue", 40_000, "review"));
  assert.equal(joined, true);
  assert.equal(saying(s), group, "the group speaks again");
  assert.deepEqual(members(s, s.saying.entry), ["r1", "r2", "r3"]);
  // Another kind is another group.
  ({ state: s, joined } = come(s, "p1", "atlantis", 41_000, "plan"));
  assert.equal(joined, false);
  // Ten minutes on, the group no longer takes notices: the next rings.
  s = drawn(next(drawn(s, 41_000), 41_000 + SAY_SHORT_MS, all), 41_000 + SAY_SHORT_MS);
  s = next(s, 41_000 + SAY_SHORT_MS + SAY_MS, all);
  assert.equal(s.saying, null);
  ({ state: s, joined } = come(s, "r4", "blue", GROUP_MS, "review"));
  assert.equal(joined, false);
  assert.deepEqual(members(s, s.saying.entry), ["r4"]);
  assert.equal(s.groups.filter((g) => g.kind === "review").length, 1, "the closed group went");
}

// Red and amber never join, whatever their kind.
{
  let s = come(EMPTY, "f1", "red", 0, "failed").state;
  const { joined } = come(s, "f2", "red", 100, "failed");
  assert.equal(joined, false);
  assert.deepEqual(s.groups, []);
}

// The same agent finishing once more is news (#305): it rings, and its phrase speaks again.
{
  let { state: s } = come(EMPTY, "a1", "green", 0, "done");
  s = drawn(s, 0);
  s = next(s, SAY_MS + 1, all);
  let joined;
  ({ state: s, joined } = come(s, "a1", "green", 60_000, "done"));
  assert.equal(joined, false, "again: it rings");
  assert.ok(s.saying, "and says so");
  ({ joined } = come(s, "a2", "green", 61_000, "done"));
  assert.equal(joined, true, "another one joins");
}

// A notice that comes again in another color is said where it goes now: an
// agent that finished, then failed, leaves the group of those that finished.
{
  let s = drawn(come(EMPTY, "a", "green", 0, "done").state, 0);
  s = come(s, "b", "green", 100, "done").state;
  const group = saying(s);
  s = come(s, "a", "red", 1000).state;
  assert.equal(saying(s), "a", "the failure at once");
  assert.equal(s.waiting[0].id, group, "the group, cut short, waits");
  assert.deepEqual(members(s, s.waiting[0]), ["b"], "without it");
}

// Waiting in green, it comes again in red: it goes first, and its old place goes.
{
  let s = drawn(come(EMPTY, "x", "blue", 0).state, 0);
  s = come(s, "a", "green", 100).state;
  s = come(s, "b", "green", 200).state;
  s = come(s, "a", "red", 300).state;
  assert.equal(saying(s), "a");
  assert.deepEqual(s.waiting.map((e) => e.id), ["x", "b"]);
}

// On screen in green, it comes again in amber: that phrase is over, the amber one is drawn anew.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = come(s, "a", "amber", 1000).state;
  assert.equal(saying(s), "a");
  assert.equal(s.saying.entry.tone, "amber");
  assert.equal(s.saying.start, null);
}

// A busy group does not hold the line: with another waiting, a join shows
// the new count and keeps the phrase's end.
{
  let s = drawn(come(EMPTY, "r1", "blue", 0, "review").state, 0);
  s = come(s, "g", "green", 500).state;
  const end = ends(s.saying);
  s = come(s, "r2", "blue", 2000, "review").state;
  assert.equal(ends(s.saying), end);
  assert.deepEqual(members(s, s.saying.entry), ["r1", "r2"]);
}

// "4 new notices" leaves out one that comes again: it speaks on its own.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  for (const key of ["b", "c", "d"]) s = come(s, key, "green", 100).state;
  s = drawn(next(s, SAY_SHORT_MS, all), SAY_SHORT_MS);
  assert.deepEqual(s.saying.entry.many, ["b", "c", "d"]);
  s = come(s, "c", "red", SAY_SHORT_MS + 500).state;
  assert.equal(saying(s), "c");
  assert.deepEqual(s.waiting[0].many, ["b", "d"]);
}

// A card covered the island: the phrase is said again, whole, once it folds.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = covered(s);
  assert.equal(ends(s.saying), Infinity, "not while covered");
  s = drawn(s, 9000);
  assert.equal(ends(s.saying), 9000 + SAY_MS);
}

// A group said in "4 new notices" that grew and came back: each notice once.
{
  let s = drawn(come(EMPTY, "a", "green", 0).state, 0);
  s = come(s, "r1", "blue", 100, "review").state;
  s = come(s, "x", "green", 100).state;
  s = come(s, "y", "green", 100).state;
  s = drawn(next(s, SAY_SHORT_MS, all), SAY_SHORT_MS);
  assert.deepEqual(s.saying.entry.many, ["r1", "x", "y"]);
  // r2 joins the group, which waits again; a red cuts "3 new notices" short; then z.
  s = come(s, "r2", "blue", 2600, "review").state;
  s = drawn(come(s, "f", "red", 2700).state, 2700);
  s = come(s, "z", "green", 2800).state;
  s = next(s, 2700 + SAY_SHORT_MS, all);
  assert.deepEqual(s.saying.entry.many, ["r1", "x", "y", "r2", "z"]);
}

// Red on screen, the same agent then finishes: its red phrase is over, and
// "finished" is said once, by its group.
{
  let s = drawn(come(EMPTY, "a", "red", 0).state, 0);
  s = come(s, "a", "green", 1000, "done").state;
  assert.notEqual(saying(s), "a", "its red phrase is over");
  assert.deepEqual(members(s, s.saying.entry), ["a"]);
  assert.deepEqual(s.waiting, []);
}

// The only agent of a group fails: the emptied group does not wait, and the red speaks its 5 s.
{
  let s = drawn(come(EMPTY, "a", "green", 0, "done").state, 0);
  s = come(s, "a", "red", 1000).state;
  assert.equal(saying(s), "a");
  assert.deepEqual(s.waiting, []);
  assert.equal(ends(drawn(s, 1000).saying), 1000 + SAY_MS);
}

// The line starts again after a phrase that is over: one waiting keeps its
// place, and three or more calm ones are "4 new notices", as after any phrase.
{
  let s = drawn(come(EMPTY, "a", "red", 0).state, 0);
  s = come(s, "b", "green", 100, "done").state;
  s = come(s, "c", "green", 200).state;
  s = come(s, "a", "green", 300, "done").state;
  assert.deepEqual(members(s, s.saying.entry), ["b", "a"], "the group, where it was, first");
  assert.deepEqual(s.waiting.map((e) => e.id), ["c"]);
  let t = drawn(come(EMPTY, "x", "red", 0).state, 0);
  t = come(t, "r", "blue", 100, "review").state;
  t = come(t, "p", "atlantis", 200, "plan").state;
  t = come(t, "x", "green", 300, "done").state;
  assert.deepEqual(t.saying.entry.many, ["r", "p", "x"]);
}

// What went meanwhile is not counted when the line starts again: a review
// that went, a plan and an agent done are two phrases, not "2 new notices".
{
  let s = drawn(come(EMPTY, "x", "red", 0).state, 0);
  s = come(s, "r", "blue", 100, "review").state;
  s = come(s, "p", "atlantis", 200, "plan").state;
  s = arrive(s, { key: "x", tone: "green", kind: "done" }, 300, (key) => key !== "r").state;
  assert.equal(s.saying.entry.many, undefined);
  assert.deepEqual(members(s, s.saying.entry), ["p"]);
  assert.deepEqual(s.waiting.flatMap((e) => members(s, e)), ["x"]);
}

console.log("check-notices: ok");
