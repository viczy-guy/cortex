/**
 * Settings' cards and the parts each holds (#311): one list, drawn the same
 * in its window (`main.ts`) and in the island's section
 * (`src/island/settings/settings.ts`). A part is built once and kept.
 */

import { el } from "../shared/dom";
import { t } from "../shared/i18n";
import type { SettingsPage } from "../shared/ipc";
import { pageTitle } from "../shared/ui/kit";
import { aboutPart } from "./pages/about";
import { agentsPart } from "./pages/agents";
import { cleanupPart, loadCleanupFolders } from "./pages/cleanup";
import { generalPart } from "./pages/general";
import { githubPart } from "./pages/github";
import { islandPart } from "./pages/island";
import { lookPart } from "./pages/look";
import { musicPart } from "./pages/music";
import { noticesPart } from "./pages/notices";
import { overviewPart } from "./pages/overview";
import { reviewerPart } from "./pages/reviewer";
import { loadExtensions, skillsPart } from "./pages/skills";
import { suggestionPart } from "./pages/suggestion";
import { tasksPart } from "./pages/tasks";

const BUILD: Record<SettingsPage, (part: HTMLElement) => void> = {
  overview: overviewPart,
  notices: noticesPart,
  island: islandPart,
  look: lookPart,
  general: generalPart,
  skills: skillsPart,
  about: aboutPart,
  tasks: tasksPart,
  agents: agentsPart,
  reviewer: reviewerPart,
  github: githubPart,
  cleanup: cleanupPart,
  music: musicPart,
  suggestion: suggestionPart,
};

/** Every card, in the order both show them; several parts make one page, each under its title. */
const PARTS = {
  overview: ["overview"],
  personal: ["notices", "island", "look"],
  general: ["general", "skills", "about"],
  tasks: ["tasks"],
  agents: ["agents"],
  reviewer: ["reviewer"],
  github: ["github"],
  cleanup: ["cleanup"],
  music: ["music"],
  suggestion: ["suggestion"],
} as const satisfies Record<string, readonly SettingsPage[]>;
export type CardId = keyof typeof PARTS;
export const CARDS = Object.keys(PARTS) as CardId[];
export const partsOf = (card: CardId): readonly SettingsPage[] => PARTS[card];
export const cardOf = (part: SettingsPage): CardId => CARDS.find((card) => partsOf(card).includes(part))!;

/** Stroked 16 × 16 outlines, one path each. */
export const CARD_ICONS: Record<CardId, string> = {
  overview: "M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM9 9h5v5H9z",
  personal: "M8 1.8c2.6 3 4.2 5.2 4.2 7.4a4.2 4.2 0 0 1-8.4 0c0-2.2 1.6-4.4 4.2-7.4zM6.2 9.6a1.9 1.9 0 0 0 1.6 1.7",
  general: "M5.8 8a2.2 2.2 0 1 0 4.4 0a2.2 2.2 0 1 0-4.4 0M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M3.6 12.4L5 11M11 5l1.4-1.4",
  tasks: "M3.6 2.8h8.8a1.1 1.1 0 0 1 1.1 1.1v8.2a1.1 1.1 0 0 1-1.1 1.1H3.6a1.1 1.1 0 0 1-1.1-1.1V3.9a1.1 1.1 0 0 1 1.1-1.1zM5.2 8.2l2 2 3.6-4",
  agents: "M1.5 2.5h13v11h-13zM4.5 6.5l2 1.5-2 1.5M8.5 10h3",
  reviewer: "M1.6 8c1.6-2.9 3.8-4.3 6.4-4.3s4.8 1.4 6.4 4.3c-1.6 2.9-3.8 4.3-6.4 4.3S3.2 10.9 1.6 8zM6.2 8a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0",
  github: "M3 3.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M3 12.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M10 12.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0M4.5 5v6M11.5 11V7a2 2 0 0 0-2-2H8m1.5-1.8L7.7 5l1.8 1.8",
  cleanup: "M8 2v3M8 11v3M2 8h3M11 8h3M3.8 3.8l2.1 2.1M10.1 10.1l2.1 2.1M12.2 3.8l-2.1 2.1M5.9 10.1l-2.1 2.1",
  music: "M6 11.6V3.9l6.6-1.4v7.8M6 11.6a1.8 1.8 0 1 1-3.6 0a1.8 1.8 0 1 1 3.6 0zM12.6 10.3a1.8 1.8 0 1 1-3.6 0a1.8 1.8 0 1 1 3.6 0z",
  suggestion: "M5.8 11.2c0-1.2-1.9-2.2-1.9-4.6a4.1 4.1 0 0 1 8.2 0c0 2.4-1.9 3.4-1.9 4.6zM6.3 13.8h3.4",
};

/** A card's page. Several parts: its own title, a way to each, and each under its own. */
export function cardPage(card: CardId): HTMLElement {
  const page = el("section", "page");
  page.dataset.card = card;
  const ids = partsOf(card);
  const parts = ids.map((id) => {
    const part = el("div", ids.length > 1 ? "part part--under" : "part");
    part.dataset.part = id;
    BUILD[id](part);
    return part;
  });
  if (card === "personal" || card === "general") {
    const jump = el("nav", "page-jump");
    jump.setAttribute("aria-label", t("card.jump"));
    jump.append(...ids.map((id) => {
      const chip = el("button", "chip", t(`nav.${id}`));
      chip.type = "button";
      chip.addEventListener("click", () => toPart(page, id));
      return chip;
    }));
    page.append(pageTitle(t(`card.${card}`), t(card === "personal" ? "page.personal" : "page.card.general")), jump);
  }
  page.append(...parts);
  return page;
}

/** A page is about to be shown: what nothing tells of when it changes is read again. */
export function cardShown(card: CardId): void {
  if (card === "general") void loadExtensions(true);
  if (card === "cleanup") void loadCleanupFolders();
}

/** A page shown: from its top, or from one of its parts, when it is not the first thing there. */
export function toPart(page: HTMLElement, id: SettingsPage): void {
  page.querySelector(`[data-part="${id}"]`)?.scrollIntoView({ block: "start" });
}
