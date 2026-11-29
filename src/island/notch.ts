/**
 * The pieces of the new island (#77, #78): the state color, the agent tags
 * and the pull request icon. View helpers only; the state comes from Rust.
 */

import { el } from "../shared/dom";
import type { SessionView } from "../shared/ipc";

/** One meaning per color, on the mascot and the border at once. */
export type Tone = "gray" | "green" | "atlantis" | "blue" | "amber" | "red";

// Atlantis's turquoise (#173): a plan of yours ready asks less than a review does.
const RANK: Record<Tone, number> = { gray: 0, green: 1, atlantis: 2, blue: 3, amber: 4, red: 5 };

export const rank = (tone: Tone): number => RANK[tone];

export const sessionKey = (session: SessionView): string => `${session.key.agent}/${session.key.session_id}`;

/**
 * Amber while the agent waits for you; green when it finished and red when it
 * failed, until it moves on or you click (`seen`). Looking is not enough
 * (#126). A card stays amber until it is answered.
 */
export function sessionTone(session: SessionView, seen: boolean): Tone {
  switch (session.state) {
    case "waiting_approval":
      return "amber";
    case "waiting_input":
      return seen ? "gray" : "amber";
    case "finished":
      return seen ? "gray" : "green";
    case "error":
      return seen ? "gray" : "red";
    default:
      return "gray";
  }
}

export function topTone(tones: Iterable<Tone>): Tone {
  let top: Tone = "gray";
  for (const tone of tones) if (RANK[tone] > RANK[top]) top = tone;
  return top;
}

/** Whoever needs you first, then the most recent. */
export function byUrgency(sessions: SessionView[], tone: (s: SessionView) => Tone): SessionView[] {
  return [...sessions].sort((a, b) => RANK[tone(b)] - RANK[tone(a)] || b.last_event_ms - a.last_event_ms);
}

/**
 * The agents Cortex knows by name, each with its own glyph on a 16-point
 * grid, one stroked path (#195). The glyphs are ours: the makers' logos are
 * their trademarks, and neither Anthropic's nor OpenAI's rules let another
 * app show them, or anything drawn to look like them, without written
 * permission. The names, in plain text, they do allow.
 */
const KNOWN: Record<string, { name: string; glyph: string }> = {
  // Code, between its angle brackets.
  "claude-code": { name: "Claude Code", glyph: "M6 4.5L2.5 8L6 11.5M10 4.5L13.5 8L10 11.5" },
  // A prompt and its cursor.
  codex: { name: "Codex", glyph: "M3 4.5L7 8L3 11.5M8.5 12h4.5" },
  // The twins, as the zodiac draws them: two pillars under one lintel.
  gemini: { name: "Gemini", glyph: "M3.5 3.5h9M3.5 12.5h9M6 3.5v9M10 3.5v9" },
};
/** Any other agent: a cell of its own color. */
const ANY_GLYPH = "M8 3l4.3 2.5v5L8 13l-4.3-2.5v-5z";
const PALETTE = 6;
const known = (agent: string): { name: string; glyph: string } | undefined => (Object.hasOwn(KNOWN, agent) ? KNOWN[agent] : undefined);

/** One of the agents drawn with a glyph of its own; the others share one, and are told apart by name. */
export const agentKnown = (agent: string): boolean => known(agent) !== undefined;

/** "Claude Code" for claude-code; any other agent goes by the name it gave. */
export const agentName = (agent: string): string => known(agent)?.name ?? agent;

/** A stable color per agent name: known agents have their own, others share a palette. */
export function agentColorClass(agent: string): string {
  if (known(agent)) return `agent-${agent}`;
  let hash = 0;
  for (const ch of agent) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
  return `agent-c${hash % PALETTE}`;
}

/** The agent's glyph on its color, in place of its initials (#195): its name is the label, for a pointer and a screen reader. */
export function agentIcon(agent: string, label = agentName(agent)): HTMLElement {
  const node = el("span", `tag ${agentColorClass(agent)}`);
  node.title = label;
  node.setAttribute("role", "img");
  node.setAttribute("aria-label", label);
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "tag-icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", known(agent)?.glyph ?? ANY_GLYPH);
  svg.append(path);
  node.append(svg);
  return node;
}

export function agentTag(session: SessionView, tone: Tone, label: string): HTMLElement {
  const node = agentIcon(session.key.agent, `${agentName(session.key.agent)} · ${label}`);
  node.append(el("span", `tag-dot tone-${tone}`));
  return node;
}

const SVG = "http://www.w3.org/2000/svg";

/**
 * Atlantis's sign (#173): waves on a disc, ours. The official logo is the
 * Linux Foundation's trademark, and the ring turning around it would alter it.
 */
export function atlantisIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "atl-icon");
  svg.setAttribute("aria-hidden", "true");
  const disc = document.createElementNS(SVG, "circle");
  disc.setAttribute("cx", "8");
  disc.setAttribute("cy", "8");
  disc.setAttribute("r", "7.4");
  svg.append(disc);
  for (const d of ["M3.3 7.3c1-.9 2-.9 3 0s2 .9 3 0 2-.9 3.1 0", "M4.1 10.4c.9-.8 1.9-.8 2.8 0s1.9.8 2.8 0 1.8-.8 2.6 0"]) {
    const wave = document.createElementNS(SVG, "path");
    wave.setAttribute("d", d);
    svg.append(wave);
  }
  return svg;
}

/** Two branches meeting: the pull request sign. */
export function prIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "pr-icon");
  svg.setAttribute("aria-hidden", "true");
  for (const d of [
    "M4 5.3v5.4",
    "M12 10.7V6a2 2 0 0 0-2-2H7.5",
    "M9 2.5 7.5 4 9 5.5",
    "M5.8 3.5a1.8 1.8 0 1 1-3.6 0 1.8 1.8 0 0 1 3.6 0z",
    "M5.8 12.5a1.8 1.8 0 1 1-3.6 0 1.8 1.8 0 0 1 3.6 0z",
    "M13.8 12.5a1.8 1.8 0 1 1-3.6 0 1.8 1.8 0 0 1 3.6 0z",
  ]) {
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}
