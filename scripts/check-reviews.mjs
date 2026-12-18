// What Approve… warns about (#91): only what is true. Run by `npm run check`;
// Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { cares, readyToMerge } from "../src/island/github/cares.ts";
import { endedByDay } from "../src/island/github/ended.ts";
import { ATLANTIS, openStop, stopsOf } from "../src/island/github/stops.ts";
import { found, knownNow, whoKey } from "../src/island/github/who.ts";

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

// The ones that merged: today's apart, the last one first; without a time, before.
{
  const now = new Date(2026, 11, 16, 0, 30).getTime();
  const at = (...when) => new Date(...when).toISOString();
  const late = { id: 1, merged_at: at(2026, 11, 15, 23, 59) };
  const first = { id: 2, merged_at: at(2026, 11, 16, 0, 1) };
  const second = { id: 3, merged_at: at(2026, 11, 16, 0, 20) };
  const unknown = { id: 4 };
  assert.deepEqual(endedByDay([unknown, late, first, second], now), { today: [second, first], before: [late, unknown] });
}

// Ready to merge (#163): approved, green and applied, or without Atlantis; never a draft.
const mine = (review, checks, plan = null, draft = false) => ({ review, checks, plan, draft });
assert.equal(readyToMerge(mine("approved", "passing")), true, "approved and green, no Atlantis");
assert.equal(readyToMerge(mine("approved", "none")), true, "no checks at all: nothing red");
assert.equal(readyToMerge(mine("approved", "passing", plan("applied", 0, 0))), true);
// The helper's plans add one; zeros may still be an import waiting for its apply.
assert.equal(readyToMerge(mine("approved", "passing", { ...plan("planned", 0, 0), add: 0 })), false, "zeros: not applied yet");
for (const stage of ["planning", "planned", "plan_failed", "locked", "applying", "apply_failed"]) {
  assert.equal(readyToMerge(mine("approved", "passing", plan(stage, 0, 0))), false, `not applied: ${stage}`);
}
assert.equal(readyToMerge(mine("approved", "pending")), false, "checks running");
assert.equal(readyToMerge(mine("approved", "failing")), false, "checks failing");
assert.equal(readyToMerge(mine("required", "passing")), false, "not approved");
assert.equal(readyToMerge(mine("changes_requested", "passing")), false);
assert.equal(readyToMerge(mine("approved", "passing", null, true)), false, "a draft");

console.log("reviews: ok");

// The belt (#308): what runs first, then what failed, what waits, what is done; a failure opens by itself.
const robot = (id, state) => ({ id, name: id, state, done: 1, total: 1, open: 0, resolved: 0 });
const belted = { plan: plan("planned", 0, 0), robots: [robot("checks", "done"), robot("cursor", "open"), robot("sonar", "failed"), robot("scan", "running"), robot("info", "said")] };
const stops = stopsOf(belted);
assert.deepEqual(stops.map((s) => [s.id, s.state]), [["scan", "run"], ["sonar", "bad"], ["cursor", "left"], [ATLANTIS, "ok"], ["checks", "ok"], ["info", "ok"]]);
assert.equal(stopsOf(belted, true)[0].id, ATLANTIS, "a plan asked from here runs");
assert.equal(openStop(stops, undefined)?.id, "sonar", "the failure, until you pick");
assert.equal(openStop(stops, null), undefined, "closed by you: it stays closed");
assert.equal(openStop(stops, "cursor")?.id, "cursor");
assert.equal(openStop(stops, "gone"), undefined, "a stop that went opens nothing in its place");
assert.deepEqual(stopsOf({ plan: null }), []);
for (const [stage, state] of [["planning", "run"], ["applying", "run"], ["plan_failed", "bad"], ["apply_failed", "bad"], ["locked", "left"], ["applied", "ok"]]) {
  assert.equal(stopsOf({ plan: plan(stage, 0, 0) })[0].state, state, stage);
}

// Who may tell (#308): whoever opened one in sight and whoever you chose, once each.
const by = (author, url, author_bot = false, author_name) => ({ author, author_bot, author_name, url });
const people = { new_people: "notify", new_bots: "list", chosen: [{ login: "Carla", name: "Carla Dias", bot: false, tell: "hide" }] };
const asked = { review_requests: [by("ana", "1", false, "Ána Souza"), by("cursor", "2", true), by("cursor", "3")], hidden: [by("carla", "4")], approved_merged: [by("davi", "5")] };
const known = knownNow([asked, asked], people);
assert.deepEqual(known.map((w) => [whoKey(w), w.tell, w.asks, w.chosen]), [
  ["ana", "notify", 1, false],
  ["carla", "hide", 1, true],
  ["cursor[bot]", "list", 1, false],
  ["cursor", "notify", 1, false],
  ["davi", "notify", 0, false],
], "two accounts asked for one count it once; a person and a robot by one login are two");
const fold = (text) => text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
assert.ok(found(known[0], " @ANA ", fold) && found(known[0], "souza", fold) && !found(known[0], "bruno", fold));
