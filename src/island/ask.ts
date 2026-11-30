/**
 * The box (#86, ADR 0006): a click on the mascot opens it. Who answers
 * (Claude Code, the Codex, the terminal) are round icons; what you ask goes
 * in one field with its icon; under it, where it runs. Enter sends, Esc
 * closes. Three ways to show it (Personalization): the row of icons over the
 * field, one field alone (its icon, or Tab, shows the row), or a fan out of
 * the closed island (a pick opens the field).
 * Only a gesture here starts an agent: nothing that arrives writes in it.
 *
 * View state only: the requests themselves live in Rust.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type BoxLayout, type RequestAgent, type RequestsView, type Reviewer } from "../shared/ipc";
import { agentGlyph, agentName } from "./notch";
import { blurTerminal, endTerminal, startTerminal, terminalDrawn, terminalError, terminalFocused, terminalHost, terminalState } from "./terminal";

type Who = RequestAgent | "terminal";
/** What a click in the fan asks for: one of them, or your own agents' notice. */
export type FanPick = Who | "yours";

/** A request as you sent it: what "Trust and send" sends, exactly. */
interface Pending {
  agent: RequestAgent;
  model: string;
  folder: string;
  prompt: string;
  resume: string | null;
}

/** Going on with a request's conversation ("Reply" in the Requests tab). */
export interface Resume {
  session: string;
  agent: RequestAgent;
  folder: string;
  prompt: string;
}

const MAX_PROMPT = 20_000;
/** Five lines of the field. */
const MAX_FIELD_HEIGHT = 96;

const state = {
  open: false,
  who: "claude-code" as Who,
  models: { "claude-code": "", codex: "" } as Record<RequestAgent, string>,
  folder: null as string | null,
  draft: "",
  menu: null as "folder" | "model" | "yours" | null,
  /** The request waiting for "Trust this folder?", its folder as the system resolves it. */
  trust: null as Pending | null,
  trusting: false,
  /** The system's folder picker is open: the island's blur is not a click elsewhere. */
  picking: false,
  /** An input method is composing a character: the island does not redraw meanwhile. */
  composing: false,
  /** Opened: the keyboard is taken once the box is drawn, not before. */
  wantKeys: false,
  keysTaken: false,
  error: null as string | null,
  sending: false,
  resume: null as Resume | null,
  /** The last choices, taken once from the log. */
  seeded: false,
  /** The terminal drawn taller (its ⤢). */
  bigTerminal: false,
  layout: "row" as BoxLayout,
  /** One field: the row shows while you pick (its icon, or Tab). */
  rowShown: false,
  /** The keys go to the row's icon once it is drawn (Tab in one field). */
  focusPuck: false,
  /** A pick: the keys go where the one picked takes them (its field, its shell), not back to the icon clicked. */
  focusField: false,
  /** The fan is out of the closed island. */
  fan: false,
  /** Who answers was picked (the fan, the row): the log's last one does not take its place. */
  chosen: false,
};

/** The reviewer as it comes (`Reviewer::default` in cortex-core): nobody adjusted it. */
const asItCame = (r: Reviewer): boolean =>
  [...r.looks].sort().join() === "logic,security,tests" && r.strictness === "normal" && r.model === "same" && r.instruction === "";

/** The terminal had the keys when the island redrew: they go back to it. */
let terminalHadFocus = false;
/** One of the row's icons had the keys when the island redrew: they go back to it. */
let puckHadFocus: string | null = null;

let rerender: () => void = () => {
  /* Set by the island. */
};
let sent: (id: string) => void = () => {
  /* Set by the island. */
};

/** One text field across redraws: an agent's event redraws the island while you type. */
let area: HTMLTextAreaElement | null = null;
let focus: { start: number; end: number } | null = null;

export function setAskHooks(redraw: () => void, onSent: (id: string) => void): void {
  rerender = redraw;
  sent = onSent;
}

export const asking = (): boolean => state.open;
export const askLayout = (): BoxLayout => state.layout;
export const fanOpen = (): boolean => state.fan;

