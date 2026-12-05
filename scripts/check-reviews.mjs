// What Approve… warns about (#91): only what is true. Run by `npm run check`;
// Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { cares, readyToMerge } from "../src/island/github/cares.ts";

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

// Ready to merge (#163): approved, green and applied, or without Atlantis; never a draft.
const mine = (review, checks, plan = null, draft = false) => ({ review, checks, plan, draft });
assert.equal(readyToMerge(mine("approved", "passing")), true, "approved and green, no Atlantis");
assert.equal(readyToMerge(mine("approved", "none")), true, "no checks at all: nothing red");
assert.equal(readyToMerge(mine("approved", "passing", plan("applied", 0, 0))), true);
// The helper's plans add one: a plan that changes nothing has nothing to apply.
assert.equal(readyToMerge(mine("approved", "passing", { ...plan("planned", 0, 0), add: 0 })), true, "no changes: nothing to apply");
for (const stage of ["planning", "planned", "plan_failed", "locked", "applying", "apply_failed"]) {
  assert.equal(readyToMerge(mine("approved", "passing", plan(stage, 0, 0))), false, `not applied: ${stage}`);
}
assert.equal(readyToMerge(mine("approved", "pending")), false, "checks running");
assert.equal(readyToMerge(mine("approved", "failing")), false, "checks failing");
assert.equal(readyToMerge(mine("required", "passing")), false, "not approved");
assert.equal(readyToMerge(mine("changes_requested", "passing")), false);
assert.equal(readyToMerge(mine("approved", "passing", null, true)), false, "a draft");

console.log("reviews: ok");
