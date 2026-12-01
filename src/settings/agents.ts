/**
 * Settings → Agents (#86, ADR 0006): where Ferlo found the CLIs the box
 * starts, and the mini reviewer's settings. The controls are built once and
 * kept: a request's event redraws them while you type a name or a rule.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type RequestsView, type Reviewer, type ReviewLook } from "../shared/ipc";

const LOOKS: ReviewLook[] = ["logic", "security", "tests", "clarity", "performance"];
const COLORS = ["#a78bfa", "#60a5fa", "#34d399", "#fbbf24", "#f472b6", "#22d3ee"];
const MAX_NAME = 24;
const MAX_INSTRUCTION = 300;

/** "Ask from the island": each CLI, found or how to get it. */
export function renderCli(block: HTMLElement, view: RequestsView | null): void {
  block.replaceChildren(el("div", "note", t("cli.note")));
  for (const id of ["claude-code", "codex"] as const) {
    const agent = view?.agents.find((a) => a.id === id);
    const row = el("div", "status-row cli-row");
    const name = id === "claude-code" ? "Claude Code" : "Codex";
    row.append(el("span", `state-dot ${agent?.path ? "ok" : "off"}`), el("b", undefined, name));
    if (agent?.path) {
      const path = el("code", "cli-path", agent.path);
      path.title = agent.path;
      row.append(path);
    } else {
      row.append(el("span", "cli-missing", view ? t("cli.missing", name) : t("cli.looking")));
    }
    block.append(row);
  }
}

interface Controls {
  root: HTMLElement;
  on: HTMLButtonElement;
  onText: HTMLElement;
  name: HTMLInputElement;
  swatches: HTMLButtonElement[];
  looks: Map<ReviewLook, HTMLButtonElement>;
  strictness: Map<Reviewer["strictness"], HTMLButtonElement>;
  model: Map<Reviewer["model"], HTMLButtonElement>;
  instruction: HTMLTextAreaElement;
  count: HTMLElement;
  error: HTMLElement;
}

let controls: Controls | null = null;
let current: Reviewer | null = null;
let typing: number | undefined;
/** The last save: an older one's reply arrives late and is not shown. */
let saving = 0;
/** Saves go one after the other: Rust runs them on any thread, and an older one applied last would undo a newer click. */
let saved: Promise<unknown> = Promise.resolve();
let pendingSaves = 0;

/** The mini reviewer's settings: experimental, off by default, only reads. */
export function renderReviewer(block: HTMLElement, reviewer: Reviewer | null): void {
  if (!reviewer) {
    block.replaceChildren(el("div", "note", t("cli.looking")));
    return;
  }
  // A save on its way knows better: an event sent before it would undo a click.
  if (pendingSaves === 0) current = reviewer;
  if (!controls) {
    controls = build();
    block.replaceChildren(controls.root);
  }
  show(controls, reviewer);
}

function save(change: Partial<Reviewer>): void {
  if (!current) return;
  const next = { ...current, ...change };
  current = next;
  if (controls) show(controls, next);
  // The switch has its own call: an older copy here never turns it back on.
  const call = saved.then(() => ("on" in change ? api.requestsReviewerOn(next.on) : api.requestsSetReviewer(next)));
  pendingSaves++;
  saved = call.catch(() => undefined).finally(() => { pendingSaves--; });
  const mine = ++saving;
  call.then((kept) => {
    if (mine !== saving) return;
    current = kept;
    if (controls) {
      controls.error.hidden = true;
      show(controls, kept);
    }
  }).catch(() => {
    if (mine === saving && controls) controls.error.hidden = false;
  });
}

/** A label, and a "!" that opens what the choice means, below it, full width. */
function field(label: string, control: HTMLElement, help?: string): HTMLElement {
  const row = el("div", "reviewer-field");
  const head = el("div", "reviewer-label");
  head.append(el("span", undefined, label));
  row.append(head);
  if (help) {
    const text = el("p", "explain-text", help);
    text.hidden = true;
    const toggle = button("explain", "!", () => {
      text.hidden = !text.hidden;
      toggle.setAttribute("aria-expanded", String(!text.hidden));
    });
    toggle.setAttribute("aria-label", t("reviewer.explain"));
    toggle.setAttribute("aria-expanded", "false");
    head.append(toggle);
    row.append(text);
  }
  row.append(control);
  return row;
}

