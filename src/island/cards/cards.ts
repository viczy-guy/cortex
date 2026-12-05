/** The open island's cards and rows: an agent's row, approvals and questions. */

import {
  type AlwaysRule,
  type Answers,
  api,
  type PendingApproval,
  type Question,
  type SessionView,
} from "../../shared/ipc";
import { diffView } from "../../shared/diff-view";
import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { alwaysScope } from "../../shared/rules";
import { answers, type Press } from "./settle";

export function stateLabel(state: SessionView["state"]): string {
  switch (state) {
    case "idle": return t("state.idle");
    case "thinking": return t("state.thinking");
    case "working": return t("state.working");
    case "waiting_approval": return t("state.needsYou");
    case "waiting_input": return t("state.needsYou");
    case "finished": return t("state.done");
    case "error": return t("state.error");
  }
}

/**
 * An agent in the Agents tab (#255): where it works and since when, what it
 * does in its color, and what was asked, or its last steps. A click puts its
 * color back to gray, as the old session card did.
 */
export function agentRow(session: SessionView, tag: HTMLElement, tone: string, ago: string, seen: () => void): HTMLElement {
  const row = el("button", `rev-row agent-row tone-${tone}`);
  row.type = "button";
  const folder = session.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? session.key.agent;
  const doing = (session.state === "working" || session.state === "thinking") && session.current ? fromRust(session.current) : stateLabel(session.state);
  const steps = session.ticker.slice(-3).map((step) => fromRust(step.label));
  const trail = session.prompt ? `“${session.prompt}”` : steps.length > 0 ? `↳ ${steps.join(" · ")}` : "";
  row.append(tag, el("span", "rev-title", folder), el("span", "rev-age", ago), el("span", "rev-sub agent-doing", doing));
  if (trail) row.append(el("span", "rev-sub agent-trail", trail));
  row.addEventListener("click", (event) => {
    event.stopPropagation();
    seen();
  });
  return row;
}

export function approvalCard(approval: PendingApproval): HTMLElement {
  const card = el("div", "card approval");
  notePresses(card, approval.request_id);

  const head = el("div", "card-head");
  head.append(el("span", "state-dot state-waiting_approval"));
  head.append(el("span", "title", t("card.needsApproval", approval.tool_name)));
  // Asked from the island (#86): it waits 9 minutes, and there is no terminal to answer in.
  if (approval.request) head.append(el("span", "card-from", t("card.fromIsland")));
  head.append(el("span", "meta", approval.session.agent));
  card.append(head);

  if (approval.detail) {
    card.append(el("div", "detail", approval.detail));
  }
  if (approval.diff.length > 0) {
    const diff = diffView(approval.diff);
    diff.dataset.scroll = `diff:${approval.request_id}`;
    card.append(diff);
    if (approval.diff_hidden > 0) {
      card.append(el("div", "meta", t("card.moreLines", approval.diff_hidden)));
    }
  }

  const id = approval.request_id;
  const actions = el("div", "actions");
  actions.append(button("btn-deny", t("card.deny"), settled(id, () => void api.respond(id, "deny"))));
  actions.append(button("btn-allow", t("card.allow"), settled(id, () => void api.respond(id, "allow"))));
  if (approval.always_rule) {
    const always = button("btn-neutral", alwaysLabel(approval.always_rule), settled(id, () =>
      void api.respond(id, "always"),
    ));
    always.title = alwaysScope(approval.always_rule);
    actions.append(always);
  }
  if (!approval.request) actions.append(terminalLink(id));
  card.append(actions);

  return card;
}

/** When each card was first drawn (#242, `settle.ts`). */
const shownAt = new Map<string, number>();
/** The press a click comes from: a slow release is still the early press, and its count tells a double click. */
let press: (Press & { id: string }) | null = null;
// Only the click right after it: a press dragged off, or on a card's text,
// never times a later key. The click comes in the same turn as the mouseup.
window.addEventListener("mouseup", () => window.setTimeout(() => { press = null; }), true);

/** Every card notes the presses on its buttons, before they hear the click. */
function notePresses(card: HTMLElement, id: string): void {
  card.addEventListener("mousedown", (event) => {
    if (event.target instanceof Element && event.target.closest("button")) press = { id, at: performance.now(), count: event.detail };
  }, true);
}