/** Personalization: how the box appears; a fan out already goes. */
export function setAskLayout(layout: BoxLayout): void {
  state.layout = layout;
  if (layout !== "fan") closeFan();
}

/** The mascot's click with the fan: its icons come out; the island stays closed. It takes the keys, as the box does: Esc puts the fan away, and a click elsewhere blurs it (Windows, Linux). */
export function openFan(): void {
  state.fan = true;
  if (state.keysTaken) return;
  state.keysTaken = true;
  void api.islandKeys(true).catch(() => { /* A click elsewhere still comes on macOS. */ });
}

/** The fan goes; the keys go back unless the box took over from it. */
export function closeFan(): void {
  if (!state.fan) return;
  state.fan = false;
  if (state.open || !state.keysTaken) return;
  state.keysTaken = false;
  void api.islandKeys(false).catch(() => { /* The keyboard comes back with the next click elsewhere. */ });
}
export const askPicking = (): boolean => state.picking;
export const askComposing = (): boolean => state.composing;

/** Opened by your click: the island may take the keyboard until it closes. `draft` fills the box ("Ask to fix"); `picked` is the fan's icon you clicked. */
export function openAsk(resume?: Resume, draft?: string, picked?: FanPick): void {
  state.open = true;
  state.fan = false;
  state.menu = null;
  state.error = null;
  state.trust = null;
  state.rowShown = false;
  state.resume = resume ?? null;
  if (resume) {
    state.who = resume.agent;
    state.folder = resume.folder;
  }
  if (picked === "yours") state.menu = "yours";
  else if (picked) {
    // The click on the terminal's icon is the click that starts your shell (ADR 0006, 13).
    if (picked === "terminal" && terminalState() === "off") startTerminal(rerender);
    state.who = picked;
    state.chosen = true;
  }
  if (draft !== undefined) state.draft = draft;
  focus = { start: state.draft.length, end: state.draft.length };
  state.wantKeys = true;
}

/** Closed (Esc, ×, a click elsewhere): what you wrote waits for the next time. */
export function closeAsk(): void {
  if (!state.open) return;
  state.open = false;
  state.menu = null;
  state.trust = null;
  state.wantKeys = false;
  focus = null;
  area?.blur();
  blurTerminal();
  if (state.keysTaken) {
    state.keysTaken = false;
    void api.islandKeys(false).catch(() => {
      /* The keyboard comes back with the next click elsewhere. */
    });
  }
}

/** The last agent, model and folder, once, when the log first comes. */
function seed(view: RequestsView | null, folders: string[]): void {
  if (state.seeded || !view) return;
  state.seeded = true;
  if (!state.resume) {
    if (view.last.agent && !state.chosen) state.who = view.last.agent;
    state.folder = view.last.folder ?? folders[0] ?? null;
  }
  state.models = { "claude-code": view.last.claude_model, codex: view.last.codex_model };
}

/** The box, drawn again on every redraw; the text field is kept. */
export function askBox(view: RequestsView | null, sessionFolders: string[]): HTMLElement {
  const folders = [...new Set([...(state.folder ? [state.folder] : []), ...(view?.folders ?? []), ...sessionFolders])];
  seed(view, folders);
  const oneField = state.layout !== "row";
  const box = el("div", oneField ? "ask ask--field" : "ask");
  box.dataset.who = state.who;
  box.tabIndex = -1;
  // Esc closes the box from anywhere in it, unless a character is being
  // composed, or it is the shell's (vim, a pager).
  terminalHadFocus = terminalFocused();
  const focused = document.activeElement instanceof HTMLElement ? document.activeElement.closest<HTMLElement>(".ask .ask-puck") : null;
  puckHadFocus = focused?.dataset.who ?? null;
  box.addEventListener("keydown", (event) => {
    const live = terminalState() === "on" || terminalState() === "starting";
    const inShell = live && event.target instanceof Element && event.target.closest(".ask-term") !== null;
    if (event.key === "Escape" && !event.isComposing && !inShell) {
      event.preventDefault();
      closeAsk();
      rerender();
    }
  });
  // One field shows the row while you pick, and with the terminal, which has no field.
  if (!oneField || state.rowShown || state.who === "terminal") box.append(whoRow(view));
  if (state.menu === "yours") box.append(yoursNotice());
  if (state.trust) {
    box.append(trustPrompt(state.trust));
    return box;
  }
  if (state.resume) {
    const line = el("div", "ask-resume");
    line.append(el("span", undefined, t("ask.resuming")), el("span", "ask-resume-text", state.resume.prompt));
    line.append(button("btn-icon", "×", () => {
      state.resume = null;
      rerender();
    }));
    box.append(line);
  }
  if (state.who === "terminal") {
    box.append(terminalBlock());
    return box;
  }
  // With the reviewer on, the box says what it is, and what it misses, before you send (ADR 0006, 12).
  if (state.who === "claude-code" && view?.reviewer.on) box.append(reviewerBadge(view));
  box.append(field(oneField));
  if (state.error) box.append(el("div", "ask-error", errorText(state.error)));
  box.append(quietLine(view));
  if (oneField && !state.rowShown) box.append(el("div", "ask-hint", t("ask.tabHint")));
  if (state.menu === "folder") box.append(folderMenu(folders));
  if (state.menu === "model") box.append(modelMenu(view));
  return box;
}