function build(): Controls {
  const root = el("div", "reviewer");
  const intro = el("div", "reviewer-intro");
  intro.append(el("span", "ask-chip", t("ask.reviewer.experimental")), el("span", "ask-chip", t("ask.reviewer.local")));
  root.append(intro, el("p", "note", t("reviewer.note")));

  const switchRow = el("div", "status-row");
  const onText = el("span", "reviewer-on");
  const on = button("btn-allow", "", () => save({ on: !(current?.on ?? false) }));
  switchRow.append(onText, on);
  root.append(switchRow);

  const name = el("input", "reviewer-name");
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
  root.append(field(t("reviewer.name"), name));

  const palette = el("span", "palette");
  const swatches = COLORS.map((color) => {
    const dot = el("button", "swatch");
    dot.type = "button";
    dot.style.setProperty("--swatch", color);
    dot.style.background = color;
    dot.title = color;
    dot.setAttribute("aria-label", t("look.color", color));
    dot.addEventListener("click", () => save({ color }));
    palette.append(dot);
    return dot;
  });
  root.append(field(t("reviewer.color"), palette));

  const lookRow = el("div", "reviewer-chips");
  const looks = new Map<ReviewLook, HTMLButtonElement>();
  for (const look of LOOKS) {
    const chip = button("reviewer-chip", t(`reviewer.look.${look}`), () => {
      if (!current) return;
      const has = current.looks.includes(look);
      const next = has ? current.looks.filter((l) => l !== look) : [...current.looks, look];
      // At least one thing to look at.
      if (next.length > 0) save({ looks: next });
    });
    looks.set(look, chip);
    lookRow.append(chip);
  }
  root.append(field(t("reviewer.looks"), lookRow, LOOKS.map((look) => t(`reviewer.lookHelp.${look}`)).join("\n\n")));

  const strictRow = el("div", "reviewer-chips");
  const strictness = new Map<Reviewer["strictness"], HTMLButtonElement>();
  for (const level of ["light", "normal", "strict"] as const) {
    const chip = button("reviewer-chip", t(`reviewer.strict.${level}`), () => save({ strictness: level }));
    strictness.set(level, chip);
    strictRow.append(chip);
  }
  root.append(field(t("reviewer.strictness"), strictRow, t("reviewer.strictHelp")));

  const modelRow = el("div", "reviewer-chips");
  const model = new Map<Reviewer["model"], HTMLButtonElement>();
  for (const choice of ["same", "fast"] as const) {
    const chip = button("reviewer-chip", t(`reviewer.model.${choice}`), () => save({ model: choice }));
    model.set(choice, chip);
    modelRow.append(chip);
  }
  root.append(field(t("reviewer.model"), modelRow, t("reviewer.modelHelp")));

  const instruction = el("textarea", "reviewer-instruction");
  instruction.rows = 3;
  instruction.maxLength = MAX_INSTRUCTION;
  instruction.placeholder = t("reviewer.instructionExample");
  instruction.setAttribute("aria-label", t("reviewer.instruction"));
  const count = el("small", "reviewer-count");
  instruction.addEventListener("input", () => {
    count.textContent = `${instruction.value.length}/${MAX_INSTRUCTION}`;
    window.clearTimeout(typing);
    // Saved once you rest, never through a redraw of the field.
    typing = window.setTimeout(saveInstruction, 600);
  });
  // Leaving the field, or the window, saves at once: the wait would lose it.
  const saveInstruction = (): void => {
    if (typing === undefined) return;
    window.clearTimeout(typing);
    typing = undefined;
    save({ instruction: instruction.value });
  };
  instruction.addEventListener("blur", saveInstruction);
  window.addEventListener("pagehide", () => {
    saveInstruction();
    commitName();
  });
  const instructionBox = el("div", "reviewer-instruction-box");
  instructionBox.append(instruction, count);
  root.append(field(t("reviewer.instruction"), instructionBox, t("reviewer.instructionHelp")));

  const can = el("ul", "reviewer-can");
  for (const [allowed, key] of [
    [true, "reviewer.can.readFolder"],
    [true, "reviewer.can.readChanges"],
    [false, "reviewer.can.edit"],
    [false, "reviewer.can.run"],
    [false, "reviewer.can.network"],
  ] as const) {
    const item = el("li", allowed ? "yes" : "no");
    item.append(el("span", "reviewer-mark", allowed ? "✓" : "✕"), t(key));
    can.append(item);
  }
  root.append(field(t("reviewer.can"), can));

  const error = el("div", "note note-error", t("reviewer.notSaved"));
  error.hidden = true;
  root.append(error);
  return { root, on, onText, name, swatches, looks, strictness, model, instruction, count, error };
}

function show(c: Controls, reviewer: Reviewer): void {
  c.root.style.setProperty("--reviewer", reviewer.color);
  c.onText.textContent = t(reviewer.on ? "reviewer.isOn" : "reviewer.isOff", reviewer.name);
  c.on.textContent = t(reviewer.on ? "common.turnOff" : "common.turnOn");
  c.on.className = `btn ${reviewer.on ? "btn-neutral" : "btn-allow"}`;
  if (document.activeElement !== c.name) c.name.value = reviewer.name;
  // The state in words too, for a screen reader: the class only colors it.
  const mark = (node: HTMLButtonElement, className: string, on: boolean): void => {
    node.classList.toggle(className, on);
    node.setAttribute("aria-pressed", String(on));
  };
  for (const dot of c.swatches) mark(dot, "selected", dot.title === reviewer.color);
  for (const [look, chip] of c.looks) mark(chip, "on", reviewer.looks.includes(look));
  for (const [level, chip] of c.strictness) mark(chip, "on", reviewer.strictness === level);
  for (const [choice, chip] of c.model) mark(chip, "on", reviewer.model === choice);
  if (document.activeElement !== c.instruction) {
    c.instruction.value = reviewer.instruction;
    c.count.textContent = `${reviewer.instruction.length}/${MAX_INSTRUCTION}`;
  }
}
