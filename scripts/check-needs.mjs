// What waits for you: one line per thing, a pull request once with one
// reason. Run by `npm run check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { needsOf, pullOf, waits } from "../src/island/needs/needs.ts";

const PULL = "https://github.com/acme/api/pull/7";
const github = (kind, tone, url = PULL) => ({ key: `github:${kind}:${url}`, tone, github: { kind, url } });
const agent = (key, tone) => ({ key, tone });

// A pull request said by four notices is one thing, its reason the strongest, its color the most urgent's.
{
  const [need, ...rest] = needsOf([
    github("plan_destroys", "red"),
    github("mention", "blue", `${PULL}#issuecomment-1`),
    github("review", "blue"),
    github("approved", "blue"),
  ]);
  assert.equal(rest.length, 0, "once");
  assert.equal(need.key, PULL);
  assert.equal(need.lead.github.kind, "review", "your review first");
  assert.equal(need.tone, "red");
  assert.equal(need.notices.length, 4, "done, they all go");
}

// Another pull request, an agent and a failed action are each their own.
{
  const needs = needsOf([
    github("action", "red", "https://github.com/acme/api/actions/runs/1"),
    agent("claude-code/1", "amber"),
    github("failed", "red"),
    github("review", "blue", "https://github.com/acme/web/pull/7"),
  ]);
  assert.deepEqual(needs.map((n) => n.lead.key).length, 4);
}

// Only to know: never counted as waiting for you.
for (const notice of [agent("claude-code/1", "green"), github("merged", "blue"), github("plan_ready", "atlantis"), github("applied", "atlantis")]) {
  assert.equal(waits(notice), false, notice.key);
}
assert.equal(waits(agent("codex/1", "red")), true, "an agent that failed");
assert.equal(waits(agent("request-review:1", "blue")), true, "what the island's reviewer found");
assert.deepEqual(needsOf([]), []);

assert.equal(pullOf(`${PULL}/files#r1`), PULL);
assert.equal(pullOf("https://github.com/acme/api/issues/7"), null);

console.log("needs: ok");
