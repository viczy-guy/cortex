/**
 * The pieces a window builds its pages from (#244): a page's title, a
 * section, a card of rows, a switch, a segmented control, choices with a
 * preview, a badge, a banner, an empty state, a text field and the discreet
 * "Saved". Each is built once and set in place (`set`): a redraw never takes
 * the keyboard's focus away. The styles are in `kit.css`, in the windows'
 * tokens, so the light theme comes with them.
 */

import { el } from "../dom";
import { t } from "../i18n";

const SVG = "http://www.w3.org/2000/svg";

/** A stroked 16 × 16 outline, one path. */
export function icon(path: string, className = "icon"): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS(SVG, "path");
  line.setAttribute("d", path);
  svg.append(line);
  return svg;
}

/** A text that hides when there is none. */
export function setText(node: HTMLElement, text: string): void {
  node.textContent = text;
  node.hidden = text === "";
}

/** A page's title and the sentence of what it is for. */
export function pageTitle(title: string, about: string): HTMLElement {
  const head = el("header", "page-title");
  head.append(el("h1", undefined, title), el("p", undefined, about));
  return head;
}

/** A heading, with what sits beside it (a badge, a button); the caller adds its cards and notes. */
export function section(title: string, ...beside: Node[]): HTMLElement {
  const node = el("section", "section");
  const head = el("div", "section-head");
  head.append(el("h2", undefined, title), ...beside);
  node.append(head);
  return node;
}

/** The longer explanation, small, under a section's cards. */
export const sectionFoot = (text: string): HTMLElement => el("p", "section-foot", text);

/** A card of rows. */
export function group(...children: Node[]): HTMLElement {
  const node = el("div", "group");
  node.append(...children);
  return node;
}

export interface Row {
  root: HTMLElement;
  title: HTMLElement;
  desc: HTMLElement;
}

/** A setting: its name and a sentence on the left, the controls on the right. */
export function row(title: string, desc = "", ...end: Node[]): Row {
  const root = el("div", "row");
  const text = el("div", "row-text");
  const name = el("div", "row-title", title);
  const about = el("div", "row-desc");
  setText(about, desc);
  text.append(name, about);
  root.append(text, ...end);
  return { root, title: name, desc: about };
}

/** A row as wide as the card, for what does not fit beside a name: choices, a field. */
export function stackRow(...children: Node[]): HTMLElement {
  const node = el("div", "row-stack");
  node.append(...children);
  return node;
}

/** One thing of a list (a rule, an account) and what to do with it. */
export function item(...children: Node[]): HTMLElement {
  const node = el("div", "item");
  node.append(...children);
  return node;
}

export interface Switch {
  el: HTMLButtonElement;
  set(on: boolean): void;
}

/** On or off, flipped at once; the page sets it back if the change fails. */
export function switchControl(label: string, change: (on: boolean) => void): Switch {
  const node = el("button", "switch");
  node.type = "button";
  node.setAttribute("role", "switch");
  node.setAttribute("aria-label", label);
  const set = (on: boolean): void => node.setAttribute("aria-checked", String(on));
  set(false);
  node.addEventListener("click", () => {
    const on = node.getAttribute("aria-checked") !== "true";
    set(on);
    change(on);
  });
  return { el: node, set };
}

export interface SwitchRow extends Row {
  control: Switch;
}

export function switchRow(title: string, desc: string, change: (on: boolean) => void): SwitchRow {
  const control = switchControl(title, change);
  return { ...row(title, desc, control.el), control };
}

export interface Picker<T> {
  el: HTMLElement;
  set(value: T): void;
  /** Turned off while a change runs, or for good. */
  disable(off: boolean): void;
}

/** One of a few: a radio group, the arrow keys moving through it. */
function radios<T>(box: HTMLElement, label: string, options: { value: T; node: HTMLButtonElement }[], pick: (value: T) => void): Picker<T> {
  box.setAttribute("role", "radiogroup");
  box.setAttribute("aria-label", label);
  let picked: T | undefined;
  const set = (value: T): void => {
    picked = value;
    const any = options.some((o) => o.value === value);
    options.forEach((o, i) => {
      const on = o.value === value;
      o.node.setAttribute("aria-checked", String(on));
      // One stop for Tab: the picked one, or the first when none is.
      o.node.tabIndex = on || (!any && i === 0) ? 0 : -1;
    });
  };
  const choose = (value: T): void => {
    if (value === picked) return;
    set(value);
    pick(value);
  };
  for (const o of options) {
    o.node.type = "button";
    o.node.setAttribute("role", "radio");
    o.node.addEventListener("click", () => choose(o.value));
    box.append(o.node);
  }
  box.addEventListener("keydown", (event) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!step) return;
    const open = options.filter((o) => !o.node.disabled);
    const from = open.findIndex((o) => o.node === document.activeElement);
    const next = open[(from + step + open.length) % open.length];
    if (!next || from < 0) return;
    event.preventDefault();
    next.node.focus();
    choose(next.value);
  });
  // Nothing picked until the page sets it: no option claims to be.
  options.forEach((o, i) => {
    o.node.setAttribute("aria-checked", "false");
    o.node.tabIndex = i === 0 ? 0 : -1;
  });
  return {
    el: box,
    set,
    disable: (off) => options.forEach((o) => { o.node.disabled = off; }),
  };
}