/** Called once the island drew: the keyboard is taken (only now, the box in sight), and the text field gets back its focus and caret; with none (the trust question, the terminal), the box takes the focus, so Esc reaches it. */
export function askDrawn(): void {
  const box = document.querySelector<HTMLElement>(".ask");
  if (!state.open || !box) return;
  if (state.wantKeys) {
    state.wantKeys = false;
    state.keysTaken = true;
    void api.islandKeys(true).catch(() => {
      /* Typing then needs a click in the box. */
    });
  }
  // Tab in one field: the keys on the one answering now; a redraw while you pick keeps them on the same icon.
  const keysOn = state.focusPuck ? state.who : state.focusField ? null : puckHadFocus;
  state.focusPuck = false;
  state.focusField = false;
  puckHadFocus = null;
  const puck = keysOn ? box.querySelector<HTMLElement>(`.ask-puck[data-who="${keysOn}"]`) : null;
  if (puck) {
    puck.focus({ preventScroll: true });
    return;
  }
  if (state.who === "terminal" && !state.trust) {
    if (terminalState() === "on" || terminalState() === "starting") {
      // The keys go to the shell, unless you are on one of the box's own buttons.
      terminalDrawn(terminalHadFocus || !box.contains(document.activeElement));
      return;
    }
    // No shell running: its last words stay in sight, and the box keeps the focus, so Esc closes it.
    terminalDrawn(false);
    if (!box.contains(document.activeElement)) box.focus({ preventScroll: true });
    return;
  }
  if (area?.isConnected) {
    if (!focus) return;
    area.focus({ preventScroll: true });
    area.setSelectionRange(focus.start, focus.end);
  } else if (!box.contains(document.activeElement)) {
    box.focus({ preventScroll: true });
  }
}

function textField(): HTMLTextAreaElement {
  if (!area) {
    const node = document.createElement("textarea");
    node.className = "ask-text";
    node.rows = 1;
    node.maxLength = MAX_PROMPT;
    node.spellcheck = true;
    node.addEventListener("input", () => {
      state.draft = node.value;
      state.error = null;
      grow(node);
    });
    node.addEventListener("select", keepCaret);
    node.addEventListener("keyup", keepCaret);
    node.addEventListener("click", keepCaret);
    node.addEventListener("focus", keepCaret);
    node.addEventListener("blur", () => {
      // A redraw blurs it too: only a blur with the box still drawn is yours.
      if (node.isConnected && document.activeElement !== node) focus = null;
    });
    node.addEventListener("compositionstart", () => {
      state.composing = true;
    });
    node.addEventListener("compositionend", () => {
      state.composing = false;
      state.draft = node.value;
      rerender();
    });
    node.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        void submit();
      }
      // One field: Tab shows who can answer, the keys on the one answering now.
      if (event.key === "Tab" && !event.shiftKey && !event.isComposing && state.layout !== "row" && !state.rowShown) {
        event.preventDefault();
        state.rowShown = true;
        state.focusPuck = true;
        rerender();
      }
    });
    area = node;
  }
  area.placeholder = t(state.resume ? "ask.placeholderResume" : "ask.placeholder");
  area.setAttribute("aria-label", t("ask.placeholder"));
  if (area.value !== state.draft) area.value = state.draft;
  area.disabled = state.sending;
  // Measured once it is drawn: detached, it has no height.
  const node = area;
  requestAnimationFrame(() => grow(node));
  return area;
}

