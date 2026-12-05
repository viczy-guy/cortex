// The sounds (#259): what is heard, when, and each family's figures. Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { FAMILIES, heard, quietAt } from "../src/shared/sounds.ts";

const prefs = (changes = {}) => ({ sound: true, sound_family: "once", sound_volume: 100, sound_for: "all", quiet_hours: false, ...changes });
const NOON = 12;

// "Tudo": every notice, the "tic" and the mascot.
for (const kind of ["green", "atlantis", "blue", "amber", "red", "pink", "join", "happy", "startle"]) {
  assert.ok(heard(kind, prefs(), NOON), `${kind} is heard with "all"`);
}
// "Só o que precisa de mim": amber and red, nothing else, not the mascot.
for (const kind of ["amber", "red"]) assert.ok(heard(kind, prefs({ sound_for: "needs" }), NOON), `${kind} needs you`);
for (const kind of ["green", "atlantis", "blue", "pink", "join", "dizzy"]) {
  assert.ok(!heard(kind, prefs({ sound_for: "needs" }), NOON), `${kind} is quiet with "needs"`);
}
// "Nada", or the sounds off: nothing.
for (const changes of [{ sound_for: "none" }, { sound: false }]) assert.ok(!heard("red", prefs(changes), NOON), JSON.stringify(changes));

// The quiet hours: from 19:00 to 9:00, red too; off, any hour rings.
assert.deepEqual([18, 19, 23, 0, 8, 9].map(quietAt), [false, true, true, true, true, false]);
assert.ok(!heard("red", prefs({ quiet_hours: true }), 22), "red is quiet at night");
assert.ok(!heard("happy", prefs({ quiet_hours: true }), 7), "and so is the mascot");
assert.ok(heard("red", prefs({ quiet_hours: true }), NOON), "by day it rings");
assert.ok(heard("red", prefs(), 22), "the quiet hours off, it rings at night");

// Each family has a sound for every color, played once, under 1 s.
for (const [family, figures] of Object.entries(FAMILIES)) {
  for (const [tone, notes] of Object.entries(figures)) {
    const end = Math.max(...notes.map(([, at, duration]) => at + duration));
    assert.ok(notes.length > 0 && end < 1, `${family} ${tone}: ${end} s`);
  }
}

console.log("sounds: ok");