/** A few short options side by side. */
export function segmented<T>(label: string, options: readonly (readonly [T, string])[], pick: (value: T) => void): Picker<T> {
  return radios(el("span", "segmented"), label, options.map(([value, text]) => ({ value, node: el("button", undefined, text) })), pick);
}

export interface Choice<T> {
  value: T;
  label: string;
  sub?: string;
  /** What changes, drawn: the choice is seen before it is made. */
  preview?: Node;
}

/** Options with a preview of each, in a grid. */
export function choices<T>(label: string, items: readonly Choice<T>[], pick: (value: T) => void, className = ""): Picker<T> {
  const options = items.map((choice) => {
    const node = el("button", "choice");
    if (choice.preview) {
      const frame = el("span", "preview");
      frame.append(choice.preview);
      node.append(frame);
    }
    node.append(el("b", undefined, choice.label));
    if (choice.sub) node.append(el("small", undefined, choice.sub));
    return { value: choice.value, node };
  });
  return radios(el("div", `choices ${className}`.trim()), label, options, pick);
}

/** Colors to pick from, as round swatches. */
export function swatches(label: string, colors: readonly string[], pick: (color: string) => void): Picker<string> {
  const options = colors.map((color) => {
    const node = el("button", "swatch");
    node.style.background = color;
    node.title = color;
    node.setAttribute("aria-label", t("look.color", color));
    return { value: color, node };
  });
  return radios(el("span", "swatches"), label, options, pick);
}

export type Tone = "ok" | "warn" | "plain" | "exp" | "";

/** A short state beside a name: "Connected", "2", "experimental". */
export function badge(text: string, tone: Tone = ""): HTMLElement {
  const node = el("span");
  setBadge(node, text, tone);
  return node;
}

export function setBadge(node: HTMLElement, text: string, tone: Tone = ""): void {
  // Only the tone changes: a class of its own (the sidebar's `count`) stays.
  node.classList.remove("ok", "warn", "plain", "exp");
  node.classList.add("badge", ...(tone ? [tone] : []));
  setText(node, text);
}

/** Something to do before the page works, said once at its top. */
export function banner(title: string, text: string, ...actions: Node[]): HTMLElement {
  const node = el("div", "banner");
  const words = el("div");
  words.append(el("b", undefined, title), el("span", undefined, text));
  node.append(el("i", undefined, "!"), words, ...actions);
  return node;
}

/** An empty list: the mascot asleep, what is missing and how it fills. */
export function emptyState(figure: Node | null, title: string, text: string): HTMLElement {
  const node = el("div", "empty");
  if (figure) node.append(figure);
  node.append(el("b", undefined, title), el("p", undefined, text));
  return node;
}

/** What went wrong, in plain words, where it happened; hidden while there is nothing. */
export function errorLine(): HTMLElement {
  const node = el("p", "error-line");
  node.setAttribute("role", "alert");
  node.hidden = true;
  return node;
}

export interface TextArea {
  root: HTMLElement;
  input: HTMLTextAreaElement;
  count: HTMLElement;
}

/** A field for a few lines, with how many characters are left. */
export function textArea(label: string, max: number, placeholder = ""): TextArea {
  const root = el("div", "field-box");
  const input = el("textarea", "field");
  input.maxLength = max;
  input.rows = 3;
  input.placeholder = placeholder;
  input.setAttribute("aria-label", label);
  const count = el("small", "field-count", `0/${max}`);
  input.addEventListener("input", () => { count.textContent = `${input.value.length}/${max}`; });
  root.append(input, count);
  return { root, input, count };
}

/** A search box: a magnifier and the field. */
export function searchField(label: string, onInput: (query: string) => void): { box: HTMLElement; input: HTMLInputElement } {
  const box = el("div", "search");
  const input = el("input");
  input.type = "search";
  input.placeholder = label;
  input.setAttribute("aria-label", label);
  input.addEventListener("input", () => onInput(input.value));
  box.append(icon("M3 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0M10 10l4 4"), input);
  return { box, input };
}

/** Lower case and no accents: "Ação" is found by "acao". */
export const fold = (text: string): string => text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");

let toast: HTMLElement | null = null;
let toastWords: HTMLElement | null = null;
let toastTimer: number | undefined;

/** "Saved ✓" in the corner, after a change took. */
export function saved(): void {
  if (!toast || !toastWords) {
    toast = el("div", "toast");
    toast.setAttribute("role", "status");
    toastWords = el("span");
    toast.append(el("i", undefined, "✓"), toastWords);
  }
  // Over the pages: the window's own body, or the island's section.
  const host = document.querySelector("body.kit, .set-page");
  if (host && toast.parentElement !== host) host.append(toast);
  const node = toast;
  const words = toastWords;
  // Written anew each time: a screen reader says it again.
  words.textContent = "";
  requestAnimationFrame(() => {
    words.textContent = t("ui.saved");
    node.classList.add("on");
  });
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => node.classList.remove("on"), 1300);
}
