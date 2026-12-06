// The first steps' count (#264): the mascot always done; the updates only
// where the app updates itself, once its status is known, done by an answer
// either way; Claude Code only once Rust says the hooks are in. Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { stepsDone } from "../src/island/steps/count.ts";

const asking = { enabled: null, state: "idle", version: null, message: null };
const fresh = { mascot: "sticker", hooks: false, claude: { phase: "closed" }, updates: asking, updatesError: null, github: { state: "off" } };

assert.deepEqual(stepsDone(fresh), [1, 4]);
// Not known yet: not done.
assert.deepEqual(stepsDone({ ...fresh, hooks: null, github: null }), [1, 4]);
assert.deepEqual(stepsDone({ ...fresh, hooks: true }), [2, 4]);
// No and Yes both answer it.
assert.deepEqual(stepsDone({ ...fresh, updates: { ...asking, enabled: false } }), [2, 4]);
assert.deepEqual(stepsDone({ ...fresh, updates: { ...asking, enabled: true } }), [2, 4]);
// A .deb or .rpm, or a status not read: no updates step.
assert.deepEqual(stepsDone({ ...fresh, updates: { ...asking, state: "unsupported" } }), [1, 3]);
assert.deepEqual(stepsDone({ ...fresh, updates: null }), [1, 3]);
// Signed in to GitHub, and only then.
assert.deepEqual(stepsDone({ ...fresh, github: { state: "ok" } }), [2, 4]);
assert.deepEqual(stepsDone({ ...fresh, github: { state: "signed_out" } }), [1, 4]);
assert.deepEqual(stepsDone({ ...fresh, hooks: true, updates: { ...asking, enabled: true }, github: { state: "ok" } }), [4, 4]);
assert.deepEqual(stepsDone({ ...fresh, hooks: true, updates: null, github: { state: "ok" } }), [3, 3]);

console.log("steps: ok");
