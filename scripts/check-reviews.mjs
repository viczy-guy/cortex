// What Approve… warns about (#91): only what is true. Run by `npm run check`;
// Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { cares } from "../src/island/github/cares.ts";

const plan = (stage, destroy, replace, production = false) => ({ stage, add: 1, change: 0, destroy, replace, production });

assert.deepEqual(cares({ checks: "passing", plan: null }), [], "green and no plan: nothing to say");
assert.deepEqual(cares({ checks: "none", plan: plan("planned", 0, 0) }), [], "a plan that only adds: nothing");
assert.deepEqual(cares({ checks: "pending", plan: null }), [{ kind: "running" }]);
assert.deepEqual(cares({ checks: "failing", plan: null }), [{ kind: "failing" }]);
assert.deepEqual(
  cares({ checks: "failing", plan: plan("planned", 1, 3, true) }),
  [{ kind: "failing" }, { kind: "destroys", n: 4, production: true }],
  "a replace destroys too, as the plan's notice counts it",
);
assert.deepEqual(cares({ checks: "passing", plan: plan("planned", 0, 2) }), [{ kind: "replaces", n: 2, production: false }]);
// Only a plan done counts: one running, failed or applied says nothing yet, or any more.
for (const stage of ["planning", "plan_failed", "applied", "apply_failed", "locked"]) {
  assert.deepEqual(cares({ checks: "passing", plan: plan(stage, 2, 0) }), [], stage);
}

console.log("reviews: ok");
