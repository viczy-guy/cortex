/**
 * The box (#86, ADR 0006), at the top of the Agents tab with the
 * conversations under it (#263). Closed, it is one line: what you wrote,
 * who answers and where; a click on it, or on the mascot, opens it. Open,
 * who answers by name (Claude Code, the Codex, the terminal), what you ask
 * in one field with its icon, and under it the folder, the model and the
 * mode. Enter sends; Close or Esc closes it and keeps what you wrote. Three
 * ways to show who answers (Personalization): their row over the field, one
 * field alone (its icon, or Tab, shows the row), or a fan out of the closed
 * island (a pick opens the field).
 * Only a gesture here starts an agent: nothing that arrives writes in it.
 *
 * View state only: the requests themselves live in Rust.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type BoxLayout, type ModelInfo, type RequestAgent, type RequestChat, type RequestMode, type RequestsView, type Reviewer, type TerminalResume } from "../../shared/ipc";
import { agentGlyph, agentName } from "../notch";
import { chatRecords } from "../conversations/conversations";
import { blurTerminal, endTerminal, startTerminal, terminalDrawn, terminalError, terminalFocused, terminalHost, terminalResuming, terminalState } from "./terminal";

type Who = RequestAgent | "terminal";
/** What a click in the fan asks for: one of them, or your own agents' notice. */
export type FanPick = Who | "yours";

/** A request as you sent it: what "Trust and send" sends, exactly. */
interface Pending {
  agent: RequestAgent;
  model: string;
  mode: RequestMode;
  effort: string;
  ultracode: boolean;
  folder: string;
  prompt: string;
  resume: string | null;
}


/** A conversation to go on with ("Go on here" in the Conversations tab, #225). */
export interface Resume {
  chat: string;
  agent: RequestAgent;
  folder: string;
}

const MAX_PROMPT = 20_000;
/** As `MAX_CHAT_NAME` in cortex-core. */
const MAX_CHAT_NAME = 60;
/** Five lines of the field. */
const MAX_FIELD_HEIGHT = 96;

