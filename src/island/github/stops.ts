/**
 * The stops of a pull request's belt (#308), without a screen: Atlantis and
 * the robots, in what order, in what color, and which one opens by itself.
 * Checked by `scripts/check-reviews.mjs`.
 */

import type { Plan, PullRequest, Robot } from "../../shared/ipc";

/** Going, failed, waiting for you, done: its ring's color, and the belt's order. */
export type StopState = "run" | "bad" | "left" | "ok";

export interface Stop {
  /** The robot's login, or Atlantis's own stop. */
  id: string;
  state: StopState;
  robot?: Robot;
  plan?: Plan;
}

/** No login has a slash: never a robot's. */
export const ATLANTIS = "/atlantis";

const ORDER: StopState[] = ["run", "bad", "left", "ok"];
const ROBOT: Record<Robot["state"], StopState> = { running: "run", failed: "bad", open: "left", done: "ok", said: "ok" };

/** `asked`: a plan or an apply asked from here, until Atlantis takes it. */
export function planState(plan: Plan, asked: boolean): StopState {
  if (asked || plan.stage === "planning" || plan.stage === "applying") return "run";
  if (plan.stage === "plan_failed" || plan.stage === "apply_failed") return "bad";
  return plan.stage === "locked" ? "left" : "ok";
}

export function stopsOf(pull: Pick<PullRequest, "plan" | "robots">, asked = false): Stop[] {
  const stops: Stop[] = pull.plan ? [{ id: ATLANTIS, state: planState(pull.plan, asked), plan: pull.plan }] : [];
  for (const robot of pull.robots ?? []) stops.push({ id: robot.id, state: ROBOT[robot.state], robot });
  return stops.sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state));
}

/** The stop open: the one you picked, none once you closed it, else the first that failed. */
export function openStop(stops: Stop[], picked: string | null | undefined): Stop | undefined {
  return stops.find((stop) => (picked === undefined ? stop.state === "bad" : stop.id === picked));
}
