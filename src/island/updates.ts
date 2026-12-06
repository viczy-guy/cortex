import { button } from "../shared/dom";
import { t } from "../shared/i18n";
import type { UpdateStatus } from "../shared/ipc";

/** A ready update: a click shows the update screen, which installs and restarts. */
export function updateChip(status: UpdateStatus | null, install: () => void): HTMLElement[] {
  return status?.state === "ready" ? [button("btn-chip", t("updates.restart"), install)] : [];
}
