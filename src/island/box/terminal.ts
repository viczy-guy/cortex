/**
 * The island's terminal (#86, ADR 0006, 13): your shell, drawn
 * by xterm.js. It starts on your click and runs until your "End", its
 * `exit`, or Ferlo quitting: the island folding away only hides it. One
 * element across the island's redraws: each new box takes it in. Each
 * shell gets a fresh xterm: nothing an older one printed can answer for it.
 */

import type { FitAddon } from "@xterm/addon-fit";
import type { Terminal } from "@xterm/xterm";
import { el } from "../../shared/dom";
import { api, type TerminalOutput, type TerminalResume } from "../../shared/ipc";

/** A paste goes to the shell in pieces of at most this many characters (3 bytes each at most: under Rust's 64 KiB). */
const PIECE = 16_000;
/** The shell has not read yet: what you typed waits this long before it is tried again. */
const RETRY_MS = 50;
/** What was drawn is told in steps this size, well under what Rust lets wait (1 MiB). */
const DRAWN_STEP = 128 * 1024;

/** xterm.js is most of the island's code: read at your first terminal, not at launch (#305). */
const load = async (): Promise<{ Term: typeof Terminal; Fit: typeof FitAddon }> => {
  const [{ Terminal: Term }, { FitAddon: Fit }] = await Promise.all([import("@xterm/xterm"), import("@xterm/addon-fit"), import("@xterm/xterm/css/xterm.css")]);
  return { Term, Fit };
};
let lib: Awaited<ReturnType<typeof load>> | null = null;

type Status =
  | { state: "off" }
  /** Asked for: it starts once the box is drawn, at the box's size. */
  | { state: "starting"; asked: boolean }
  | { state: "on"; id: number }
  | { state: "ended"; code: number }
  | { state: "failed"; error: string };

let status: Status = { state: "off" };
let term: Terminal | null = null;
let fit: FitAddon | null = null;
let observer: ResizeObserver | null = null;
let host: HTMLElement | null = null;
/** Bumped by each start: what an older shell sends after it is not this one's. */
let session = 0;
/** Writes go one after the other: they reach the shell in the order typed. */
let writes: Promise<unknown> = Promise.resolve();
/** Typed (or the terminal's replies) while the shell starts: sent once it runs. */
let early: string[] = [];
/** Bytes drawn and not told yet. */
let drawn = 0;
/** The keys go to it once it is there. */
let wantKeys = false;
/** The conversation the one started goes on with (#262); none, your shell. */
let resuming: TerminalResume | null = null;
let redraw: () => void = () => {
  /* Set by the box. */
};

export const terminalState = (): Status["state"] => status.state;
export const terminalError = (): string => (status.state === "failed" ? status.error : "");

/** Your click: the shell starts once the box is drawn; with `resume`, the agent going on with that conversation (#262). */
export function startTerminal(onChange: () => void, resume: TerminalResume | null = null): void {
  redraw = onChange;
  if (status.state === "starting" || status.state === "on") return;
  dispose();
  session += 1;
  early = [];
  drawn = 0;
  resuming = resume;
  status = { state: "starting", asked: false };
  if (lib) return;
  const mine = session;
  load().then((loaded) => {
    lib = loaded;
    if (mine === session) terminalDrawn(false);
  }).catch((error: unknown) => {
    if (mine !== session) return;
    status = { state: "failed", error: String(error) };
    redraw();
  });
}

/** The conversation the terminal goes on with, if that is what it runs. */
export const terminalResuming = (): TerminalResume | null => resuming;

/** Your "End": the shell is hung up; the next click starts a new one. */
export function endTerminal(): void {
  if (status.state === "on") void api.terminalClose(status.id).catch(() => { /* It ends with Ferlo. */ });
  session += 1;
  early = [];
  status = { state: "off" };
  dispose();
}

/** The island folded: the keys leave the shell (it keeps running). */
export function blurTerminal(): void {
  wantKeys = false;
  term?.blur();
}

/** The element the box shows: the same one across redraws. */
export function terminalHost(): HTMLElement {
  host ??= el("div", "ask-term");
  return host;
}

export const terminalFocused = (): boolean => host !== null && host.contains(document.activeElement);

