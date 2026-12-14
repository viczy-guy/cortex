// The island's window in a bottom corner (#301): which changes of size move
// its top-left corner, so the island hides on Windows until it is drawn
// again. Run by `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { cornerMoves } from "../src/island/fit/fit.ts";

const size = (width, height) => ({ width, height });
const pill = size(80, 31);
const open = size(460, 72);

// Bottom right: it grows up and left, so any change of size moves the corner.
assert.equal(cornerMoves("bottom-right", pill, open), true, "opening");
assert.equal(cornerMoves("bottom-right", open, pill), true, "folding");
assert.equal(cornerMoves("bottom-right", open, size(900, 72)), true, "only wider");
assert.equal(cornerMoves("bottom-right", open, size(460, 300)), true, "only taller");
assert.equal(cornerMoves("bottom-right", open, size(460, 72)), false, "the same size");

// Bottom left: it grows up only; wider, the corner stays.
assert.equal(cornerMoves("bottom-left", open, size(900, 72)), false, "only wider");
assert.equal(cornerMoves("bottom-left", open, size(460, 300)), true, "only taller");

// The top and the sides stay as they were.
for (const position of ["top", "left", "right"]) {
  assert.equal(cornerMoves(position, pill, open), false, position);
}

console.log("fit: ok");
