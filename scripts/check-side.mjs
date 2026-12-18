// The open island's sidebar: how wide its line and its keys leave it. Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { SIDE_MAX, SIDE_MIN, SIDE_NORMAL, sideKey, sideWidth } from "../src/island/side/width.ts";

assert.equal(sideWidth(200.4, SIDE_NORMAL), 200);
assert.equal(sideWidth(900, SIDE_NORMAL), SIDE_MAX);
// Too narrow for the names: only the icons, and back only past a wider line, so it never flickers.
assert.equal(sideWidth(110, SIDE_NORMAL), 110);
assert.equal(sideWidth(109, SIDE_NORMAL), SIDE_MIN);
assert.equal(sideWidth(114, SIDE_MIN), SIDE_MIN);
assert.equal(sideWidth(118, SIDE_MIN), 118);

assert.equal(sideKey("ArrowRight", SIDE_NORMAL), SIDE_NORMAL + 12);
assert.equal(sideKey("ArrowLeft", SIDE_NORMAL), SIDE_NORMAL - 12);
assert.equal(sideKey("ArrowLeft", 115), SIDE_MIN);
assert.equal(sideKey("ArrowRight", SIDE_MIN), 118);
assert.equal(sideKey("Home", 200), SIDE_MIN);
assert.equal(sideKey("End", 200), SIDE_MAX);
assert.equal(sideKey("a", 200), null);

console.log("side: ok");
