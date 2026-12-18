// What Home counts of the day. Run by `npm run check`; Node strips the types
// of the file it imports.
import assert from "node:assert/strict";

import { happenedNow, midnight, newsCount, today, withEntry } from "../src/island/home/count.ts";

const NOW = new Date(2026, 11, 16, 15, 0).getTime();
const HOUR = 3_600_000;
const entry = (key, area, hoursAgo, more = {}) => ({ key, area, at_ms: NOW - hoursAgo * HOUR, came_ms: NOW - hoursAgo * HOUR, tone: "blue", say: key, place: "", ...more });

const entries = [
  entry("yesterday", "prs", 16, { url: "https://github.com/acme/api/pull/1" }),
  entry("a", "prs", 3, { url: "https://github.com/acme/api/pull/7" }),
  entry("b", "prs", 2, { url: "https://github.com/acme/api/pull/7#issuecomment-1" }),
  entry("c", "infra", 2),
  entry("d", "infra", 1.5),
  entry("e", "agents", 1, { tone: "green", session: "s1" }),
  entry("f", "agents", 0.5, { tone: "green", session: "s1" }),
  entry("g", "agents", 0.2, { tone: "red", session: "s2" }),
];

assert.equal(midnight(NOW), new Date(2026, 11, 16).getTime());
// A pull request told twice, and a conversation that finished twice, count once; one that failed did not finish.
assert.deepEqual(today(entries, NOW), { talks: 1, pulls: 1, steps: 2 });
assert.deepEqual(today([], NOW), { talks: 0, pulls: 0, steps: 0 });

assert.deepEqual(happenedNow(entries, new Set(["g", "b"])).map((e) => e.key), ["f", "e", "d", "c", "a", "yesterday"]);
assert.equal(newsCount(entries, NOW - 1.5 * HOUR), 3);
// GitHub told it only now: new, though it happened before you last looked.
assert.equal(newsCount([entry("late", "prs", 5, { came_ms: NOW })], NOW - HOUR), 1);

// Told again, it is there once, in its new place; one from before goes where its time says.
assert.deepEqual(withEntry(entries, entry("c", "infra", 0), 99).at(-1).key, "c");
assert.equal(withEntry(entries, entry("c", "infra", 0), 99).length, entries.length);
assert.deepEqual(withEntry(entries, entry("z", "prs", 2.5), 99).map((e) => e.key).slice(0, 4), ["yesterday", "a", "z", "b"]);
assert.equal(withEntry(entries, entry("z", "prs", 0), 3).length, 3);

console.log("home: ok");
