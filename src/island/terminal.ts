/**
 * The terminal in the island's box (#86, ADR 0006, 13): your shell, drawn
 * by xterm.js. It starts on your click and runs until your ×, its `exit`,
 * or Ferlo quitting: the island folding away only hides it. One element
 * across the island's redraws: each new box takes it in.
 */

import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { el } from "../shared/dom";
import { api } from "../shared/ipc";

/** A paste goes to the shell in pieces of this many characters (at most 3 bytes each: under Rust's 64 KiB). */
const PIECE = 16_000;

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
let host: HTMLElement | null = null;
/** Bumped by each start: what an older shell sends after it is not this one's. */
let session = 0;
/** Writes go one after the other: they reach the shell in the order typed. */
let writes: Promise<unknown> = Promise.resolve();
/** Typed (or the terminal's replies) while the shell starts: sent once it runs. */
let early: string[] = [];
let redraw: () => void = () => {
  /* Set by the box. */
};

export const terminalState = (): Status["state"] => status.state;
export const terminalError = (): string => (status.state === "failed" ? status.error : "");

/** Your click: the shell starts once the box is drawn. */
export function startTerminal(onChange: () => void): void {
  redraw = onChange;
  if (status.state === "starting" || status.state === "on") return;
  term?.reset();
  early = [];
  status = { state: "starting", asked: false };
}

/** Your ×: the shell is hung up; the next click starts a new one. */
export function endTerminal(): void {
  if (status.state === "on") void api.terminalClose(status.id).catch(() => { /* It ends with Ferlo. */ });
  session += 1;
  early = [];
  status = { state: "off" };
  term?.reset();
}

/** The island folded: the keys leave the shell (it keeps running). */
export function blurTerminal(): void {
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
  if (!host || !host.isConnected) return;
  const xterm = term ?? open(host);
  fit?.fit();
  if (status.state === "starting" && !status.asked) {
    status.asked = true;
    const mine = ++session;
    api.terminalOpen(xterm.cols, xterm.rows, (message) => {
      if (mine !== session) return;
      if (message instanceof ArrayBuffer) {
        xterm.write(new Uint8Array(message));
        return;
      }
      status = { state: "ended", code: message.exit };
      redraw();
    }).then((id) => {
      if (mine !== session) {
        void api.terminalClose(id).catch(() => { /* It ends with Ferlo. */ });
        return;
      }
      if (status.state === "starting") status = { state: "on", id };
      for (const data of early.splice(0)) send(data);
      redraw();
    }).catch((error: unknown) => {
      if (mine !== session) return;
      status = { state: "failed", error: String(error) };
      redraw();
    });
  }
  if (takeFocus) xterm.focus();
}

function open(node: HTMLElement): Terminal {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string): string => css.getPropertyValue(name).trim() || fallback;
  const xterm = new Terminal({
    fontFamily: token("--font-mono", "monospace"),
    fontSize: 11.5,
    lineHeight: 1.15,
    cursorBlink: true,
    scrollback: 3000,
    theme: {
      background: token("--surface-solid", "#111318"),
      foreground: token("--text", "#ebeef5"),
      cursor: token("--text", "#ebeef5"),
      selectionBackground: "rgba(94, 234, 212, 0.3)",
    },
  });
  const fitting = new FitAddon();
  xterm.loadAddon(fitting);
  xterm.open(node);
  xterm.onData((data) => {
    for (let at = 0; at < data.length; at += PIECE) send(data.slice(at, at + PIECE));
  });
  xterm.onResize(({ cols, rows }) => {
    if (status.state === "on") void api.terminalResize(status.id, cols, rows).catch(() => { /* The next size tries again. */ });
  });
  new ResizeObserver(() => fitting.fit()).observe(node);
  term = xterm;
  fit = fitting;
  return xterm;
}

/** One write after the one before; one the shell did not take is dropped, as a real terminal's would be. */
function send(data: string): void {
  if (status.state === "starting") {
    early.push(data);
    return;
  }
  if (status.state !== "on") return;
  const id = status.id;
  writes = writes.then(() => api.terminalWrite(id, data)).catch(() => { /* Ended, or not reading. */ });
}
