/**
 * Settings → Island: the lively mascot (#145), its size on the island
 * (#254), where the island sits (#184), on which screen, and the order of
 * its tabs (#255). Each choice shows what changes.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type IslandPosition, type IslandScreen, ISLAND_TABS, type IslandTab, MASCOT_SIZE, MASCOT_SIZES, type MascotSize } from "../../shared/ipc";
import { choices, errorLine, group, type Picker, pageTitle, row, section, sectionFoot, segmented, setText, stackRow, switchRow } from "../../shared/ui/kit";
import { momentMascot, resize } from "../../shared/mascot-moments";
import { apply, changed, S } from "../state";

export const POSITIONS: readonly IslandPosition[] = ["top", "left", "right", "bottom-left", "bottom-right"];
export const positionName = (position: IslandPosition): string => t(`position.${position}`);

let screens: IslandScreen[] | null = null;
let screensError: string | null = null;
let screensRevision = 0;
let draw: () => void = () => undefined;

/** A small screen with the island in its place. */
function miniScreen(position: IslandPosition): HTMLElement {
  const screen = el("span", `mini-screen pos-${position}`);
  screen.append(el("span", "mini-island"));
  return screen;
}

export function islandPage(page: HTMLElement): void {
  const loadError = errorLine();
  const content = el("div", "page-body");

  const livelyError = errorLine();
  const lively = switchRow(t("island.lively"), t("island.livelyNote"), (on) => void apply(() => api.islandSetLively(on), livelyError, draw));
  content.append(group(lively.root, livelyError));

  // The size: the closed island round the camera, under the menu bar, with the mascot in it.
  const sizeError = errorLine();
  const strip = el("div", "isl-strip");
  const bar = el("div", "isl-menubar");
  bar.append(el("b", undefined, "Ferlo"), el("span", undefined, t("island.menuFile")), el("span", undefined, t("island.menuEdit")), el("span", undefined, "10:41"));
  const pill = el("div", "isl-pill");
  const cell = el("span");
  const preview = momentMascot("island");
  cell.append(preview);
  const camera = el("span", "isl-camera");
  camera.append(el("i"));
  pill.append(cell, camera, el("span"));
  const note = el("span", "isl-strip-note", t("island.menuBar"));
  // A picture, but for its mascot: a click shows its reactions at that size.
  for (const part of [bar, camera, note]) part.setAttribute("aria-hidden", "true");
  strip.append(bar, pill, note);
  const sizeValue = el("span", "isl-size-value");
  const showSize = (size: MascotSize): void => {
    const { width, notch } = MASCOT_SIZE[size];
    pill.style.setProperty("--pill", `${notch}px`);
    resize(preview, width);
    sizeValue.textContent = t("island.sizeValue", Math.round(width * 0.6), notch);
  };
  const sizes = segmented(t("island.mascotSize"), MASCOT_SIZES.map((size) => [size, t(`island.mascotSize.${size}`)] as const), (size) => {
    showSize(size);
    void apply(() => api.islandSetMascotSize(size), sizeError, draw);
  });
  const sizeRow = el("div", "isl-size-row");
  sizeRow.append(sizes.el, sizeValue);
  const sizeSection = section(t("island.mascotSize"));
  sizeSection.append(group(stackRow(strip, sizeRow), sizeError), sectionFoot(t("island.mascotSizeNote")));

  // Where: a small screen for each place; dragged along its edge, it can come back to the middle.
  const positionError = errorLine();
  const positions = choices(t("island.position"), POSITIONS.map((value) => ({ value, label: positionName(value), preview: miniScreen(value) })), (value) => void apply(() => api.islandSetPosition(value), positionError, draw), "positions");
  const dragged = el("p", "choice-about");
  const center = button("btn-ghost btn-inline", t("island.center"), () => void apply(() => api.islandCenter(), positionError, draw));
  dragged.append(el("span", undefined, `${t("island.dragNote")} `), center);
  const positionSection = section(t("island.position"));
  positionSection.append(group(stackRow(positions.el, dragged), positionError));

  // On which screen: drawn again when the screens change.
  // A failed pick says why on its own line: a failed read of the screens has the other.
  const screenError = errorLine();
  const screensUnread = errorLine();
  const screenRow = row(t("island.screenRow"), t("island.screenNote"));
  let screenPicker: Picker<string | null> | null = null;
  let screenKey = "";
  const screenSection = section(t("island.screen"));
  screenSection.append(group(screenRow.root, screensUnread, screenError));

  // The tabs' order (#255): the island's own list, moved with the arrows here or by a drag on the island.
  const tabsError = errorLine();
  const tabRows = el("ol", "isl-tabs");
  tabRows.setAttribute("aria-label", t("island.tabs"));
  let order: IslandTab[] = [...ISLAND_TABS];
  const setOrder = (next: IslandTab[]): void => {
    order = next;
    drawTabs();
    void apply(() => api.islandSetTabs(next), tabsError, draw);
  };
  const reset = button("btn-ghost", t("island.tabsReset"), () => {
    // Disabled once done: the keyboard's focus goes on to the list.
    const had = document.activeElement === reset;
    setOrder([...ISLAND_TABS]);
    if (had) tabRows.querySelector<HTMLButtonElement>(".isl-tab-move:not(:disabled)")?.focus();
  });
  const move = (tab: IslandTab, by: -1 | 1): void => {
    const from = order.indexOf(tab);
    const to = from + by;
    if (from < 0 || to < 0 || to >= order.length) return;
    const next = [...order];
    [next[from], next[to]] = [next[to]!, next[from]!];
    setOrder(next);
  };
  const drawTabs = (): void => {
    // Moved, a row is drawn anew: the focus goes back to its arrow, or to the other one at an end.
    const had = document.activeElement instanceof HTMLElement && tabRows.contains(document.activeElement) ? document.activeElement.dataset.focus : undefined;
    tabRows.replaceChildren(...order.map((tab, i) => {
      const name = t(`tabs.${tab}`);
      const up = button("btn-ghost isl-tab-move", "↑", () => move(tab, -1));
      const down = button("btn-ghost isl-tab-move", "↓", () => move(tab, 1));
      up.setAttribute("aria-label", t("island.tabUp", name));
      down.setAttribute("aria-label", t("island.tabDown", name));
      up.dataset.focus = `${tab}-up`;
      down.dataset.focus = `${tab}-down`;
      up.disabled = i === 0;
      down.disabled = i === order.length - 1;
      const line = el("li", "row isl-tab");
      line.append(el("span", "isl-tab-n", String(i + 1)), el("span", "row-title", name), up, down);
      return line;
    }));
    reset.disabled = order.join() === ISLAND_TABS.join();
    if (!had) return;
    const again = tabRows.querySelector<HTMLButtonElement>(`[data-focus="${had}"]`);
    (again && !again.disabled ? again : again?.parentElement?.querySelector<HTMLButtonElement>(".isl-tab-move:not(:disabled)"))?.focus();
  };
  drawTabs();
  const tabsSection = section(t("island.tabs"), reset);
  tabsSection.append(group(tabRows, tabsError), sectionFoot(t("island.tabsNote")));

  content.append(sizeSection, positionSection, screenSection, tabsSection);
  page.append(pageTitle(t("nav.island"), t("page.island")), loadError, content);

  draw = () => {
    const prefs = S.island;
    setText(loadError, prefs ? "" : S.islandError ?? "");
    content.hidden = !prefs;
    if (!prefs) return;
    lively.control.set(prefs.lively);
    sizes.set(prefs.mascot_size);
    showSize(prefs.mascot_size);
    positions.set(prefs.position);
    if (prefs.tabs.join() !== order.join()) {
      order = [...prefs.tabs];
      drawTabs();
    }
    dragged.hidden = !prefs.drags;
    center.disabled = prefs.offset === null;
    const options: [string | null, string][] = [[null, t("island.mainScreen")]];
    for (const screen of screens ?? []) options.push([screen.name, `${screen.name} · ${screen.width} × ${screen.height}${screen.primary ? t("island.main") : ""}`]);
    if (screens && prefs.screen !== null && !screens.some(({ name }) => name === prefs.screen)) options.push([prefs.screen, t("island.notConnected", prefs.screen)]);
    const key = JSON.stringify(options);
    if (key !== screenKey || !screenPicker) {
      screenKey = key;
      screenPicker?.el.remove();
      screenPicker = segmented(t("island.screen"), options, (name) => void apply(() => api.islandSetScreen(name), screenError, draw));
      screenRow.root.append(screenPicker.el);
    }
    screenPicker.set(prefs.screen);
    setText(screensUnread, screensError ? fromRust(screensError) : "");
  };
  draw();
}

export const drawIsland = (): void => draw();

/** The screens connected, read again on a screen change (macOS) or when Settings comes forward. */
export async function refreshScreens(): Promise<void> {
  const revision = ++screensRevision;
  try {
    const connected = await api.islandScreens();
    if (revision !== screensRevision) return;
    screens = connected;
    screensError = null;
  } catch (error) {
    if (revision !== screensRevision) return;
    screensError = String(error);
  }
  draw();
  changed();
}