/** `act`, for a click that answers the card (`answers`); any other is dropped. */
function settled(id: string, act: () => void): () => void {
  if (!shownAt.has(id)) shownAt.set(id, performance.now());
  return () => {
    const from = press?.id === id ? press : null;
    press = null;
    if (answers(shownAt.get(id) ?? 0, from, performance.now())) act();
  };
}

/** Bash rules cover a whole program, so the button names it. */
function alwaysLabel(rule: AlwaysRule): string {
  if (rule.tool_name !== "Bash") return t("card.always");
  const program = rule.pattern.length > 18 ? `${rule.pattern.slice(0, 17)}…` : rule.pattern;
  return t("card.alwaysAllow", program);
}

// ---------------------------------------------------------------------------
// Questions. Selections are view state: they live here, keyed by request id,
// so they survive re-renders and vanish with the card.

type Selection = Map<string, Set<string>>;
const selections = new Map<string, Selection>();

/** Forget selections, and when they were shown, of cards that no longer exist. */
export function pruneSelections(liveRequestIds: Set<string>): void {
  for (const id of selections.keys()) {
    if (!liveRequestIds.has(id)) selections.delete(id);
  }
  for (const id of shownAt.keys()) {
    if (!liveRequestIds.has(id)) shownAt.delete(id);
  }
}

export function questionCard(approval: PendingApproval, rerender: () => void): HTMLElement {
  const id = approval.request_id;
  const selection = selections.get(id) ?? new Map<string, Set<string>>();
  selections.set(id, selection);

  const card = el("div", "card approval");
  notePresses(card, id);

  const head = el("div", "card-head");
  head.append(el("span", "state-dot state-waiting_approval"));
  head.append(el("span", "title", t("card.question")));
  head.append(el("span", "meta", approval.session.agent));
  card.append(head);

  const submit = settled(id, () => void api.answer(id, toAnswers(approval.questions, selection)));
  // One single-choice question: a click is the whole answer.
  const instant =
    approval.questions.length === 1 && !approval.questions[0]!.multi_select;

  for (const question of approval.questions) {
    const chosen = selection.get(question.question) ?? new Set<string>();
    selection.set(question.question, chosen);

    const block = el("div", "question");
    if (question.header) block.append(el("span", "question-header", question.header));
    block.append(el("div", "question-text", question.question));

    const options = el("div", "options");
    for (const option of question.options) {
      const selected = chosen.has(option.label);
      const node = button(selected ? "btn-option selected" : "btn-option", option.label, settled(id, () => {
        if (question.multi_select) {
          if (selected) chosen.delete(option.label);
          else chosen.add(option.label);
        } else {
          chosen.clear();
          chosen.add(option.label);
        }
        if (instant) submit();
        else rerender();
      }));
      node.setAttribute("aria-pressed", String(selected));
      if (option.description) node.title = option.description;
      options.append(node);
    }
    block.append(options);
    card.append(block);
  }

  const actions = el("div", "actions");
  if (!instant) {
    const complete = approval.questions.every(
      (q) => (selection.get(q.question)?.size ?? 0) > 0,
    );
    const send = button("btn-allow", t("card.send"), submit);
    send.disabled = !complete;
    actions.append(send);
  }
  actions.append(terminalLink(id));
  card.append(actions);

  return card;
}

function toAnswers(questions: Question[], selection: Selection): Answers {
  const answers: Answers = {};
  for (const q of questions) {
    // Keep the option order of the question, not the click order.
    const chosen = selection.get(q.question) ?? new Set<string>();
    answers[q.question] = q.options
      .map((o) => o.label)
      .filter((label) => chosen.has(label))
      .join(", ");
  }
  return answers;
}

function terminalLink(requestId: string): HTMLElement {
  // A button, not a span: one of the card's answers, it takes the keyboard too.
  const link = el("button", "terminal-link", t("card.terminal"));
  link.type = "button";
  const answer = settled(requestId, () => void api.respond(requestId, "ask"));
  link.addEventListener("click", (event) => {
    event.stopPropagation();
    answer();
  });
  return link;
}
