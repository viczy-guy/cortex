// A double click never answers the next approval card (#242). Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { answers, SETTLE_MS } from "../src/island/cards/settle.ts";

// The card was drawn at 0.
assert.ok(!answers(0, { at: 120, count: 2 }, 200), "a double click's second half");
assert.ok(!answers(0, { at: 390, count: 1 }, 410), "pressed early, released late");
assert.ok(!answers(0, { at: 390, count: 1 }, 2400), "pressed early, held long");
assert.ok(!answers(0, { at: 900, count: 2 }, 950), "a double click on a card in sight");
assert.ok(answers(0, { at: SETTLE_MS, count: 1 }, SETTLE_MS + 80), "a click once settled");
assert.ok(answers(0, null, 1000), "a key once settled");
assert.ok(!answers(0, null, 100), "a key at once");
