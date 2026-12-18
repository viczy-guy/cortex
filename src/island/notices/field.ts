/**
 * A text field in a notice's box (#91): the same node across the island's
 * redraws, so what you write, its caret and an accent being composed stay
 * while the island folds or a send fails. The island holds the keys while
 * one has them, from your click (ADR 0006).
 */

import { holdKeys } from "../box/ask";

export interface FieldOptions {
  placeholder: string;
  label: string;
  max: number;
  /** Something was written or deleted. */
  onInput: () => void;
  /** ⌘↩ (Ctrl+↩). */
  onSubmit: () => void;
  /** Esc: the field's own, never the island's. */
  onEscape: () => void;
  /** One line, for a search (#262): ↩ is `onSubmit` too. */
  line?: true;
  /** What is in it at first. */
  value?: string;
  /** ↩ is `onSubmit` and ⇧↩ breaks the line, as in the box: a conversation's reply (#263). */
  enterSends?: true;
}

interface Field {
  node: HTMLTextAreaElement | HTMLInputElement;
  options: FieldOptions;
  /** Where the caret was while the field had the keys; none once you left it. */
  caret: { start: number; end: number } | null;
}

const fields = new Map<string, Field>();
let composing = false;
let redraw = (): void => undefined;

// Another app took the keyboard: the field lets it go, and only a click in it takes it again.
window.addEventListener("blur", () => {
  for (const field of fields.values()) field.caret = null;
  holdKeys("field", false);
});

export function setFieldHooks(rerender: () => void): void {
  redraw = rerender;
}

/** An accent being composed in a field: the island waits for it to redraw. */
export const fieldComposing = (): boolean => composing;

/** What is written in the field for `key`. */
export const fieldText = (key: string): string => fields.get(key)?.node.value ?? "";

/** The field for `key`, as it was left; `focus` puts the keys in it once drawn (your click opened it). */
export function textField(key: string, options: FieldOptions, focus = false): HTMLTextAreaElement | HTMLInputElement {
  let field = fields.get(key);
  if (!field) {
    const node = options.line ? document.createElement("input") : document.createElement("textarea");
    if (node instanceof HTMLInputElement) {
      node.type = "search";
      node.className = "box-field box-field--line";
    } else {
      node.className = "box-field";
      node.rows = 3;
    }
    node.value = options.value ?? "";
    // Either one, to its events: an element.
    const events: HTMLElement = node;
    const made: Field = { node, options, caret: null };
    const keep = (): void => {
      made.caret = { start: node.selectionStart ?? 0, end: node.selectionEnd ?? 0 };
    };
    events.addEventListener("input", () => {
      keep();
      made.options.onInput();
    });
    for (const type of ["select", "keyup", "click"] as const) events.addEventListener(type, keep);
    events.addEventListener("focus", () => {
      keep();
      holdKeys("field", true);
    });
    events.addEventListener("blur", () => {
      // A redraw moves it, which blurs it in Chromium (WebView2) while still drawn: judged once
      // the island drew and gave the keys back. Only a blur with the field drawn, without them, is yours.
      queueMicrotask(() => {
        if (!node.isConnected || document.activeElement === node) return;
        made.caret = null;
        holdKeys("field", false);
      });
    });
    events.addEventListener("compositionstart", () => {
      composing = true;
    });
    events.addEventListener("compositionend", () => {
      composing = false;
      redraw();
    });
    events.addEventListener("keydown", (event) => {
      // Typing here moves nothing else on the island (its tabs, its cards).
      event.stopPropagation();
      // WebKit ends a composition before the Enter that confirms it: that Enter comes as 229.
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === "Enter" && (event.metaKey || event.ctrlKey || made.options.line || (made.options.enterSends && !event.shiftKey))) {
        event.preventDefault();
        made.options.onSubmit();
      } else if (event.key === "Escape") {
        event.preventDefault();
        made.options.onEscape();
      }
    });
    fields.set(key, made);
    field = made;
  }
  field.options = options;
  field.node.placeholder = options.placeholder;
  field.node.setAttribute("aria-label", options.label);
  field.node.maxLength = options.max;
  if (focus) field.caret = { start: field.node.value.length, end: field.node.value.length };
  return field.node;
}

/** Words written for you ("Ask to fix", #263): the field's text, the caret at `caret`, the keys in it once drawn. */
export function fillField(key: string, text: string, caret: number): void {
  const field = fields.get(key);
  if (!field) return;
  field.node.value = text;
  field.caret = { start: caret, end: caret };
}

/** Sent, or the box went for good: what was written goes. */
export function dropField(key: string): void {
  const field = fields.get(key);
  if (!field) return;
  fields.delete(key);
  if (field.caret) holdKeys("field", false);
}

/**
 * Called once the island drew: the field that had the keys, drawn again,
 * gets them back at its caret. One gone from sight (the island folded, its
 * box went) lets them go: only a click in it takes them again (ADR 0006).
 */
export function fieldsDrawn(): void {
  let held = false;
  for (const field of fields.values()) {
    if (!field.caret) continue;
    if (held || !field.node.isConnected) {
      field.caret = null;
      continue;
    }
    // Read first: the focus event itself notes the caret it finds.
    const { start, end } = field.caret;
    if (document.activeElement !== field.node) field.node.focus({ preventScroll: true });
    if (document.activeElement !== field.node) {
      field.caret = null;
      continue;
    }
    field.node.setSelectionRange(start, end);
    field.caret = { start, end };
    held = true;
  }
  if (!held) holdKeys("field", false);
}
