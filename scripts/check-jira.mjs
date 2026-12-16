// When the Jira bot's card is too long for the closed island: then it has no
// Allow there. Run by `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { tooLong } from "../src/island/jira/long.ts";

const change = (text, rows = []) => ({ title: "A card", text, rows });
const row = { name: "a", before: "a", after: "b" };

assert.equal(tooLong([change("Plan ok"), change(null, [row])]), false);
assert.equal(tooLong([change("a".repeat(700))]), true);
assert.equal(tooLong([change("a\n".repeat(13))]), true);
assert.equal(tooLong([change(null, [{ name: "a", before: "a".repeat(700), after: "b" }])]), true);
assert.equal(tooLong([change(null, Array(13).fill(row))]), true);
assert.equal(tooLong(Array(5).fill(change("a"))), true);
assert.equal(tooLong(Array(3).fill(change(null, Array(4).fill(row)))), true);
console.log("jira: ok");
