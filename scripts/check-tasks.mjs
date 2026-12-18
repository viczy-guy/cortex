// The tasks' clock on the island: what rings, when, and the agenda's columns.
// Run by `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { columns, daysTo, hourAt, minutesTo, moment, toRing } from "../src/island/tasks/when.ts";

const NOW = "2026-12-16T15:00";
assert.equal(moment(new Date(2026, 0, 5, 7, 3, 59).getTime()), "2026-01-05T07:03");
assert.deepEqual(["2026-12-15", "2026-12-16", "2026-12-17T00:00", "2027-01-01"].map((day) => daysTo(day, NOW)), [-1, 0, 1, 16]);
assert.equal(minutesTo({ day: "2026-12-16", time: "15:10" }, NOW), 10);
assert.equal(minutesTo({ day: "2026-12-16", time: "14:00" }, NOW), -60);
assert.equal(minutesTo({ day: "2026-12-16", time: null }, NOW), null);

// Each reminder once; an urgent one again every 5 minutes, until it is answered.
const normal = { id: "n", priority: "normal" };
const urgent = { id: "u", priority: "urgent" };
const MIN = 60_000;
let rings = { heard: new Map() };
const ring = (due, min, away = false) => toRing(due, rings, min * MIN, 5, away)?.id ?? null;
assert.equal(ring([normal], 0), "n");
assert.equal(ring([normal], 60), null);
assert.equal(ring([urgent, normal], 61), "u");
assert.equal(ring([urgent, normal], 65), null);
assert.equal(ring([urgent, normal], 66), "u");
// Put off, then back: it rings anew.
assert.equal(ring([], 67), null);
assert.equal(ring([normal], 77), "n");
// With nobody looking: the urgent one once, then both as somebody is back.
rings = { heard: new Map() };
assert.equal(ring([normal], 0, true), null);
assert.equal(ring([urgent, normal], 1, true), "u");
assert.equal(ring([urgent, normal], 30, true), null);
assert.equal(ring([urgent, normal], 31), "u");
assert.equal(ring([urgent, normal], 32), null);

assert.equal(hourAt("07:00"), 0);
assert.equal(hourAt("05:00"), 0);
assert.equal(hourAt("14:30"), 7.5);
assert.equal(hourAt("23:30"), 14);
// One alone has the whole width; two at once, half each; a third later goes back to the first column.
assert.deepEqual(columns(["09:00", "14:00", "14:30", "15:10", "18:00"], 1), [
  { at: 0, of: 1 },
  { at: 0, of: 2 },
  { at: 1, of: 2 },
  { at: 0, of: 2 },
  { at: 0, of: 1 },
]);

console.log("tasks: ok");
