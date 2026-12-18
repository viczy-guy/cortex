// When the Jira bot's card is too long for the closed island (then it has no
// Allow there), its answer copied as text, and text you can select. Run by `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

import { tooLong } from "../src/island/jira/long.ts";
import { plain } from "../src/island/jira/plain.ts";

const change = (text, rows = []) => ({ title: "A card", text, rows });
const row = { name: "a", before: "a", after: "b" };

assert.equal(tooLong([change("Plan ok"), change(null, [row])]), false);
assert.equal(tooLong([change("a".repeat(700))]), true);
assert.equal(tooLong([change("a\n".repeat(13))]), true);
assert.equal(tooLong([change(null, [{ name: "a", before: "a".repeat(700), after: "b" }])]), true);
assert.equal(tooLong([change(null, Array(13).fill(row))]), true);
assert.equal(tooLong(Array(5).fill(change("a"))), true);
assert.equal(tooLong(Array(3).fill(change(null, Array(4).fill(row)))), true);

const piece = (text, url = null) => ({ text, strong: false, code: false, url });
assert.equal(
  plain([
    { item: false, pieces: [piece("Two cards:")] },
    { item: true, pieces: [piece("PROJ-9", "https://acme.atlassian.net/browse/PROJ-9"), piece(": stuck")] },
    { item: true, pieces: [piece("https://acme.atlassian.net/x", "https://acme.atlassian.net/x")] },
  ]),
  "Two cards:\n- PROJ-9 (https://acme.atlassian.net/browse/PROJ-9): stuck\n- https://acme.atlassian.net/x",
);

// WebKit, the Mac's, only knows the prefixed one: without it the text stays locked.
for (const file of readdirSync("src", { recursive: true }).filter((name) => name.endsWith(".css"))) {
  const css = readFileSync(`src/${file}`, "utf8");
  assert.equal(css.match(/[^-]user-select: text/g)?.length, css.match(/-webkit-user-select: text/g)?.length, file);
}
console.log("jira: ok");
