/**
 * "Connect Claude Code": review the exact change to the settings file, then
 * install. Nothing is written until the user clicks Install on a diff they
 * can read — the write itself is done (and re-checked) by Rust.
 */

import { diffView } from "../shared/diff-view";
import type { HooksPreview } from "../shared/ipc";
import { button, el } from "../shared/dom";
import { fromRust, t } from "../shared/i18n";
import { aim, layeredMascot } from "../shared/mascot-layers";
import type { Mascot } from "../shared/mascots";
import { errorNote } from "./notch";

export type Onboarding =
  | { phase: "closed" }
  | { phase: "review"; preview: HooksPreview }
  | { phase: "done"; backupPath: string | null }
  | { phase: "error"; message: string };

export interface OnboardingActions {
  install: (token: string) => void;
  close: () => void;
}

export function onboardingCard(
  state: Exclude<Onboarding, { phase: "closed" }>,
  actions: OnboardingActions,
  mascot: Mascot,
): HTMLElement {
  const card = el("div", "card");
  // Connected, the mascot smiles and says so (#255): no title to read first.
  if (state.phase !== "done") {
    const head = el("div", "card-head");
    head.append(el("span", "title", t("island.connect")));
    card.append(head);
  }

  const footer = el("div", "actions");

  switch (state.phase) {
    case "review": {
      const { preview } = state;
      if (!preview.changes) {
        card.append(el("div", "note", t("hooks.already")));
        footer.append(button("btn-neutral", t("common.close"), actions.close));
        break;
      }
      card.append(
        el("div", "note", t("hooks.willAddTo", preview.settings_path)),
      );
      card.append(diffView(preview.diff));
      footer.append(button("btn-neutral", t("common.cancel"), actions.close));
      footer.append(button("btn-allow", t("hooks.install"), () => actions.install(preview.token)));
      break;
    }
    case "done": {
      const done = el("div", "state-done");
      const smiling = layeredMascot(mascot, { w: 44, island: true, float: "always", floatPx: 1.5, floatS: 4.2 }, "state-mascot");
      if (smiling) {
        smiling.root.classList.add("happy");
        aim(smiling, 0, 0.5, { turn: false, mood: false });
        done.append(smiling.root);
      }
      done.append(el("b", undefined, t("hooks.connectedTitle")), el("p", undefined, t("hooks.installed")));
      card.append(done);
      if (state.backupPath) {
        card.append(el("div", "note note-dim", t("hooks.backup", state.backupPath)));
      }
      footer.append(button("btn-neutral", t("common.close"), actions.close));
      break;
    }
    case "error":
      card.append(errorNote(fromRust(state.message)));
      footer.append(button("btn-neutral", t("common.close"), actions.close));
      break;
  }

  card.append(footer);
  return card;
}
