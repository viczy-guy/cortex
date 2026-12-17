// What is marked to go (#310): as Ferlo says until you say otherwise, never
// what is in use, and what is gone for good only by your own hand. Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { chosen, cleanable, DOCKER, forGood, isNothing, marks, size, TRASH } from "../src/island/cleanup/choice.ts";

const folder = (path, bytes, marked, busy = false) => ({ kind: "rust", path, name: path, place: path, bytes, used_ms: 0, busy, marked });
const view = { mac: true, docker: 6, trash: null, folders: [folder("a", 10, true), folder("b", 20, false), folder("c", 40, false, true)] };
const paths = (picks) => chosen(view, new Map(picks)).folders.map((f) => f.path);

assert.deepEqual(paths([]), ["a"]);
assert.deepEqual(paths([["a", false], ["b", true], ["c", true]]), ["b"], "what is in use cannot be marked");

// Gone for good: never by itself, nor where there is none.
assert.equal(forGood(chosen(view, new Map())), false);
assert.deepEqual([chosen(view, new Map([[DOCKER, true]])).docker, chosen({ ...view, docker: null }, new Map([[DOCKER, true]])).docker], [true, false]);
assert.deepEqual([chosen(view, new Map([[TRASH, true]])).trash, chosen({ ...view, mac: false }, new Map([[TRASH, true]])).trash], [true, false]);
assert.equal(chosen(view, new Map([[DOCKER, true], [TRASH, true]])).bytes, 16, "a Trash of unknown size counts as none");
assert.equal(isNothing(chosen(view, new Map([["a", false]]))), true);
assert.equal(isNothing(chosen(view, new Map([["a", false], [TRASH, true]]))), false);

// How much could go: all but what is in use, and a Trash of unknown size.
assert.equal(cleanable(view), 36);

// A group: some, then all, then none; the one in use does not count.
assert.equal(marks(view.folders, new Map()).state, "some");
assert.equal(marks(view.folders, new Map()).next, true);
assert.deepEqual([marks(view.folders, new Map([["b", true]])).state, marks(view.folders, new Map([["b", true]])).next], ["all", false]);
assert.deepEqual(marks([view.folders[2]], new Map()).free, []);

assert.equal(size(18_400_000_000, 1000, "pt-BR"), "18,4 GB");
assert.equal(size(101_400_000_000, 1000, "en-US"), "101 GB");
assert.equal(size(620_400_000, 1000, "en-US"), "620 MB");
assert.equal(size(999_600_000, 1000, "en-US"), "1 GB");
assert.equal(size(24 * 1024 ** 3, 1024, "pt-BR"), "24 GB");
assert.equal(size(4_096, 1000, "en-US"), "1 MB");
assert.equal(size(0, 1000, "en-US"), "0 MB");