/** The field grows with what you write, up to five lines; then it scrolls. */
function grow(node: HTMLTextAreaElement): void {
  if (!node.isConnected) return;
  node.style.height = "auto";
  node.style.height = `${Math.min(node.scrollHeight, MAX_FIELD_HEIGHT)}px`;
}

function keepCaret(): void {
  if (area) focus = { start: area.selectionStart, end: area.selectionEnd };
}

/** The programs on the left, your own agents on the right (a notice, for now). */
function whoRow(view: RequestsView | null): HTMLElement {
  const row = el("div", "ask-who");
  for (const who of WHO) row.append(puck(who, view, () => pick(who)));
  row.append(el("span", "ask-sep"));
  const yours = button(`ask-yours${state.menu === "yours" ? " on" : ""}`, `+ ${t("ask.yours")}`, () => {
    state.menu = state.menu === "yours" ? null : "yours";
    rerender();
  });
  yours.append(el("span", "ask-new", t("ask.new")));
  row.append(yours);
  const close = button("btn-icon ask-close", "×", () => {
    closeAsk();
    rerender();
  });
  close.title = t("ask.close");
  close.setAttribute("aria-label", t("ask.close"));
  row.append(close);
  return row;
}

const WHO = ["claude-code", "codex", "terminal"] as const;

/** One who answers, a round icon in its color; the one answering now has its ring. */
function puck(who: Who, view: RequestsView | null, act: () => void): HTMLButtonElement {
  const found = who === "terminal" || !view || view.agents.some((a) => a.id === who && a.path !== null);
  const node = button(`ask-puck${state.who === who ? " on" : ""}${found ? "" : " missing"}`, "", act);
  node.dataset.who = who;
  node.append(who === "terminal" ? terminalGlyph() : agentGlyph(who));
  const name = who === "terminal" ? t("ask.terminal") : agentName(who);
  node.title = found ? name : t("ask.install", name);
  node.setAttribute("aria-label", node.title);
  node.setAttribute("aria-pressed", String(state.who === who));
  return node;
}

/** The fan (one of the three ways): the icons out of the closed island, in an arc; a click opens the field. */
export function fanNode(view: RequestsView | null, open: (picked: FanPick) => void): HTMLElement {
  const fan = el("div", "ask-fan");
  fan.setAttribute("role", "group");
  fan.setAttribute("aria-label", t("ask.fan"));
  const items: HTMLElement[] = WHO.map((who) => puck(who, view, () => open(who)));
  const yours = button("ask-puck ask-puck-add", "+", () => open("yours"));
  yours.title = t("ask.yours");
  yours.setAttribute("aria-label", t("ask.yours"));
  items.push(yours);
  const middle = (items.length - 1) / 2;
  items.forEach((item, i) => {
    item.style.setProperty("--i", String(i));
    // An arc: the outer ones hang lower.
    item.style.setProperty("--dy", `${Math.round(FAN_DROP * ((i - middle) / middle) ** 2)}px`);
    fan.append(item);
  });
  return fan;
}

/** How much lower the fan's outer icons hang than its middle ones. */
const FAN_DROP = 12;

