/**
 * The JiraBot outside its section (#313), never drawn as a notice: while it
 * works, its face on the closed island with what it does now; once it ends,
 * a balloon of its own, out of the island, with the start of its answer.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type JiraItem } from "../../shared/ipc";
import { face } from "./face";
import { did, jiraCopy, type JiraActions, jiraRetry } from "./jira";
import { errorWords, madeLine, stepLines } from "./words";

/** The balloon's words: its three lines hold no more. */
const MAX_SAID = 400;

/** What it does now, in a line. */
export function botDoing(item: JiraItem): string {
  if (item.state === "changing") return t("jira.changing");
  const now = stepLines(item.steps).at(-1);
  return now?.ok === null ? now.text : item.answer.length > 0 ? t("jira.writing") : t("jira.thinking");
}

/** Its face at work, on the closed island: a click opens its section. `words`, when the island has nothing else to say. */
export function botSign(item: JiraItem, words: boolean, go: () => void): HTMLElement {
  const node = button(`bot-sign${words ? " bot-sign--says" : ""}`, "", go);
  const doing = botDoing(item);
  node.append(face(20, "thinks"));
  if (words) node.append(el("span", undefined, doing));
  node.title = `${t("tabs.jira")} · ${doing}`;
  node.setAttribute("aria-label", node.title);
  return node;
}

/** The same, under the pointer: with a way to stop it. */
export function botRow(item: JiraItem, go: () => void): HTMLElement {
  const node = el("div", "bot-row");
  const see = button("bot-row-go", "", go);
  const words = el("span");
  words.append(el("b", undefined, t("jira.works")), el("small", undefined, botDoing(item)));
  see.append(face(26, "thinks"), words);
  node.append(see);
  // What is on its way to Jira is not stopped halfway.
  if (item.state === "reading") node.append(button("btn-neutral", t("jira.stop"), () => void api.jiraStop(item.id)));
  return node;
}

/** It ended: its face, out of the island, and what it says. */
export function botBalloon(item: JiraItem, fresh: boolean, actions: JiraActions, fold: () => void): HTMLElement {
  const failed = item.state === "failed";
  const node = el("div", `bot-balloon${failed ? " bot-balloon--sad" : ""}${fresh ? " bot-balloon--new" : ""}`);
  node.setAttribute("role", "group");
  const title = t(failed ? "jira.could" : item.changes.length > 0 ? "jira.changed" : "jira.answered");
  node.setAttribute("aria-label", title);
  const bubble = el("div", "bot-bubble");
  const head = el("div", "bot-head");
  const away = button("task-x", "–", fold);
  away.title = t("tasks.fold");
  away.setAttribute("aria-label", t("tasks.fold"));
  head.append(el("b", undefined, title), away);
  const said = item.after.length > 0 ? item.after : item.answer;
  const words = failed ? errorWords(item.error ?? "") : said.map((line) => (line.item ? "• " : "") + line.pieces.map((p) => p.text).join("")).join("\n").slice(0, MAX_SAID);
  const acts = el("div", "actions");
  if (failed && item.changes.length === 0) acts.append(button("btn-neutral", t("jira.again"), () => jiraRetry(item, actions)));
  acts.append(button("btn-allow", `${t(failed ? "jira.see" : "jira.seeAnswer")} ›`, actions.go));
  if (said.length > 0) acts.append(jiraCopy(item));
  bubble.append(head, el("small", "bot-ask", item.ask), ...(failed ? [] : did(item.changes.map((change) => madeLine(change, item.state)))), el("p", "bot-said", words), acts);
  node.append(face(46, failed ? "sad" : "glad"), bubble);
  return node;
}
