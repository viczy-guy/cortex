/** Cards of the expanded panel: sessions, approvals and questions. */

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

export function sessionCard(session: SessionView): HTMLElement {
  const card = el("div", "card");

  const head = el("div", "card-head");
  head.append(el("span", `state-dot state-${session.state}`));
  head.append(el("span", "title", session.key.agent));
  head.append(el("span", "meta", stateLabel(session.state)));
  card.append(head);

  if (session.ticker.length > 0) {
    const steps = el("div", "steps");
    for (const step of session.ticker.slice(-4)) {
      steps.append(el("div", "step", fromRust(step.label)));
    }
    card.append(steps);
  }

  if (session.changes.length > 0) {
    const changes = el("div", "changes");
    for (const change of session.changes.slice(-6)) {
      const row = el("div", "change");
      row.append(el("span", "add", `+${change.added}`));
      row.append(el("span", "del", `−${change.removed}`));
      row.append(el("span", "path", change.path));
      changes.append(row);
    }
    card.append(changes);
  }

  return card;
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

/**
 * When each card was first drawn. The next card takes the place of the one
 * just answered within milliseconds: a double click's second half would
 * answer a card nobody read, or make an Always rule from it (#242).
 */
const shownAt = new Map<string, number>();
const SETTLE_MS = 400;
/** The last press on a card: a click is timed from it (a slow release is still the early press), and its count tells a double click. */
let press: { id: string; at: number; count: number } | null = null;

/** Every card notes its presses, before its buttons hear the click. */
function notePresses(card: HTMLElement, id: string): void {
  card.addEventListener("mousedown", (event) => {
    if (event.target instanceof Element && event.target.closest("button")) press = { id, at: performance.now(), count: event.detail };
  }, true);
}

/**
 * `act`, for a click pressed once the card has been in sight a moment, and
 * not the second half of a double click; any other click is dropped. A key
 * (no press) is timed from the click itself.
 */
function settled(id: string, act: () => void): () => void {
  if (!shownAt.has(id)) shownAt.set(id, performance.now());
  return () => {
    // A press left without its click (dragged off) does not time a later key.
    const from = press?.id === id && performance.now() - press.at < 2000 ? press : null;
    press = null;
    const at = from?.at ?? performance.now();
    if (at - (shownAt.get(id) ?? 0) < SETTLE_MS || (from?.count ?? 1) > 1) return;
    act();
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