/** The field: its icon (a click there, in one field, shows who can answer), what you write, Enter. */
function field(oneField: boolean): HTMLElement {
  const node = el("div", "ask-field");
  const who = state.who === "terminal" ? "claude-code" : state.who;
  let lead: HTMLElement;
  if (oneField) {
    lead = button(`ask-lead${state.rowShown ? " on" : ""}`, "", () => {
      state.rowShown = !state.rowShown;
      state.focusPuck = state.rowShown;
      rerender();
    });
    lead.title = t("ask.switch");
    lead.setAttribute("aria-label", `${agentName(who)} · ${t("ask.switch")}`);
    lead.setAttribute("aria-expanded", String(state.rowShown));
  } else {
    lead = el("span", "ask-lead");
  }
  lead.append(agentGlyph(who));
  const send = button("ask-send", "↵", () => void submit());
  send.title = t("ask.send");
  send.setAttribute("aria-label", t("ask.send"));
  send.disabled = state.sending;
  node.append(lead, textField(), send);
  return node;
}

/** The reviewer on: its name, that it only reads, what it looks at; and what it misses to run. "Adjust…" opens its settings. */
function reviewerBadge(view: RequestsView): HTMLElement {
  const reviewer = view.reviewer;
  const runs = view.agents.some((a) => a.id === "claude-code" && a.path !== null);
  const badge = el("div", runs ? "ask-reviewer" : "ask-reviewer ask-reviewer--warn");
  badge.style.setProperty("--reviewer", reviewer.color);
  badge.append(el("b", undefined, reviewer.name), el("span", "ask-chip", t("ask.reviewer.experimental")));
  if (runs) {
    const looks = reviewer.looks.map((look) => t(`reviewer.look.${look}`).toLowerCase()).join(", ");
    badge.append(el("span", undefined, t("ask.reviewer.reads")), el("span", undefined, t(asItCame(reviewer) ? "ask.reviewer.looksDefault" : "ask.reviewer.looks", looks)));
  } else {
    badge.append(el("span", "ask-reviewer-missing", t("ask.reviewer.noClaude")));
  }
  badge.append(button("ask-reviewer-adjust", t("ask.reviewer.adjust"), () => void api.openSettings("reviewer").catch(() => { /* Settings stays where it was. */ })));
  return badge;
}

function pick(who: Who): void {
  // A click on the terminal's icon is the click that starts your shell (ADR 0006, 13).
  if (who === "terminal" && terminalState() === "off") startTerminal(rerender);
  state.who = who;
  state.chosen = true;
  state.menu = null;
  state.error = null;
  // "Trust this folder?" was for the request to the one before: it goes with it.
  state.trust = null;
  state.focusField = true;
  // Picked: the caret is back in the field, where it was; in one field, the row goes.
  if (who !== "terminal") {
    state.rowShown = false;
    focus = area ? { start: area.selectionStart, end: area.selectionEnd } : { start: state.draft.length, end: state.draft.length };
  }
  // Going on with a conversation is that agent's: another one starts anew.
  if (state.resume && state.resume.agent !== who) state.resume = null;
  rerender();
}

/** The terminal: your shell, or what starts it; its size and its end. */
function terminalBlock(): HTMLElement {
  const node = el("div", `ask-term-block${state.bigTerminal ? " big" : ""}`);
  const now = terminalState();
  if (now === "off" || now === "failed") {
    node.append(el("p", "ask-soon", t("ask.term.what")));
    if (now === "failed") node.append(el("div", "ask-error", terminalError() === "closing" ? t("ask.err.closing") : t("ask.term.failed")));
    node.append(button("btn-allow ask-term-open", t("ask.term.open"), () => {
      startTerminal(rerender);
      rerender();
    }));
    return node;
  }
  const bar = el("div", "ask-term-bar");
  bar.append(el("span", "ask-term-state", t(now === "ended" ? "ask.term.ended" : "ask.term.shell")));
  const size = button("btn-icon", state.bigTerminal ? "⤡" : "⤢", () => {
    state.bigTerminal = !state.bigTerminal;
    rerender();
  });
  size.title = t(state.bigTerminal ? "ask.term.smaller" : "ask.term.bigger");
  size.setAttribute("aria-label", size.title);
  const next = now === "ended"
    ? button("btn-neutral", t("ask.term.again"), () => {
      startTerminal(rerender);
      rerender();
    })
    : button("btn-neutral", t("ask.term.end"), () => {
      endTerminal();
      rerender();
    });
  bar.append(size, next);
  node.append(bar, terminalHost());
  return node;
}

