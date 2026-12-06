/**
 * The first steps' state and count (#264), apart from their drawing so
 * `scripts/check-steps.mjs` can load it: type imports only.
 */

import type { GithubStatus, HooksPreview, UpdateStatus } from "../../shared/ipc";
import type { Mascot } from "../../shared/mascots";

/** Where the Claude Code step is. */
export type Onboarding =
  | { phase: "closed" }
  | { phase: "review"; preview: HooksPreview }
  | { phase: "done"; backupPath: string | null }
  | { phase: "error"; message: string };

export interface Steps {
  mascot: Mascot;
  /** `null` until Rust answers. */
  hooks: boolean | null;
  claude: Onboarding;
  updates: UpdateStatus | null;
  updatesError: string | null;
  github: GithubStatus | null;
}

/** The updates step only where the app updates itself, once its status is known. */
export const asksUpdates = (updates: UpdateStatus | null): updates is UpdateStatus => updates !== null && updates.state !== "unsupported";

/** The steps done, of how many: the mascot is always done; an answer either way does the updates. */
export function stepsDone(s: Steps): [done: number, of: number] {
  const updates = asksUpdates(s.updates);
  const done = 1 + Number(s.hooks === true) + Number(updates && s.updates?.enabled !== null) + Number(s.github?.state === "ok");
  return [done, updates ? 4 : 3];
}
