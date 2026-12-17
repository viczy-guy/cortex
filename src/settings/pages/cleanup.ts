/**
 * Settings → Cleanup: what it warns you about (#312), where it looks for
 * your projects and the folders nothing is taken from (#311). Each is picked in the system's own window,
 * and Rust keeps them; taking one out of "never" is asked by the system.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type CleanupFolders, type CleanupList, type CleanupWarning, DISK_UNDER } from "../../shared/ipc";
import { errorLine, group, item, pageTitle, row, saved, section, sectionFoot, segmented, setText, switchRow } from "../../shared/ui/kit";
import { apply, asking, S } from "../state";

/** The Mac says its memory and its programs, and Windows no disk yet. */
const MAC = /Mac OS X/.test(navigator.userAgent);
const DISK = !/Windows/.test(navigator.userAgent);
const LISTS: readonly CleanupList[] = ["look", "never"];

let folders: CleanupFolders | null = null;
let unread: string | null = null;
let busy = false;
let draw: () => void = () => undefined;
let drawWarnings: () => void = () => undefined;

/** `null` is a window closed or a no: nothing changed. */
async function change(run: () => Promise<CleanupFolders | null>, error: HTMLElement): Promise<void> {
  if (busy) return;
  busy = true;
  setText(error, "");
  draw();
  try {
    const now = await asking(run);
    if (now) {
      folders = now;
      saved();
    }
  } catch (reason) {
    setText(error, fromRust(String(reason)));
  }
  busy = false;
  draw();
}

/** Read again each time its page is shown: the other window may have changed them. */
export async function loadCleanupFolders(): Promise<void> {
  try {
    folders = await api.cleanupFolders();
    unread = null;
  } catch (reason) {
    folders = null;
    unread = fromRust(String(reason));
  }
  draw();
}

/** Its switches, the same ones Cleanup's own section has. */
function warnings(): HTMLElement {
  const error = errorLine();
  const turn = (about: CleanupWarning, note: string) => switchRow(t(`cleanup.warn.${about}`), note, (on) => void apply(() => api.cleanupWarn(about, on), error, drawWarnings));
  const memory = turn("memory", t("cleanup.warn.memoryNote"));
  const disk = turn("disk", t("cleanup.warn.diskOnce"));
  const under = segmented(t("cleanup.warn.under"), DISK_UNDER.map((gb) => [gb, `${gb} GB`] as const), (gb) => void apply(() => api.cleanupWarnUnder(gb), error, drawWarnings));
  const left = turn("left", t("cleanup.warn.leftNote"));
  const node = section(t("cleanup.warnings"));
  node.append(group(...(MAC ? [memory.root] : []), disk.root, row(t("cleanup.warn.under"), "", under.el).root, ...(MAC ? [left.root] : []), error), sectionFoot(t("cleanup.warn.foot")));
  drawWarnings = () => {
    const prefs = S.island;
    node.hidden = !prefs || !DISK;
    if (!prefs) return;
    memory.control.set(prefs.warn_memory);
    disk.control.set(prefs.warn_disk);
    under.set(prefs.warn_disk_under as (typeof DISK_UNDER)[number]);
    left.control.set(prefs.warn_left);
  };
  drawWarnings();
  return node;
}

export const drawCleanup = (): void => drawWarnings();

export function cleanupPart(page: HTMLElement): void {
  const loadError = errorLine();
  const lists = LISTS.map((list) => {
    const error = errorLine();
    const add = row(t(`folders.${list}None`), t(`folders.${list}Note`));
    const pick = button("", t("folders.pick"), () => void change(() => api.cleanupFolderPick(list), error));
    add.root.append(pick);
    const shown = el("div", "places");
    const node = section(t(`folders.${list}`));
    node.append(group(add.root, shown, error), sectionFoot(t(`folders.${list}Foot`)));
    return { list, node, add, pick, shown, error };
  });
  page.append(pageTitle(t("nav.cleanup"), t("page.cleanup")), warnings(), loadError, ...lists.map(({ node }) => node));

  draw = () => {
    setText(loadError, unread ?? "");
    for (const { list, node, add, pick, shown, error } of lists) {
      node.hidden = !folders;
      const names = folders?.[list] ?? [];
      add.title.textContent = names.length === 0 ? t(`folders.${list}None`) : t("folders.count", names.length);
      setText(add.desc, t(list === "look" && names.length > 0 ? "folders.lookSome" : `folders.${list}Note`));
      pick.disabled = busy;
      shown.hidden = names.length === 0;
      shown.replaceChildren(...names.map((name) => {
        const drop = button("", t("rules.remove"), () => void change(() => api.cleanupFolderDrop(list, name), error));
        drop.disabled = busy;
        drop.setAttribute("aria-label", t("folders.drop", name));
        return item(el("div", "row-text mono", name), drop);
      }));
    }
  };
  draw();
}
