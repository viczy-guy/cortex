/**
 * Settings → Reviewer (#86, ADR 0006): experimental, off by
 * default, it only reads. The controls are built once and kept: a request's
 * event redraws them while you type a name or an instruction.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type Reviewer, type ReviewLook } from "../../shared/ipc";
import { badge, errorLine, group, type Picker, pageTitle, row, saved, section, segmented, setText, stackRow, switchRow, type SwitchRow, swatches, textArea } from "../../shared/ui/kit";
import { S } from "../state";

const LOOKS: ReviewLook[] = ["logic", "security", "tests", "clarity", "performance"];
/** The colors to pick from: data for the user, not the app's own colors. */
const COLORS = ["#a78bfa", "#60a5fa", "#34d399", "#fbbf24", "#f472b6", "#22d3ee"];
const MAX_NAME = 24;
const MAX_INSTRUCTION = 300;

interface Controls {
  root: HTMLElement;
  on: SwitchRow;
  pulls: SwitchRow;
  pullsModel: Picker<Reviewer["pulls_model"]>;
  name: HTMLInputElement;
  color: Picker<string>;
  looks: Map<ReviewLook, HTMLButtonElement>;
  strictness: Picker<Reviewer["strictness"]>;
  model: Picker<Reviewer["model"]>;
  instruction: HTMLTextAreaElement;
  count: HTMLElement;
  error: HTMLElement;
  waiting: HTMLElement;
}

let controls: Controls | null = null;
let current: Reviewer | null = null;
let typing: number | undefined;
/** Leaving the window saves what is being written; built again (another language), only the fields in sight. */
let leave: () => void = () => undefined;
window.addEventListener("pagehide", () => leave());
/** The last save: an older one's reply arrives late and is not shown. */
let saving = 0;
/** Saves go one after the other: Rust runs them on any thread, and an older one applied last would undo a newer click. */
let queue: Promise<unknown> = Promise.resolve();
let pendingSaves = 0;

function save(change: Partial<Reviewer>): void {
  if (!current) return;
  const next = { ...current, ...change };
  current = next;
  if (controls) show(controls, next);
  // The switches have their own calls: an older copy here never turns one back on.
  const call = queue.then(() => ("on" in change ? api.requestsReviewerOn(next.on) : "pulls" in change ? api.analysisTurn(next.pulls === true) : api.requestsSetReviewer(next)));
  pendingSaves++;
  queue = call.catch(() => undefined).finally(() => { pendingSaves--; });
  const mine = ++saving;
  call.then((kept) => {
    if (mine !== saving) return;
    current = kept;
    if (controls) {
      setText(controls.error, "");
      show(controls, kept);
    }
    saved();
  }).catch(() => {
    if (mine === saving && controls) setText(controls.error, t("reviewer.notSaved"));
  });
}

/** A "?" beside a name that opens what the choice means, under it. */
function explained(line: HTMLElement, title: HTMLElement, help: string): void {
  const text = el("p", "explain-text", help);
  text.hidden = true;
  const toggle = button("explain", "?", () => {
    text.hidden = !text.hidden;
    toggle.setAttribute("aria-expanded", String(!text.hidden));
  });
  toggle.setAttribute("aria-label", t("reviewer.explain"));
  toggle.setAttribute("aria-expanded", "false");
  title.append(toggle);
  line.append(text);
}

export function reviewerPart(page: HTMLElement): void {
  page.append(pageTitle(t("nav.reviewer"), t("page.reviewer")), reviewerSection());
  showReviewer();
}

