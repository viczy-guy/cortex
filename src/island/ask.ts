/**
 * The box (#86, ADR 0006): a click on the mascot opens it. On top, who
 * answers (Claude Code, the Codex, the terminal); then what you ask; under
 * it, one quiet line with the folder and the model. Enter sends, Esc closes.
 * Only a gesture here starts an agent: nothing that arrives writes in it.
 *
 * View state only: the requests themselves live in Rust.
 */

import { button, el } from "../shared/dom";
import { t } from "../shared/i18n";
import { api, type RequestAgent, type RequestsView } from "../shared/ipc";
import { agentIcon, agentName } from "./notch";
import { blurTerminal, endTerminal, startTerminal, terminalDrawn, terminalError, terminalFocused, terminalHost, terminalState } from "./terminal";

type Who = RequestAgent | "terminal";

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
};

/** The terminal had the keys when the island redrew: they go back to it. */
let terminalHadFocus = false;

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
export const askPicking = (): boolean => state.picking;
export const askComposing = (): boolean => state.composing;

/** Opened by your click: the island may take the keyboard until it closes. `draft` fills the box ("Ask to fix"). */
export function openAsk(resume?: Resume, draft?: string): void {
  state.open = true;
  state.menu = null;
  state.error = null;
  state.trust = null;
  state.resume = resume ?? null;
  if (resume) {
    state.who = resume.agent;
    state.folder = resume.folder;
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
    if (view.last.agent) state.who = view.last.agent;
    state.folder = view.last.folder ?? folders[0] ?? null;
  }
  state.models = { "claude-code": view.last.claude_model, codex: view.last.codex_model };
}

/** The box, drawn again on every redraw; the text field is kept. */
export function askBox(view: RequestsView | null, sessionFolders: string[]): HTMLElement {
  const folders = [...new Set([...(state.folder ? [state.folder] : []), ...(view?.folders ?? []), ...sessionFolders])];
  seed(view, folders);
  const box = el("div", "ask");
  box.dataset.who = state.who;
  box.tabIndex = -1;
  // Esc closes the box from anywhere in it, unless a character is being
  // composed, or it is the shell's (vim, a pager).
  terminalHadFocus = terminalFocused();
  box.addEventListener("keydown", (event) => {
    const live = terminalState() === "on" || terminalState() === "starting";
    const inShell = live && event.target instanceof Element && event.target.closest(".ask-term") !== null;
    if (event.key === "Escape" && !event.isComposing && !inShell) {
      event.preventDefault();
      closeAsk();
      rerender();
    }
  });
  box.append(whoRow(view));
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
  // With the reviewer on, the box says what it is before you send (ADR 0006, 12).
  if (state.who === "claude-code" && view?.reviewer.on) {
    const badge = el("div", "ask-reviewer");
    badge.style.setProperty("--reviewer", view.reviewer.color);
    badge.append(el("b", undefined, view.reviewer.name), el("span", "ask-chip", t("ask.reviewer.experimental")), el("span", "ask-chip", t("ask.reviewer.local")), el("span", undefined, t("ask.reviewer.reads")));
    box.append(badge);
  }
  const input = el("div", "ask-input");
  input.append(textField());
  const send = button("ask-send", "↵", () => void submit());
  send.title = t("ask.send");
  send.setAttribute("aria-label", t("ask.send"));
  send.disabled = state.sending;
  input.append(send);
  box.append(input);
  if (state.error) box.append(el("div", "ask-error", errorText(state.error)));
  box.append(quietLine(view));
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
    node.rows = 2;
    node.maxLength = MAX_PROMPT;
    node.spellcheck = true;
    node.addEventListener("input", () => {
      state.draft = node.value;
      state.error = null;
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
    });
    area = node;
  }
  area.placeholder = t(state.resume ? "ask.placeholderResume" : "ask.placeholder");
  area.setAttribute("aria-label", t("ask.placeholder"));
  if (area.value !== state.draft) area.value = state.draft;
  area.disabled = state.sending;
  return area;
}

function keepCaret(): void {
  if (area) focus = { start: area.selectionStart, end: area.selectionEnd };
}

function whoRow(view: RequestsView | null): HTMLElement {
  const row = el("div", "ask-who");
  for (const id of ["claude-code", "codex"] as const) {
    const found = view?.agents.find((a) => a.id === id)?.path ?? null;
    const node = button(`ask-agent${state.who === id ? " on" : ""}${found || !view ? "" : " missing"}`, "", () => pick(id));
    node.append(agentIcon(id));
    node.title = found || !view ? agentName(id) : t("ask.install", agentName(id));
    node.setAttribute("aria-pressed", String(state.who === id));
    row.append(node);
  }
  const terminal = button(`ask-agent ask-terminal${state.who === "terminal" ? " on" : ""}`, "", () => pick("terminal"));
  terminal.append(terminalIcon());
  terminal.title = t("ask.terminal");
  terminal.setAttribute("aria-pressed", String(state.who === "terminal"));
  row.append(terminal, el("span", "ask-sep"));
  const yours = button(`ask-yours${state.menu === "yours" ? " on" : ""}`, t("ask.yours"), () => {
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

function pick(who: Who): void {
  // A click on the terminal's icon is the click that starts your shell (ADR 0006, 13).
  if (who === "terminal" && terminalState() === "off") startTerminal(rerender);
  state.who = who;
  state.menu = null;
  state.error = null;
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

/** A terminal's mark: a window with a prompt in it. */
function terminalIcon(): HTMLElement {
  const node = el("span", "tag ask-terminal-tag");
  node.setAttribute("aria-hidden", "true");
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "tag-icon");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", "M2.5 3.5h11v9h-11zM5 6.5l2 1.5-2 1.5M8.5 10h2.5");
  svg.append(path);
  node.append(svg);
  return node;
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
    line.append(el("span", "ask-dot", "·"));
    const model = button(`ask-pick${state.menu === "model" ? " on" : ""}`, t("ask.model", modelName(state.models[agent])), () => toggleMenu("model"));
    line.append(model);
  }
  if (view && agent === "codex") line.append(el("span", "ask-note", t("ask.codexSandbox")));
  // The reviewer's switch lives beside the model; Ferlo remembers the last choice.
  if (view && agent === "claude-code") {
    const reviewer = view.reviewer;
    line.append(el("span", "ask-dot", "\u00B7"));
    const toggle = button(`ask-pick ask-reviewer-pick${reviewer.on ? " on" : ""}`, t(reviewer.on ? "ask.reviewer.on" : "ask.reviewer.off", reviewer.name), () => {
      void api.requestsReviewerOn(!reviewer.on).catch(() => { /* Unchanged: the switch shows it. */ });
    });
    toggle.style.setProperty("--reviewer", reviewer.color);
    toggle.setAttribute("aria-pressed", String(reviewer.on));
    line.append(toggle);
  }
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
