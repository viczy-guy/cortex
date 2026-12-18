/** The JiraBot's face, drawn here (not Jira's logo): a ticket with an antenna. */

import { shape } from "../../shared/dom";

/** `thinks`: it reads, its light blinking; `glad` and `sad`: how it ended (#313). */
export type BotMood = "thinks" | "glad" | "sad";

export function face(size: number, mood?: BotMood): SVGElement {
  const eye = (x: number): SVGElement =>
    mood === "glad" ? shape("path", { class: "jira-arc", d: `M${x} 20.4q1.45-3 2.9 0` })
    : mood === "sad" ? shape("path", { class: "jira-arc", d: `M${x} 18.2l2.9 2.6m0-2.6l-2.9 2.6` })
    : shape("rect", { x, y: 16.7, width: 2.9, height: 5.2, rx: 1.45 });
  return shape("svg", { class: `jira-face${mood ? ` jira-face--${mood}` : ""}`, width: size, height: size, viewBox: "0 0 32 32", "aria-hidden": "true" },
    shape("path", { class: "jira-mast", d: "M16 8.5V4.4" }),
    shape("circle", { class: "jira-light", cx: 16, cy: 3.4, r: 2.2 }),
    shape("path", { class: "jira-ticket", d: "M7 8.5h18a3 3 0 0 1 3 3v3.2a3.1 3.1 0 0 0 0 6.2v3.6a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3v-3.6a3.1 3.1 0 0 0 0-6.2v-3.2a3 3 0 0 1 3-3z" }),
    shape("path", { class: "jira-top", d: "M7 8.5h18a3 3 0 0 1 3 3v1.5H4v-1.5a3 3 0 0 1 3-3z" }),
    shape("rect", { class: "jira-screen", x: 8.2, y: 14.6, width: 15.6, height: 9.4, rx: 4.7 }),
    shape("g", { class: "jira-eyes" }, eye(11.5), eye(17.6)),
  );
}
