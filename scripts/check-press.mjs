// The island waits for your release before it draws again (#305). Run by
// `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { watchPress } from "../src/island/press.ts";

const { Event, EventTarget, setTimeout } = globalThis;

const island = new EventTarget();
const page = new EventTarget();
let drawn = 0;
const press = watchPress(island, page, () => {
  drawn += 1;
});
/** As the island's `render`. */
const render = () => {
  if (!press.holds()) drawn += 1;
};
const on = (target, type, button = 0) => target.dispatchEvent(Object.assign(new Event(type), { button }));
const soon = () => new Promise((resolve) => setTimeout(resolve, 5));

render();
assert.equal(drawn, 1, "nothing pressed: drawn at once");

// An agent's step between the press and the release: the click comes first, then the drawing, once.
on(island, "pointerdown");
render();
render();
assert.equal(drawn, 1, "the button under the pointer stays");
on(page, "pointerup");
assert.equal(drawn, 1, "nor before its click");
on(page, "click");
render();
assert.equal(drawn, 2, "what the click did is drawn at once");
await soon();
assert.equal(drawn, 2, "what was owed with it");

// A click that draws nothing: what was owed is drawn after it.
on(island, "pointerdown");
render();
on(page, "pointerup");
on(page, "click");
await soon();
assert.equal(drawn, 3);

// Released elsewhere: no click comes, the drawing does.
on(island, "pointerdown");
render();
on(page, "pointercancel");
await soon();
assert.equal(drawn, 4);

// The field that had the focus loses it as you press: still your click. The window losing it is not.
on(island, "pointerdown");
render();
const blur = new Event("blur");
Object.defineProperty(blur, "target", { value: island });
page.dispatchEvent(blur);
await soon();
assert.equal(drawn, 4);
on(page, "blur");
await soon();
assert.equal(drawn, 5);

// A drag folds the island at once; another button holds nothing.
on(island, "pointerdown");
press.over();
render();
on(island, "pointerdown", 2);
render();
assert.equal(drawn, 7);

console.log("check-press: ok");
