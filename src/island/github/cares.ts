/**
 * What deserves care before approving a pull request (#91), only when it is
 * true: checks still running or failing, and what its Atlantis plan
 * destroys. A replace destroys what it replaces, so it counts, as the
 * plan's own notice and Terraform's "to destroy" count it. Checked by
 * `scripts/check-reviews.mjs`.
 */

import type { PullRequest } from "../../shared/ipc";

export type Care = { kind: "running" | "failing" } | { kind: "destroys" | "replaces"; n: number; production: boolean };

export function cares(pull: Pick<PullRequest, "checks" | "plan">): Care[] {
  const out: Care[] = [];
  if (pull.checks === "pending") out.push({ kind: "running" });
  if (pull.checks === "failing") out.push({ kind: "failing" });
  const plan = pull.plan;
  if (plan?.stage === "planned" && plan.destroy + plan.replace > 0) {
    out.push({ kind: plan.destroy > 0 ? "destroys" : "replaces", n: plan.destroy + plan.replace, production: plan.production });
  }
  return out;
}

/**
 * One of yours approved, its checks green (or none) and its plan applied
 * (or no Atlantis, or a plan that changes nothing: nothing to apply, as
 * `cortex_core::notices` reads a merge): only the merge is left, and it
 * stays on GitHub (#163).
 */
export function readyToMerge(pull: Pick<PullRequest, "review" | "checks" | "draft" | "plan">): boolean {
  const green = pull.checks === "passing" || pull.checks === "none";
  const plan = pull.plan;
  const applied = plan === null || plan.stage === "applied" || (plan.stage === "planned" && plan.add + plan.change + plan.replace + plan.destroy === 0);
  return pull.review === "approved" && green && !pull.draft && applied;
}