/** Called once the island drew: xterm opens in its element (it measures there), the shell starts at that size, the keys go to it. */
export function terminalDrawn(takeFocus: boolean): void {
  if (!host || !host.isConnected || status.state === "off" || status.state === "failed") return;
  wantKeys ||= takeFocus;
  if (!lib) return;
  const xterm = term ?? open(host, lib);
  fit?.fit();
  if (status.state === "starting" && !status.asked) {
    status.asked = true;
    const mine = session;
    api.terminalOpen(xterm.cols, xterm.rows, (message) => {
      if (mine === session) take(xterm, message);
    }, resuming).then((id) => {
      if (mine !== session) {
        void api.terminalClose(id).catch(() => { /* It ends with Ferlo. */ });
        return;
      }
      if (status.state === "starting") {
        status = { state: "on", id };
        tellDrawn();
        // The box may have changed size while it started.
        void api.terminalResize(id, xterm.cols, xterm.rows).catch(() => { /* The next size tries again. */ });
        for (const data of early.splice(0)) send(data);
      }
      redraw();
    }).catch((error: unknown) => {
      if (mine !== session) return;
      status = { state: "failed", error: String(error) };
      redraw();
    });
  }
  if (wantKeys) xterm.focus();
  wantKeys = false;
}

/** The shell waits for what it printed to be drawn: told in steps. */
function tellDrawn(): void {
  if (drawn < DRAWN_STEP || status.state !== "on") return;
  void api.terminalDrawn(status.id, drawn).catch(() => { /* It ended. */ });
  drawn = 0;
}

/** What the shell sent: its output (a large piece may come as a list of bytes), or its end. */
function take(xterm: Terminal, message: TerminalOutput): void {
  if (message instanceof ArrayBuffer || Array.isArray(message)) {
    const bytes = message instanceof ArrayBuffer ? new Uint8Array(message) : Uint8Array.from(message);
    const mine = session;
    xterm.write(bytes, () => {
      if (mine !== session) return;
      drawn += bytes.length;
      tellDrawn();
    });
  } else if (typeof message === "object" && message !== null && "exit" in message) {
    status = { state: "ended", code: Number(message.exit) };
    redraw();
  }
}

function open(node: HTMLElement, { Term, Fit }: NonNullable<typeof lib>): Terminal {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string): string => css.getPropertyValue(name).trim() || fallback;
  const xterm = new Term({
    fontFamily: token("--font-mono", "monospace"),
    fontSize: 11.5,
    lineHeight: 1.15,
    cursorBlink: true,
    scrollback: 3000,
    theme: {
      background: token("--surface-solid", "#111318"),
      foreground: token("--text", "#ebeef5"),
      cursor: token("--text", "#ebeef5"),
      // The brand color, a third opaque (`#rrggbb` + alpha).
      selectionBackground: `${token("--brand", "#5eead4")}4d`,
    },
  });
  const fitting = new Fit();
  xterm.loadAddon(fitting);
  xterm.open(node);
  xterm.onData((data) => {
    for (const piece of pieces(data)) send(piece);
  });
  xterm.onResize(({ cols, rows }) => {
    if (status.state === "on") void api.terminalResize(status.id, cols, rows).catch(() => { /* The next size tries again. */ });
  });
  observer = new ResizeObserver(() => fitting.fit());
  observer.observe(node);
  term = xterm;
  fit = fitting;
  return xterm;
}

/** The shell's xterm goes, with what it still had to print. */
function dispose(): void {
  observer?.disconnect();
  observer = null;
  term?.dispose();
  term = null;
  fit = null;
  host?.replaceChildren();
}

/** A paste cut in pieces, never between the two halves of one character (an emoji). */
function pieces(data: string): string[] {
  const out: string[] = [];
  for (let at = 0; at < data.length;) {
    let end = Math.min(at + PIECE, data.length);
    const last = data.charCodeAt(end - 1);
    if (end < data.length && last >= 0xd800 && last <= 0xdbff) end -= 1;
    out.push(data.slice(at, end));
    at = end;
  }
  return out;
}

/** One write after the one before. */
function send(data: string): void {
  if (status.state === "starting") {
    early.push(data);
    return;
  }
  if (status.state !== "on") return;
  const id = status.id;
  writes = writes.then(() => write(id, data));
}

/** The shell not reading yet: it waits and tries again, so nothing you typed or pasted is lost or cut; once that shell ended, what is left is dropped without a call. */
async function write(id: number, data: string): Promise<void> {
  for (;;) {
    if (status.state !== "on" || status.id !== id) return;
    try {
      await api.terminalWrite(id, data);
      return;
    } catch (error) {
      if (error !== "full") return;
      await new Promise((resume) => window.setTimeout(resume, RETRY_MS));
    }
  }
}
