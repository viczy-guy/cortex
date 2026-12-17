/**
 * Settings → Cleanup (#311): where it looks for your projects and the
 * folders nothing is taken from. Each is picked in the system's own window,
 * and Rust keeps them; taking one out of "never" is asked by the system.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type CleanupFolders, type CleanupList } from "../../shared/ipc";
import { errorLine, group, item, pageTitle, row, saved, section, sectionFoot, setText } from "../../shared/ui/kit";
import { asking } from "../state";

const LISTS: readonly CleanupList[] = ["look", "never"];

let folders: CleanupFolders | null = null;
let unread: string | null = null;
let busy = false;
let draw: () => void = () => undefined;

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
  page.append(pageTitle(t("nav.cleanup"), t("page.cleanup")), loadError, ...lists.map(({ node }) => node));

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