const state = {
  open: false,
  who: "claude-code" as Who,
  models: { "claude-code": "", codex: "" } as Record<RequestAgent, string>,
  modes: { "claude-code": "manual", codex: "edits" } as Record<RequestAgent, RequestMode>,
  /** "" is the agent's own effort. */
  efforts: { "claude-code": "", codex: "" } as Record<RequestAgent, string>,
  /** Claude Code's Ultracode: while Ferlo runs, kept nowhere (Claude Code keeps it nowhere either). */
  ultracode: false,
  /** A mode the next opening brings ("Run the plan"): it outranks the log's last one. */
  modeOnce: null as RequestMode | null,
  folder: null as string | null,
  draft: "",
  menu: null as "folder" | "model" | "mode" | "yours" | null,
  /** The request waiting for "Trust this folder?", its folder as the system resolves it. */
  trust: null as Pending | null,
  trusting: false,
  /** The system's folder picker is open: the island's blur is not a click elsewhere. */
  picking: false,
  /** An input method is composing a character: the island does not redraw meanwhile. */
  composing: false,
  /** Opened: the keyboard is taken once the box is drawn, not before. */
  wantKeys: false,
  error: null as string | null,
  sending: false,
  /** The conversation you picked to go on with (#225); with none, the next message starts one (#263). */
  chatPick: null as string | null,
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

/** The requests' view as the box last drew it: Enter sends what it showed. */
let lastView: RequestsView | null = null;

/** The terminal had the keys when the island redrew: they go back to it. */
let terminalHadFocus = false;
/** One of the row's icons had the keys when the island redrew: they go back to it. */
let puckHadFocus: string | null = null;
/** Something out of the box had the keys when the island redrew (the list below it): a redraw never moves them into the box. */
let keysElsewhere = false;

let rerender: () => void = () => {
  /* Set by the island. */
};
let sent: (id: string) => void = () => {
  /* Set by the island. */
};
/** Opened by a click on its line, or a conversation's Continue: the island shows it, over the Agents tab's list, as for the mascot's click. */
let opened: () => void = () => {
  /* Set by the island. */
};

/** One text field across redraws: an agent's event redraws the island while you type. */
let area: HTMLTextAreaElement | null = null;
let focus: { start: number; end: number } | null = null;
/** A press on one of the box's buttons: once the redraw took that button, the field gets the focus back. */
let pressedButton = false;
/** The keys go to the box's line once drawn: closed by you, or it had them. */
let lineKeys = false;

export function setAskHooks(redraw: () => void, onSent: (id: string) => void, onOpened: () => void): void {
  rerender = redraw;
  sent = onSent;
  opened = onOpened;
}

export const asking = (): boolean => state.open;
export const askLayout = (): BoxLayout => state.layout;
export const fanOpen = (): boolean => state.fan;

/**
 * Who holds the keyboard (ADR 0006: the island never takes it by itself):
 * the box or the fan, a name being edited, a click that keeps the island
 * open (#255), a notice's field you clicked (#91). The island holds it
 * while one does, and gives it back once
 * none does: one giving it back never takes it from another.
 */
export type KeyHolder = "box" | "rename" | "click" | "field";
const keyHolders = new Set<KeyHolder>();

export function holdKeys(who: KeyHolder, on: boolean): void {
  const had = keyHolders.size > 0;
  if (on) keyHolders.add(who);
  else keyHolders.delete(who);
  if (had === keyHolders.size > 0) return;
  void api.islandKeys(!had).catch(() => {
    // Not taken: nobody holds it, and the next one asks again. Not given back: a click elsewhere takes it.
    if (!had) keyHolders.clear();
  });
}

/** Personalization: how the box appears; a fan out already goes. */
export function setAskLayout(layout: BoxLayout): void {
  state.layout = layout;
  if (layout !== "fan") closeFan();
}

/** The mascot's click with the fan: its icons come out; the island stays closed. It takes the keys, as the box does: Esc puts the fan away, and a click elsewhere blurs it (Windows, Linux). */
export function openFan(): void {
  state.fan = true;
  holdKeys("box", true);
}

/** The fan goes; the keys go back unless the box took over from it. */
export function closeFan(): void {
  if (!state.fan) return;
  state.fan = false;
  if (!state.open) holdKeys("box", false);
}
export const askPicking = (): boolean => state.picking;
export const askComposing = (): boolean => state.composing;

/** Opened by your click: the island may take the keyboard until it closes. `draft` fills the box ("Ask to fix"); `picked` is the fan's icon you clicked; `mode` the one to go on in ("Run the plan"). */
export function openAsk(resume?: Resume, draft?: string, picked?: FanPick, mode?: RequestMode): void {
  // Written for this same conversation: kept, below the new text. Another
  // conversation's text would go with it in one Enter: replaced, as before.
  const sameChat = resume !== undefined && state.chatPick === resume.chat;
  state.open = true;
  state.fan = false;
  state.menu = null;
  state.error = null;
  state.trust = null;
  state.rowShown = false;
  state.modeOnce = mode ?? null;
  if (resume) {
    state.chatPick = resume.chat;
    state.who = resume.agent;
    state.folder = resume.folder;
  }
  if (picked === "yours") state.menu = "yours";
  else if (picked) {
    // The click on the terminal's icon is the click that starts your shell (ADR 0006, 13).
    if (picked === "terminal" && terminalState() === "off") startTerminal(rerender);
    if (picked !== state.who) state.chatPick = null;
    state.who = picked;
    state.chosen = true;
  }
  // Already there (a second click): left as it is.
  if (draft !== undefined && !(sameChat && state.draft.includes(draft))) {
    const kept = sameChat && state.draft.trim() !== "" ? `${draft}\n\n${state.draft}` : draft;
    // Past the limit, what you wrote stays as it was: never dropped.
    if (kept.length <= MAX_PROMPT) state.draft = kept;
  }
  // The caret at the end of the new text, before what was kept.
  const at = draft === undefined ? -1 : state.draft.indexOf(draft);
  const caret = draft === undefined || at < 0 ? state.draft.length : at + draft.length;
  focus = { start: caret, end: caret };
  state.wantKeys = true;
}

/**
 * "Continue" in a conversation's history (#262): the box opens on the
 * terminal, the agent going on with the conversation there. `false` while a
 * shell runs in it: ending it is yours to say.
 */
export function continueInTerminal(resume: TerminalResume): boolean {
  const now = terminalState();
  if (now === "on" || now === "starting") return false;
  // Started first: opening on the terminal starts your shell only when none is.
  startTerminal(rerender, resume);
  openAsk(undefined, undefined, "terminal");
  // The box is drawn over the list, not over the history the click came from.
  opened();
  return true;
}

/** Closed (Esc, Close, a click elsewhere): what you wrote waits for the next time. */
export function closeAsk(): void {
  if (!state.open) return;
  state.open = false;
  state.menu = null;
  state.trust = null;
  state.wantKeys = false;
  focus = null;
  area?.blur();
  blurTerminal();
  holdKeys("box", false);
}

/** The last agent, folder, and each agent's model, mode and effort, once, when the log first comes; then a mode the opening brought. */
function seed(view: RequestsView | null, folders: string[]): void {
  if (!state.seeded && view) {
    state.seeded = true;
    if (!state.chatPick) {
      if (view.last.agent && !state.chosen) state.who = view.last.agent;
      // One a click brought ("+ New here", #263) stays.
      state.folder ??= view.last.folder ?? folders[0] ?? null;
    }
    const last = view.last;
    state.models = { "claude-code": last.claude_model, codex: last.codex_model };
    state.modes = { "claude-code": last.claude_mode ?? modesOf(view, "claude-code")[0] ?? "manual", codex: last.codex_mode ?? modesOf(view, "codex")[0] ?? "edits" };
    state.efforts = { "claude-code": last.claude_effort, codex: last.codex_effort };
  }
  if (state.modeOnce && state.who !== "terminal") {
    if (modesOf(view, state.who).includes(state.modeOnce)) state.modes = { ...state.modes, [state.who]: state.modeOnce };
    state.modeOnce = null;
  }
}

/** The box at the top of the Agents tab, drawn again on every redraw (the text field is kept): one line closed, all of it open. */
export function askBox(view: RequestsView | null, sessionFolders: string[]): HTMLElement {
  const folders = [...new Set([...(state.folder ? [state.folder] : []), ...(view?.folders ?? []), ...sessionFolders])];
  lastView = view;
  seed(view, folders);
  // Its line had the keys when the island redrew: they go back to it.
  if (document.activeElement instanceof HTMLElement && document.activeElement.matches(".ask-closed")) lineKeys = true;
  if (!state.open) return closedLine();
  const oneField = state.layout !== "row";
  const box = el("div", oneField ? "ask ask--field" : "ask");
  box.dataset.who = state.who;
  box.tabIndex = -1;
  box.setAttribute("role", "group");
  box.setAttribute("aria-label", t("ask.title"));
  box.addEventListener("pointerdown", (event) => {
    if (event.target instanceof Element && event.target.closest("button")) pressedButton = true;
  }, true);
  // Esc closes the box from anywhere in it, unless a character is being
  // composed, or it is the shell's (vim, a pager).
  terminalHadFocus = terminalFocused();
  const active = document.activeElement;
  keysElsewhere = active instanceof HTMLElement && active !== document.body && active.closest(".ask") === null;
  const focused = active instanceof HTMLElement ? active.closest<HTMLElement>(".ask .ask-puck") : null;
  puckHadFocus = focused?.dataset.who ?? null;
  box.addEventListener("keydown", (event) => {
    const live = terminalState() === "on" || terminalState() === "starting";
    const inShell = live && event.target instanceof Element && event.target.closest(".ask-term") !== null;
    if (event.key === "Escape" && !event.isComposing && !inShell) {
      event.preventDefault();
      shut();
    }
  });
  box.append(head(view));
  // One field shows the row while you pick, and with the terminal, which has no field.
  if (!oneField || state.rowShown || state.who === "terminal") box.append(whoRow(view));
  if (state.menu === "yours") box.append(yoursNotice());
  if (state.trust) {
    box.append(trustPrompt(state.trust));
    return box;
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
  if (state.menu === "folder") box.append(folderMenu(folders));
  if (state.menu === "model") box.append(modelMenu(view, state.who, closeMenu));
  if (state.menu === "mode") box.append(modeMenu(view, state.who, closeMenu));
  box.append(el("div", "ask-hint", oneField && !state.rowShown ? `${t("ask.keys")} · ${t("ask.tabHint")}` : t("ask.keys")));
  return box;
}

/** Closed: one line, what you wrote kept ("Draft: …"), who answers and where; a click opens it. The conversation "Go on here" picked, by its name: the next Enter goes on with it. */
function closedLine(): HTMLElement {
  const chat = currentChat(lastView);
  const folder = chat?.folder ?? state.folder;
  const where = state.who === "terminal" ? t("ask.terminal") : [agentName(state.who), ...(folder ? [shortFolder(folder)] : [])].join(" · ");
  const draft = state.draft.trim().replace(/\s+/g, " ");
  const line = button("ask-closed", "", () => {
    openAsk();
    opened();
  });
  line.append(el("b", undefined, chat ? chat.name : `+ ${t("ask.title")}`), el("span", draft ? "ask-draft on" : "ask-draft", draft ? t("ask.draft", draft) : t("ask.placeholder")), el("small", undefined, where));
  line.setAttribute("aria-expanded", "false");
  return line;
}

/** Esc or Close: the box is one line again, what you wrote kept, and the focus on that line (the keys, while the island has them). */
function shut(): void {
  closeAsk();
  lineKeys = true;
  rerender();
}

/** Over it: a new conversation, the list staying under it; or the one it goes on with. Close on the right. */
function head(view: RequestsView | null): HTMLElement {
  const node = el("div", "ask-head");
  const line = chatLine(view);
  if (line) node.append(line);
  else node.append(el("b", undefined, t("ask.title")), el("span", "ask-below", t("ask.below")));
  const close = button("btn-neutral ask-close", t("common.close"), shut);
  close.title = t("ask.close");
  node.append(close);
  return node;
}

/** Called once the island drew: the keyboard is taken (only now, the box in sight), and the text field gets back its focus and caret; with none (the trust question, the terminal), the box takes the focus, so Esc reaches it. */
export function askDrawn(): void {
  const box = document.querySelector<HTMLElement>(".ask");
  const pressed = pressedButton;
  pressedButton = false;
  if (lineKeys) {
    lineKeys = false;
    if (!state.open) document.querySelector<HTMLElement>(".ask-closed")?.focus({ preventScroll: true });
  }
  if (!state.open || !box) return;
  // Into the box when it just opened, or when nothing out of it had them: a pending command must not take an Enter meant for the list (#263).
  const free = !box.contains(document.activeElement) && (state.wantKeys || !keysElsewhere);
  if (state.wantKeys) {
    state.wantKeys = false;
    holdKeys("box", true);
    // Opened over a list scrolled down: back in sight.
    box.scrollIntoView({ block: "nearest" });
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
      terminalDrawn(terminalHadFocus || free);
      return;
    }
    // No shell running: its last words stay in sight, and the box keeps the focus, so Esc closes it.
    terminalDrawn(false);
    if (free) box.focus({ preventScroll: true });
    return;
  }
  if (area?.isConnected) {
    if (focus) {
      // Read first: the focus event itself notes the caret it finds.
      const { start, end } = focus;
      area.focus({ preventScroll: true });
      area.setSelectionRange(start, end);
    } else if (pressed && !box.contains(document.activeElement) && (document.activeElement === document.body || document.activeElement === null)) {
      // A click on one of the box's buttons took the focus, and the redraw
      // took the button: back to the field, or Esc and typing reach nothing.
      // Never from elsewhere: a selection, another field.
      area.focus({ preventScroll: true });
    }
  } else if (free) {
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
      // A redraw moves it, which blurs it in Chromium (WebView2) while still drawn (#281): judged once
      // the island drew and gave the keys back. Only a blur with the box drawn, without them, is yours.
      queueMicrotask(() => {
        if (node.isConnected && document.activeElement !== node) focus = null;
      });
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
      // WebKit ends a composition before the Enter that confirms it: that Enter comes as 229.
      if (event.key === "Enter" && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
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
  area.placeholder = t(currentChat(lastView) ? "ask.placeholderResume" : "ask.placeholder");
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

/** "With" the programs, each by name; your own agents on the right (a notice, for now). */
function whoRow(view: RequestsView | null): HTMLElement {
  const row = el("div", "ask-who");
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", t("ask.fan"));
  row.append(el("span", "ask-with", t("ask.with")));
  for (const who of WHO) row.append(puck(who, view, () => pick(who), true));
  row.append(el("span", "ask-sep"));
  const yours = button(`ask-yours${state.menu === "yours" ? " on" : ""}`, `+ ${t("ask.yours")}`, () => {
    state.menu = state.menu === "yours" ? null : "yours";
    rerender();
  });
  yours.append(el("span", "ask-new", t("ask.new")));
  yours.setAttribute("aria-expanded", String(state.menu === "yours"));
  row.append(yours);
  return row;
}

const WHO = ["claude-code", "codex", "terminal"] as const;

/** One who answers, in its color: a round icon (the fan), or its icon and name (the box); the one answering now has its ring. */
function puck(who: Who, view: RequestsView | null, act: () => void, named = false): HTMLButtonElement {
  const found = who === "terminal" || !view || view.agents.some((a) => a.id === who && a.path !== null);
  const node = button(`ask-puck${named ? " ask-puck--named" : ""}${state.who === who ? " on" : ""}${found ? "" : " missing"}`, "", act);
  node.dataset.who = who;
  node.append(who === "terminal" ? terminalGlyph() : agentGlyph(who));
  const name = who === "terminal" ? t("ask.terminal") : agentName(who);
  if (named) node.append(el("span", undefined, name));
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
export function reviewerBadge(view: RequestsView): HTMLElement {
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
  // Another agent: the next message starts a new conversation (#263); the same one keeps yours.
  const other = who !== state.who;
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
  if (other) state.chatPick = null;
  rerender();
}

/** The terminal: your shell, or what starts it; its size and its end. */
function terminalBlock(): HTMLElement {
  const node = el("div", `ask-term-block${state.bigTerminal ? " big" : ""}`);
  const now = terminalState();
  if (now === "off" || now === "failed") {
    node.append(el("p", "ask-soon", t("ask.term.what")));
    if (now === "failed") node.append(el("div", "ask-error", terminalFailure(terminalError())));
    node.append(button("btn-allow ask-term-open", t("ask.term.open"), () => {
      startTerminal(rerender);
      rerender();
    }));
    return node;
  }
  const bar = el("div", "ask-term-bar");
  const resumed = terminalResuming();
  const running = resumed ? t("ask.term.resumed", agentName(resumed.agent === "claude" ? "claude-code" : "codex")) : t("ask.term.shell");
  bar.append(el("span", "ask-term-state", now === "ended" ? t("ask.term.ended") : running));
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

/** Why the terminal did not start, in words. */
function terminalFailure(code: string): string {
  switch (code) {
    case "closing":
      return t("ask.err.closing");
    case "gone":
      return t("ask.term.gone");
    case "no-folder":
      return t("ask.term.noFolder");
    case "no-agent":
      return t("ask.term.noAgent");
    default:
      return t("ask.term.failed");
  }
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

/** Where and how it runs, each by name and a click to change (#263): the folder, the model, the mode (#219); the reviewer's switch beside them. */
function quietLine(view: RequestsView | null): HTMLElement {
  const line = el("div", "ask-line");
  // In a conversation, its folder: another one starts a new conversation (#225).
  const where = currentChat(view)?.folder ?? state.folder;
  const folder = option("folder", t("ask.folderWord"), where ? shortFolder(where) : t("ask.folderPick"), state.menu, toggleMenu);
  folder.title = where ?? t("ask.folderPick");
  line.append(folder);
  if (state.who !== "terminal") line.append(...agentOptions(view, state.who, state.menu, toggleMenu));
  return line;
}

/** The model, the mode and the reviewer's switch: the box's line, and a reply's (#263). */
function agentOptions(view: RequestsView | null, agent: RequestAgent, open: string | null, toggle: (menu: Menu) => void): HTMLElement[] {
  const chosen = chosenModel(view, agent);
  const effort = effortFor(chosen, agent);
  const label = [modelName(chosen, false), ...(effort ? [effortName(effort)] : []), ...(ultracodeOn(view, agent) ? [t("ask.ultracode")] : [])];
  const mode = state.modes[agent];
  const pick = option("mode", t("ask.mode.title"), t(`ask.mode.${mode}`), open, toggle);
  pick.title = modeAbout(agent, mode);
  const out: HTMLElement[] = [option("model", t("ask.model.title"), label.join(" · "), open, toggle), pick];
  // Ferlo remembers the reviewer's last choice.
  if (view && agent === "claude-code") {
    const reviewer = view.reviewer;
    const switched = button(`ask-pick ask-reviewer-pick${reviewer.on ? " on" : ""}`, t(reviewer.on ? "ask.reviewer.on" : "ask.reviewer.off", reviewer.name), () => {
      void api.requestsReviewerOn(!reviewer.on).catch(() => { /* Unchanged: the switch shows it. */ });
    });
    switched.style.setProperty("--reviewer", reviewer.color);
    switched.setAttribute("aria-pressed", String(reviewer.on));
    out.push(switched);
  }
  return out;
}

/**
 * Under a conversation's history, its reply (#263): the folder is the
 * conversation's (another one is a new conversation); the model, the mode and
 * the reviewer are the box's, remembered for both. `open`: the reply's menu.
 */
export function replyOptions(view: RequestsView | null, agent: RequestAgent, folder: string, open: Menu | null, setOpen: (menu: Menu | null, picked?: true) => void): HTMLElement[] {
  // Opened from a notice, before the box was ever drawn: the last choices still come first.
  seed(view, []);
  const line = el("div", "ask-line");
  const where = el("span", "ask-pick ask-fixed", `${t("ask.folderWord")} `);
  where.append(el("b", undefined, shortFolder(folder)));
  where.title = `${folder} · ${t("convs.replyFolder")}`;
  line.append(where, ...agentOptions(view, agent, open, (menu) => setOpen(open === menu ? null : menu)));
  const out: HTMLElement[] = [line];
  if (open === "model") out.push(modelMenu(view, agent, () => setOpen(null, true)));
  if (open === "mode") out.push(modeMenu(view, agent, () => setOpen(null, true)));
  return out;
}

/** What a message to `agent` goes with: the model, its effort, the mode and Ultracode picked. */
export function choicesFor(view: RequestsView | null, agent: RequestAgent): { model: string; mode: RequestMode; effort: string; ultracode: boolean } {
  seed(view, []);
  const model = chosenModel(view, agent);
  return { model: model.id, mode: state.modes[agent], effort: effortFor(model, agent), ultracode: ultracodeOn(view, agent) };
}

/** "Run the plan" (#219): it goes on in this mode, which stays picked, as one picked by hand would. */
export function useMode(view: RequestsView | null, agent: RequestAgent, mode: RequestMode): void {
  seed(view, []);
  if (modesOf(view, agent).includes(mode)) state.modes = { ...state.modes, [agent]: mode };
}

/** "+ New here" in a conversation's history (#263): the box opens over the list, with its agent and folder. */
export function newIn(agent: RequestAgent, folder: string): void {
  openAsk(undefined, undefined, agent);
  state.chatPick = null;
  state.folder = folder;
  opened();
}

export type Menu = "folder" | "model" | "mode";

/** "Folder loja-web ▾": what it is, what is picked, its menu under the line. */
function option(menu: Menu, word: string, value: string, open: string | null, toggle: (menu: Menu) => void): HTMLButtonElement {
  const node = button(`ask-pick ask-opt${open === menu ? " on" : ""}`, `${word} `, () => toggle(menu));
  node.dataset.menu = menu;
  node.append(el("b", undefined, value));
  node.setAttribute("aria-expanded", String(open === menu));
  return node;
}

function toggleMenu(menu: Menu): void {
  state.menu = state.menu === menu ? null : menu;
  rerender();
}

function closeMenu(): void {
  state.menu = null;
  rerender();
}

const modeAbout = (agent: RequestAgent, mode: RequestMode): string =>
  agent === "codex" && mode !== "manual" ? t(`ask.mode.codex.${mode}.about`) : t(`ask.mode.${mode}.about`);

/** The agent's modes as Rust says them, its default first; before the view comes, the one picked. */
function modesOf(view: RequestsView | null, agent: RequestAgent): RequestMode[] {
  return view?.agents.find((a) => a.id === agent)?.modes ?? [state.modes[agent]];
}

/** The mode menu: each of the agent's modes, what it does, the one picked. */
function modeMenu(view: RequestsView | null, who: Who, done: () => void): HTMLElement {
  const menu = el("div", "ask-menu ask-menu--modes");
  const agent = who === "terminal" ? "claude-code" : who;
  menu.append(el("div", "ask-menu-title", t("ask.mode.title")));
  for (const mode of modesOf(view, agent)) {
    const on = mode === state.modes[agent];
    const item = button(`ask-item ask-rich${on ? " on" : ""}`, "", () => {
      state.modes = { ...state.modes, [agent]: mode };
      done();
    });
    const text = el("span", "ask-rich-text");
    text.append(el("b", undefined, t(`ask.mode.${mode}`)), el("small", undefined, modeAbout(agent, mode)));
    item.append(modeGlyph(mode), text, el("span", "ask-check", on ? "✓" : ""));
    item.setAttribute("aria-pressed", String(on));
    menu.append(item);
  }
  return menu;
}

/** Each mode's mark, as in the agents' own menus: a hand, the code marks, a list, a bolt. */
const MODE_PATHS: Record<RequestMode, string> = {
  manual: "M5 8.5V4.6a1 1 0 0 1 2 0V7.5M7 7V3.6a1 1 0 0 1 2 0V7M9 7.2V4.6a1 1 0 0 1 2 0v4.6c0 2.4-1.6 4.3-3.8 4.3-1.5 0-2.6-.8-3.3-2.1L2.8 8.8a1 1 0 0 1 1.7-1l.5.7",
  edits: "M5.5 4.5 2 8l3.5 3.5M10.5 4.5 14 8l-3.5 3.5M9 3.5 7 12.5",
  plan: "M3 4.5h10M3 8h10M3 11.5h6",
  auto: "M9 2 4 9h4l-1 5 5-7H8z",
};

function modeGlyph(mode: RequestMode): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "ask-mode-icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", MODE_PATHS[mode]);
  svg.append(path);
  return svg;
}

function folderMenu(folders: string[]): HTMLElement {
  const menu = el("div", "ask-menu");
  for (const folder of folders.slice(0, 8)) {
    const item = button(`ask-item${folder === state.folder ? " on" : ""}`, shortFolder(folder), () => {
      setFolder(folder);
      state.menu = null;
      rerender();
    });
    item.title = folder;
    menu.append(item);
  }
  menu.append(button("ask-item ask-choose", t("ask.folderChoose"), () => {
    state.picking = true;
    api.requestsPickFolder().then((folder) => {
      if (folder) setFolder(folder);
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

/** The agent's own menu of models (its default first), as its CLI gave it; the default alone until it comes. */
function modelsOf(view: RequestsView | null, agent: RequestAgent): ModelInfo[] {
  const models = view?.agents.find((a) => a.id === agent)?.models ?? [];
  return models.length > 0 ? models : [{ id: "", name: "", about: "", efforts: [] }];
}

/** The model picked, as its menu lists it; one the menu no longer has shows as its name alone. */
function chosenModel(view: RequestsView | null, agent: RequestAgent): ModelInfo {
  const id = state.models[agent];
  return modelsOf(view, agent).find((m) => m.id === id) ?? { id, name: id, about: "", efforts: [] };
}

/** The effort picked, if the model takes it: otherwise the agent's own. */
const effortFor = (model: ModelInfo, agent: RequestAgent): string => (model.efforts.includes(state.efforts[agent]) ? state.efforts[agent] : "");

/** The levels with a word of their own; another one shows as the CLI names it. */
const EFFORT_NAMES = ["low", "medium", "high", "xhigh", "max", "ultra"] as const;
const isEffortName = (effort: string): effort is (typeof EFFORT_NAMES)[number] => (EFFORT_NAMES as readonly string[]).includes(effort);
const effortName = (effort: string): string => (isEffortName(effort) ? t(`ask.effort.${effort}`) : effort);

/** Ultracode is on, and Claude Code says it can be. */
const ultracodeOn = (view: RequestsView | null, agent: RequestAgent): boolean =>
  agent === "claude-code" && state.ultracode && view?.agents.some((a) => a.id === agent && a.ultracode) === true;

/** The model menu: each model with what it is for; under them the effort, and Ultracode for Claude Code. */
function modelMenu(view: RequestsView | null, who: Who, done: () => void): HTMLElement {
  const menu = el("div", "ask-menu ask-menu--models");
  const agent = who === "terminal" ? "claude-code" : who;
  menu.append(el("div", "ask-menu-title", t("ask.model.title")));
  const list = el("div", "ask-menu-list");
  const chosen = chosenModel(view, agent);
  for (const model of modelsOf(view, agent)) {
    const on = model.id === chosen.id;
    const item = button(`ask-item ask-rich${on ? " on" : ""}`, "", () => {
      state.models = { ...state.models, [agent]: model.id };
      done();
    });
    const about = model.about || (model.id ? "" : t(agent === "codex" ? "ask.modelDefaultCodex" : "ask.modelDefaultClaude"));
    const text = el("span", "ask-rich-text");
    text.append(el("b", undefined, modelName(model, true)));
    if (about) text.append(el("small", undefined, about));
    item.append(text, el("span", "ask-check", on ? "✓" : ""));
    item.setAttribute("aria-pressed", String(on));
    list.append(item);
  }
  menu.append(list);
  if (chosen.efforts.length > 0) menu.append(effortRow(chosen, agent));
  if (agent === "claude-code" && view?.agents.some((a) => a.id === agent && a.ultracode)) menu.append(ultracodeRow());
  return menu;
}

/** The effort as dots, one per level the model takes; the one picked again goes back to the agent's own. */
function effortRow(model: ModelInfo, agent: RequestAgent): HTMLElement {
  const row = el("div", "ask-effort");
  const effort = effortFor(model, agent);
  row.append(el("span", "ask-effort-name", `${t("ask.effort")} (${effort ? effortName(effort) : t("ask.effort.default")})`));
  const dots = el("span", "ask-dots");
  const upTo = model.efforts.indexOf(effort);
  model.efforts.forEach((level, i) => {
    const dot = button(`ask-dot${i <= upTo ? " on" : ""}`, "", () => {
      state.efforts = { ...state.efforts, [agent]: level === effort ? "" : level };
      rerender();
    });
    dot.title = effortName(level);
    dot.setAttribute("aria-label", `${t("ask.effort")}: ${effortName(level)}`);
    dot.setAttribute("aria-pressed", String(level === effort));
    dots.append(dot);
  });
  row.append(dots);
  return row;
}

/** Ultracode: a switch, with what it costs. */
function ultracodeRow(): HTMLElement {
  const row = button(`ask-item ask-rich ask-ultra${state.ultracode ? " on" : ""}`, "", () => {
    state.ultracode = !state.ultracode;
    rerender();
  });
  const text = el("span", "ask-rich-text");
  text.append(el("b", undefined, t("ask.ultracode")), el("small", undefined, t("ask.ultracode.about")));
  row.append(text, el("span", `ask-switch${state.ultracode ? " on" : ""}`));
  row.setAttribute("role", "switch");
  row.setAttribute("aria-checked", String(state.ultracode));
  return row;
}

/** Its own name; the default's in the menu ("Default (recommended)") or, short, beside "model". */
function modelName(model: ModelInfo, long: boolean): string {
  if (!model.id) return t(long ? "ask.modelDefaultLong" : "ask.modelDefault");
  return model.name || model.id;
}

/** "…/projetos/api": the last two folders of a path. */
export function shortFolder(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length <= 2 ? path : `…/${parts.slice(-2).join("/")}`;
}

/** What Rust answers when a request does not start, worded for you (the box's, or a reply's to `who`, #263); anything else is the CLI's own. */
export function errorText(code: string, who: Who = state.who): string {
  switch (code) {
    case "missing-agent":
      return t("ask.err.missing", agentName(who === "terminal" ? "claude-code" : who));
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
    case "chat-busy":
      return t("ask.err.chatBusy");
    default:
      return code;
  }
}

/** A folder picked: in a conversation elsewhere, the next message starts a new one there (#225). */
function setFolder(folder: string): void {
  const chat = currentChat(lastView);
  if (chat && chat.folder !== folder) state.chatPick = null;
  state.folder = folder;
}

/** The conversation the box goes on with ("Go on here", #225): only one you picked; with none, a new one (#263). One with no session yet is still it while it runs (one message at a time), not once it failed without one. */
function currentChat(view: RequestsView | null): RequestChat | null {
  if (!state.chatPick || state.who === "terminal" || !view) return null;
  const chat = view.chats.find((c) => c.id === state.chatPick && c.agent === state.who);
  return chat && (chat.session || chat.busy) ? chat : null;
}

/** In the box's head: the conversation it goes on with, and a new one instead. */
function chatLine(view: RequestsView | null): HTMLElement | null {
  const chat = currentChat(view);
  if (!chat) return null;
  const line = el("div", "ask-chat");
  if (renamingChat() === chat.id) line.append(renameField());
  else {
    line.append(el("span", "ask-chat-name", chat.name));
    const edit = button("btn-icon ask-chat-edit", "✎", () => startRename(chat));
    edit.title = t("chat.rename");
    edit.setAttribute("aria-label", t("chat.rename"));
    line.append(edit);
  }
  const count = chatRecords(chat).length;
  line.append(el("span", "ask-chat-n", `· ${chat.busy ? t("chat.answering") : t("chat.messages", count)}`));
  line.append(button("btn-neutral ask-chat-new", t("chat.new"), () => {
    state.chatPick = null;
    state.error = null;
    state.focusField = true;
    rerender();
  }));
  return line;
}

/** Renaming a conversation (#225), in the box or its row: one field across redraws, the keys taken while you type. */
let renaming: { chat: string; input: HTMLInputElement; before: string; select: boolean; done?: () => void } | null = null;

export const renamingChat = (): string | null => renaming?.chat ?? null;

export function startRename(chat: RequestChat, done?: () => void): void {
  if (renaming) finishRename(false);
  const input = document.createElement("input");
  input.className = "chat-rename-input";
  input.maxLength = MAX_CHAT_NAME;
  input.value = chat.name;
  input.setAttribute("aria-label", t("chat.rename"));
  input.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    if (event.key === "Enter") {
      event.preventDefault();
      finishRename(true);
    } else if (event.key === "Escape") {
      // Esc ends the renaming, not the box around it.
      event.preventDefault();
      event.stopPropagation();
      finishRename(false);
    }
  });
  input.addEventListener("blur", () => {
    // A redraw moves it, which blurs it in Chromium (WebView2) while still drawn (#281): judged once
    // the island drew and gave it the keys back. Only a blur with it drawn, without them, is a click elsewhere.
    queueMicrotask(() => {
      if (renaming?.input === input && input.isConnected && document.activeElement !== input) finishRename(false);
    });
  });
  // A character being composed (an accent) is not cut by a redraw, as in the box's field.
  input.addEventListener("compositionstart", () => {
    state.composing = true;
  });
  input.addEventListener("compositionend", () => {
    state.composing = false;
    rerender();
  });
  holdKeys("rename", true);
  renaming = { chat: chat.id, input, before: chat.name, select: true, done };
  rerender();
}

function finishRename(save: boolean): void {
  const done = renaming;
  if (!done) return;
  renaming = null;
  state.composing = false;
  const name = done.input.value.trim();
  if (save && name !== done.before) void api.requestsRename(done.chat, name).catch(() => { /* The old name stays. */ });
  holdKeys("rename", false);
  done.done?.();
  rerender();
}

/** The name's field, and how it ends. */
export function renameField(): HTMLElement {
  const node = el("div", "chat-rename");
  if (renaming) node.append(renaming.input, el("small", undefined, t("chat.renameHint")));
  return node;
}

/** Called once the island drew: the field gets the keys back; gone from sight (the island folded, the row closed), the renaming ends. */
export function renameDrawn(): void {
  if (!renaming) return;
  const input = renaming.input;
  if (!input.isConnected) {
    // After this draw, not inside it: ending redraws the island.
    queueMicrotask(() => finishRename(false));
    return;
  }
  if (document.activeElement !== input) input.focus({ preventScroll: true });
  if (renaming.select) {
    renaming.select = false;
    input.select();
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
  const model = chosenModel(lastView, agent);
  const chat = currentChat(lastView);
  // One message at a time in a conversation: the box says so before trying.
  if (chat?.busy) {
    state.error = "chat-busy";
    rerender();
    return;
  }
  await send({
    agent,
    model: model.id,
    mode: state.modes[agent],
    effort: effortFor(model, agent),
    ultracode: ultracodeOn(lastView, agent),
    folder: chat?.folder ?? state.folder,
    prompt,
    resume: chat?.session ?? null,
  });
}

/** One request, exactly as it was sent. */
async function send(pending: Pending): Promise<void> {
  if (state.sending) return;
  state.sending = true;
  state.error = null;
  rerender();
  try {
    const id = await api.requestsStart(pending);
    // What you wrote since, if anything, stays.
    if (state.draft.trim() === pending.prompt) {
      state.draft = "";
      if (area) area.value = "";
    }
    // Sent: it goes on from the list; the box starts a new one (#263).
    state.chatPick = null;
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