/** The section, built once; `showReviewer` fills it. */
function reviewerSection(): HTMLElement {
  const node = section(t("block.reviewer"), badge(t("ask.reviewer.experimental"), "exp"), badge(t("ask.reviewer.local"), "plain"));
  const waiting = el("p", "row-desc", t("cli.looking"));
  const root = group();
  root.hidden = true;
  node.append(waiting, root);

  const on = switchRow(t("reviewer.switch"), t("reviewer.note"), (value) => save({ on: value }));
  const pulls = switchRow(t("reviewer.pulls"), t("reviewer.pullsNote"), (value) => save({ pulls: value }));
  const pullsModel = segmented(t("reviewer.pullsModel"), (["fast", "same"] as const).map((choice) => [choice, t(`reviewer.pullsModel.${choice}`)] as const), (choice) => save({ pulls_model: choice }));

  const name = el("input", "text-input");
  name.type = "text";
  name.maxLength = MAX_NAME;
  name.setAttribute("aria-label", t("reviewer.name"));
  const commitName = (): void => {
    if (current && name.value.trim() !== current.name) save({ name: name.value });
  };
  name.addEventListener("change", commitName);
  name.addEventListener("keydown", (event) => {
    if (event.key === "Enter") name.blur();
  });

  const color = swatches(t("reviewer.color"), COLORS, (value) => save({ color: value }));

  const lookRow = el("div", "chips");
  const looks = new Map<ReviewLook, HTMLButtonElement>();
  for (const look of LOOKS) {
    const chip = el("button", "chip", t(`reviewer.look.${look}`));
    chip.type = "button";
    chip.addEventListener("click", () => {
      if (!current) return;
      const has = current.looks.includes(look);
      const next = has ? current.looks.filter((l) => l !== look) : [...current.looks, look];
      // At least one thing to look at.
      if (next.length > 0) save({ looks: next });
    });
    looks.set(look, chip);
    lookRow.append(chip);
  }
  const looksTitle = el("div", "row-title", t("reviewer.looks"));
  const looksLine = stackRow(looksTitle, lookRow);
  explained(looksLine, looksTitle, LOOKS.map((look) => t(`reviewer.lookHelp.${look}`)).join("\n\n"));

  const strictness = segmented(t("reviewer.strictness"), (["light", "normal", "strict"] as const).map((level) => [level, t(`reviewer.strict.${level}`)] as const), (level) => save({ strictness: level }));
  const strictLine = row(t("reviewer.strictness"), "", strictness.el);
  explained(strictLine.root.querySelector(".row-text")!, strictLine.title, t("reviewer.strictHelp"));

  const model = segmented(t("reviewer.model"), (["same", "fast"] as const).map((choice) => [choice, t(`reviewer.model.${choice}`)] as const), (choice) => save({ model: choice }));
  const modelLine = row(t("reviewer.model"), "", model.el);
  explained(modelLine.root.querySelector(".row-text")!, modelLine.title, t("reviewer.modelHelp"));

  const field = textArea(t("reviewer.instruction"), MAX_INSTRUCTION, t("reviewer.instructionExample"));
  const instruction = field.input;
  // Leaving the field, or the window, saves at once: the wait would lose it.
  const saveInstruction = (): void => {
    if (typing === undefined) return;
    window.clearTimeout(typing);
    typing = undefined;
    save({ instruction: instruction.value });
  };
  instruction.addEventListener("input", () => {
    window.clearTimeout(typing);
    // Saved once you rest, never through a redraw of the field.
    typing = window.setTimeout(saveInstruction, 600);
  });
  instruction.addEventListener("blur", saveInstruction);
  // Built again: what was being written in the fields before these goes first.
  leave();
  leave = () => {
    saveInstruction();
    commitName();
  };
  const instructionTitle = el("div", "row-title", t("reviewer.instruction"));
  const instructionLine = stackRow(instructionTitle, field.root);
  explained(instructionLine, instructionTitle, t("reviewer.instructionHelp"));

  const can = el("ul", "reviewer-can");
  for (const [allowed, key] of [
    [true, "reviewer.can.readFolder"],
    [true, "reviewer.can.readChanges"],
    [false, "reviewer.can.edit"],
    [false, "reviewer.can.run"],
    [false, "reviewer.can.network"],
  ] as const) {
    const line = el("li", allowed ? "yes" : "no");
    line.append(el("span", "reviewer-mark", allowed ? "✓" : "✕"), t(key));
    can.append(line);
  }

  const error = errorLine();
  root.append(
    on.root,
    pulls.root,
    row(t("reviewer.pullsModel"), "", pullsModel.el).root,
    row(t("reviewer.name"), "", name).root,
    row(t("reviewer.color"), "", color.el).root,
    looksLine,
    strictLine.root,
    modelLine.root,
    instructionLine,
    stackRow(el("div", "row-title", t("reviewer.can")), can),
    error,
  );
  controls = { root, on, pulls, pullsModel, name, color, looks, strictness, model, instruction, count: field.count, error, waiting };
  return node;
}

/** The reviewer as Rust has it; nothing while the view is not read yet. */
export function showReviewer(): void {
  const reviewer = S.requests?.reviewer ?? null;
  if (!controls || !reviewer) return;
  // A save on its way knows better: an event sent before it would undo a click.
  if (pendingSaves === 0) current = reviewer;
  controls.waiting.hidden = true;
  controls.root.hidden = false;
  show(controls, current ?? reviewer);
}

function show(c: Controls, reviewer: Reviewer): void {
  c.root.style.setProperty("--chip", reviewer.color);
  c.on.control.set(reviewer.on);
  c.pulls.control.set(reviewer.pulls === true);
  c.pullsModel.set(reviewer.pulls_model);
  if (document.activeElement !== c.name) c.name.value = reviewer.name;
  c.color.set(reviewer.color);
  // The state in words too, for a screen reader: the class only colors it.
  for (const [look, chip] of c.looks) chip.setAttribute("aria-pressed", String(reviewer.looks.includes(look)));
  c.strictness.set(reviewer.strictness);
  c.model.set(reviewer.model);
  if (document.activeElement !== c.instruction) {
    c.instruction.value = reviewer.instruction;
    c.count.textContent = `${reviewer.instruction.length}/${MAX_INSTRUCTION}`;
  }
}
