/**
 * Every piece of `src/shared/ui/kit.ts` on one page (#244), to look at them
 * side by side and in the light look (the system's, or the browser's
 * emulation). Only in development: `npm run dev`, then `/ui-kit.html`; the
 * build leaves it out (vite.config.ts lists the windows). Nobody but us sees
 * it, so its words are not translated.
 */

import { button, el } from "../shared/dom";
import {
  badge, banner, choices, emptyState, errorLine, group, item, pageTitle, row, saved, searchField, section, sectionFoot, segmented, setText,
  stackRow, swatches, switchRow, textArea,
} from "../shared/ui/kit";
import { momentMascot } from "../shared/mascot-moments";

const nothing = (): void => undefined;

const on = switchRow("A switch", "Its description: what it does, in a line or two.", () => saved());
on.control.set(true);
const off = switchRow("A switch, off", "", () => saved());
const size = segmented("Size", [["small", "Small"], ["medium", "Medium"], ["large", "Large"]] as const, () => saved());
size.set("small");
const picks = choices("Choices", [
  { value: "a", label: "Picked", sub: "with a line under it" },
  { value: "b", label: "Another" },
  { value: "c", label: "A third" },
], () => saved());
picks.set("a");
const colors = swatches("Colors", ["#5eead4", "#60a5fa", "#a78bfa", "#f472b6"], () => saved());
colors.set("#5eead4");
const failed = errorLine();
setText(failed, "A change that failed says why, under its row.");
const field = textArea("A text field", 300, "Up to 300 letters");

const rows = section("Rows", badge("3", "plain"));
rows.append(group(on.root, off.root, row("A choice in a line", "", size.el).root, row("Colors", "", colors.el).root, failed), sectionFoot("A section's foot: one more word about it."));

const picked = section("Choices with a preview");
picked.append(group(stackRow(picks.el)));

const pieces = section("Badges, buttons and fields");
pieces.append(group(
  item(badge("ok", "ok"), badge("needs you", "warn"), badge("plain", "plain"), badge("experimental", "exp"), badge("toneless")),
  item(button("btn-primary", "Primary", nothing), button("", "Default", nothing), button("btn-ghost", "Ghost", nothing), button("btn-ghost btn-danger", "Danger", nothing), button("", "Saved", saved)),
  stackRow(el("div", "row-title", "A text field"), field.root),
  stackRow(searchField("Search", nothing).box),
));

const empty = section("Empty, and something to do first");
empty.append(
  banner("Something to do first", "Said once, at the top of its page.", button("btn-primary", "Do it", nothing)),
  group(emptyState(momentMascot("empty"), "Nothing here yet", "The mascot sleeps where a list is empty.")),
);

const page = el("section", "page");
page.append(pageTitle("UI kit", "Every piece of the kit. Switch the system to light to see the light look."), rows, picked, pieces, empty);
document.getElementById("settings")!.append(page);