/** A terminal's mark: a window, its bar, and a cursor in the brand's color. */
function terminalGlyph(): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "tag-icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", "M2.5 3h11v10h-11zM2.5 6h11");
  const cursor = document.createElementNS(ns, "rect");
  cursor.setAttribute("class", "ask-cursor");
  cursor.setAttribute("x", "4.5");
  cursor.setAttribute("y", "8");
  cursor.setAttribute("width", "2.5");
  cursor.setAttribute("height", "3");
  svg.append(path, cursor);
  return svg;
}

/** The agents you create are on their way (A7): where they will be, and what can be tried now. */
function yoursNotice(): HTMLElement {
  const box = el("div", "ask-yours-box");
  const head = el("div", "ask-yours-head");
  head.append(el("b", undefined, t("ask.yours.title")), el("span", "ask-chip", t("ask.yours.soon")));
  box.append(head, el("p", undefined, t("ask.yours.text")));
  const actions = el("div", "actions");
  actions.append(
    button("btn-neutral", t("ask.yours.reviewer"), () => void api.openSettings()),
    button("btn-neutral", t("ask.yours.ok"), () => {
      state.menu = null;
      rerender();
    }),
  );
  box.append(actions);
  return box;
}

/** "Trust this folder?": once per folder, and it says what trusting means. "Trust and send" sends the request you sent, as it was. */
function trustPrompt(pending: Pending): HTMLElement {
  const box = el("div", "ask-trust");
  box.append(el("b", undefined, t("ask.trust.title")), el("code", "ask-path", pending.folder), el("p", undefined, t("ask.trust.text")));
  const actions = el("div", "actions");
  const yes = button("btn-allow", t("ask.trust.yes"), () => {
    if (state.trusting) return;
    state.trusting = true;
    rerender();
    api.requestsTrust(pending.folder).then((resolved) => {
      // Closed, or another request since: this answer is for nothing now.
      if (state.trust !== pending) return;
      state.trust = null;
      if (resolved !== pending.folder) {
        state.error = "invalid";
        return;
      }
      void send(pending);
    }).catch((error: unknown) => {
      if (state.trust !== pending) return;
      state.trust = null;
      state.error = error === "folder-changed" ? "folder-moved" : "invalid";
    }).finally(() => {
      state.trusting = false;
      rerender();
    });
  });
  yes.disabled = state.trusting;
  actions.append(
    yes,
    button("btn-neutral", t("ask.trust.no"), () => {
      state.trust = null;
      rerender();
    }),
  );
  box.append(actions);
  return box;
}

/** The folder and the model, each a click to change. */
function quietLine(view: RequestsView | null): HTMLElement {
  const line = el("div", "ask-line");
  const folder = button(`ask-pick${state.menu === "folder" ? " on" : ""}`, state.folder ? shortFolder(state.folder) : t("ask.folderPick"), () => toggleMenu("folder"));
  folder.title = state.folder ?? t("ask.folderPick");
  // Going on with a conversation: its folder, which does not change.
  if (state.resume) {
    folder.disabled = true;
    folder.title = t("ask.resumeFolder", state.resume.folder);
  }
  const agent = state.who === "terminal" ? null : state.who;
  line.append(folder);
  if (agent) {
    const model = button(`ask-pick${state.menu === "model" ? " on" : ""}`, `${t("ask.modelWord")} `, () => toggleMenu("model"));
    model.append(el("b", undefined, modelName(state.models[agent])));
    line.append(model);
  }
  // The reviewer's switch lives beside the model; Ferlo remembers the last choice.
  if (view && agent === "claude-code") {
    const reviewer = view.reviewer;
    const toggle = button(`ask-pick ask-reviewer-pick${reviewer.on ? " on" : ""}`, t(reviewer.on ? "ask.reviewer.on" : "ask.reviewer.off", reviewer.name), () => {
      void api.requestsReviewerOn(!reviewer.on).catch(() => { /* Unchanged: the switch shows it. */ });
    });
    toggle.style.setProperty("--reviewer", reviewer.color);
    toggle.setAttribute("aria-pressed", String(reviewer.on));
    line.append(toggle);
  }
  // Where it runs, on the right.
  if (agent) line.append(el("span", "ask-run", t(agent === "codex" ? "ask.codexSandbox" : "ask.runClaude")));
  return line;
}

