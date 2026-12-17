/**
 * Settings → General → The app: opening at login, the update check (#127) and the
 * language (#154).
 */

import { button } from "../../shared/dom";
import { fromRust, type Language, t } from "../../shared/i18n";
import { api, type AutostartStatus, type UpdateStatus } from "../../shared/ipc";
import { badge, errorLine, group, pageTitle, row, saved, section, segmented, setBadge, setText, switchRow, type Tone } from "../../shared/ui/kit";
import { apply, changed, S } from "../state";

let draw: () => void = () => undefined;
let startupBusy = false;
let languageBusy = false;
/** The update check's first read failed and said so: gone once a status comes. */
let updatesUnread = false;

export function startupLabel({ available, enabled }: AutostartStatus): string {
  return !available ? t("startup.unavailable") : enabled ? t("startup.on") : t("common.off");
}

export function updatesLabel({ state, version, message }: UpdateStatus): string {
  return {
    unsupported: t("updates.unsupported"),
    off: t("common.off"),
    idle: t("updates.idle"),
    checking: t("common.checking"),
    downloading: t("updates.downloading", version ?? ""),
    ready: t("updates.ready", version ?? ""),
    error: message ? fromRust(message) : t("updates.failed"),
  }[state];
}

/** The badge of the update check: up to date, a version ready, or nothing to say. */
export function updatesBadge({ state }: UpdateStatus): [string, Tone] {
  if (state === "idle") return [t("tile.upToDate"), "ok"];
  if (state === "ready") return [t("tile.ready"), "warn"];
  if (state === "error") return [t("tile.failed"), "warn"];
  return ["", ""];
}

export function generalPart(page: HTMLElement): void {
  const startupError = errorLine();
  const startup = switchRow(t("block.startup"), t("startup.note"), (on) => void setStartup(on, startupError));

  const updatesError = errorLine();
  const updatesSwitch = switchRow(t("updates.switch"), t("updates.note"), (on) => void apply(() => api.updatesSetEnabled(on), updatesError, draw));
  const version = row("");
  const versionBadge = badge("");
  // Over the island's conversations, the island asks first (#265).
  const restart = button("btn-primary", t("updates.restart"), () => void apply(() => api.updatesStart(), updatesError, draw));
  version.root.append(versionBadge, restart);
  const updates = section(t("block.updates"));
  updates.append(group(updatesSwitch.root, version.root, updatesError));

  const languageError = errorLine();
  const languages = segmented<Language | null>(t("block.language"), [[null, t("language.system")], ["en", "English"], ["pt", "Português"]], (choice) => void setLanguageChoice(choice, languageError));
  // Each language's own name, said in it.
  const [, english, portuguese] = [...languages.el.children] as HTMLElement[];
  if (english) english.lang = "en";
  if (portuguese) portuguese.lang = "pt-BR";
  const language = section(t("block.language"));
  language.append(group(row(t("language.row"), t("language.note"), languages.el).root, languageError));

  page.append(pageTitle(t("nav.general"), t("page.general")), group(startup.root, startupError), updates, language);

  draw = () => {
    const now = S.startup;
    startup.root.hidden = !now;
    if (now) {
      startup.control.set(now.enabled);
      // A copy that cannot open at login says so; one turned on can still be turned off.
      startup.control.el.disabled = startupBusy || (!now.available && !now.enabled);
      setText(startup.desc, now.available ? t("startup.note") : t("startup.unavailable"));
    } else if (S.startupError) {
      setText(startupError, S.startupError);
    }

    const status = S.updates;
    updates.hidden = !status && !S.updatesError;
    if (status) {
      const supported = status.state !== "unsupported";
      updatesSwitch.root.hidden = !supported;
      version.root.hidden = false;
      if (updatesUnread) setText(updatesError, "");
      updatesUnread = false;
      updatesSwitch.control.set(status.enabled === true);
      version.title.textContent = S.version ? t("updates.version", S.version) : t("block.updates");
      // Up to date or off, the badge and the switch already say it.
      setText(version.desc, status.state === "idle" || status.state === "off" ? "" : updatesLabel(status));
      setBadge(versionBadge, ...updatesBadge(status));
      restart.hidden = status.state !== "ready";
    } else if (S.updatesError) {
      version.root.hidden = true;
      updatesSwitch.root.hidden = true;
      setText(updatesError, S.updatesError);
      updatesUnread = true;
    }

    languages.set(S.island?.language_choice ?? null);
    languages.disable(languageBusy || !S.island);
  };
  draw();
}

/** Nothing tells when it changes in the other place Settings is in, or in the system's own: read when shown. */
export async function refreshStartup(): Promise<void> {
  if (startupBusy || !S.startup) return;
  const before = S.startup;
  const now = await api.autostartStatus().catch(() => before);
  // Changed here meanwhile: that is newer.
  if (startupBusy || S.startup !== before) return;
  S.startup = now;
  draw();
  changed();
}

async function setStartup(enabled: boolean, error: HTMLElement): Promise<void> {
  if (startupBusy) return;
  startupBusy = true;
  draw();
  try {
    S.startup = await api.autostartSet(enabled);
    S.startupError = null;
    setText(error, "");
    saved();
  } catch (reason) {
    setText(error, fromRust(String(reason)));
  }
  startupBusy = false;
  draw();
  changed();
}

/** English, Portuguese, or the system's; every window follows at once (Settings opens again in it). */
async function setLanguageChoice(choice: Language | null, error: HTMLElement): Promise<void> {
  if (languageBusy) return;
  languageBusy = true;
  setText(error, "");
  draw();
  try {
    await api.languageSet(choice);
  } catch (reason) {
    setText(error, fromRust(String(reason)));
  } finally {
    languageBusy = false;
    draw();
  }
}

export const drawGeneral = (): void => draw();