function toggleMenu(menu: "folder" | "model"): void {
  state.menu = state.menu === menu ? null : menu;
  rerender();
}

function folderMenu(folders: string[]): HTMLElement {
  const menu = el("div", "ask-menu");
  for (const folder of folders.slice(0, 8)) {
    const item = button(`ask-item${folder === state.folder ? " on" : ""}`, shortFolder(folder), () => {
      state.folder = folder;
      state.menu = null;
      rerender();
    });
    item.title = folder;
    menu.append(item);
  }
  menu.append(button("ask-item ask-choose", t("ask.folderChoose"), () => {
    state.picking = true;
    api.requestsPickFolder().then((folder) => {
      if (folder) state.folder = folder;
    }).catch(() => { /* Cancelled, or no picker: the folder stays. */ }).finally(() => {
      state.picking = false;
      state.menu = null;
      // The picker took the keyboard: the box takes it back, still open.
      if (state.open) state.wantKeys = true;
      rerender();
    });
  }));
  return menu;
}

function modelMenu(view: RequestsView | null): HTMLElement {
  const menu = el("div", "ask-menu");
  const agent = state.who === "terminal" ? "claude-code" : state.who;
  const models = ["", ...(view?.agents.find((a) => a.id === agent)?.models ?? [])];
  for (const model of models) {
    menu.append(button(`ask-item${model === state.models[agent] ? " on" : ""}`, modelName(model), () => {
      state.models = { ...state.models, [agent]: model };
      state.menu = null;
      rerender();
    }));
  }
  return menu;
}

function modelName(model: string): string {
  if (!model) return t("ask.modelDefault");
  return /^[a-z]+$/.test(model) ? model.charAt(0).toUpperCase() + model.slice(1) : model;
}

/** "…/projetos/api": the last two folders of a path. */
export function shortFolder(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length <= 2 ? path : `…/${parts.slice(-2).join("/")}`;
}

/** What Rust answers when a request does not start, worded for you; anything else is the CLI's own. */
function errorText(code: string): string {
  switch (code) {
    case "missing-agent":
      return t("ask.err.missing", agentName(state.who === "terminal" ? "claude-code" : state.who));
    case "busy":
      return t("ask.err.busy");
    case "invalid":
      return t("ask.err.invalid");
    case "no-folder":
      return t("ask.err.folder");
    case "codex-mcp":
      return t("ask.err.codexMcp");
    case "closing":
      return t("ask.err.closing");
    case "folder-moved":
      return t("ask.err.folderMoved");
    default:
      return code;
  }
}

/** Your Enter: the request goes, or the box says why not. */
async function submit(): Promise<void> {
  if (state.sending || state.who === "terminal") return;
  const prompt = state.draft.trim();
  if (!prompt) return;
  if (!state.folder) {
    state.error = "no-folder";
    rerender();
    return;
  }
  const agent = state.who;
  await send({ agent, model: state.models[agent], folder: state.folder, prompt, resume: state.resume?.session ?? null });
}

/** One request, exactly as it was sent. */
async function send(pending: Pending): Promise<void> {
  if (state.sending) return;
  state.sending = true;
  state.error = null;
  rerender();
  try {
    const id = await api.requestsStart(pending.agent, pending.model, pending.folder, pending.prompt, pending.resume);
    // What you wrote since, if anything, stays.
    if (state.draft.trim() === pending.prompt) {
      state.draft = "";
      if (area) area.value = "";
    }
    state.resume = null;
    state.sending = false;
    closeAsk();
    sent(id);
  } catch (error) {
    state.sending = false;
    const code = typeof error === "string" ? error : String(error);
    if (code.startsWith("untrusted:")) state.trust = { ...pending, folder: code.slice("untrusted:".length) };
    else state.error = code;
  }
  rerender();
}
