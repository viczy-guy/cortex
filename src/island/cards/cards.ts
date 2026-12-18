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
import type { Mascot } from "../../shared/mascots";
import { alwaysScope } from "../../shared/rules";
import { sticker, waitingOn } from "../helpers/helpers";
import { agentIcon, agentName } from "../notch";
import { answers, keyAnswer, type Press, SETTLE_MS } from "./settle";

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
/** What a session does now, and the line under it: its prompt, or its last steps. */
export function agentWords(session: SessionView): { doing: string; trail: string } {
  // Stopped with helpers still at work, it is not done: it waits on them (#257).
  const doing = waitingOn(session) ?? ((session.state === "working" || session.state === "thinking") && session.current ? fromRust(session.current) : stateLabel(session.state));
  const steps = session.ticker.slice(-3).map((step) => fromRust(step.label));
  return { doing, trail: session.prompt ? `“${session.prompt}”` : steps.length > 0 ? `↳ ${steps.join(" · ")}` : "" };
}

export function agentRow(session: SessionView, tag: HTMLElement, tone: string, ago: string, seen: () => void): HTMLElement {
  const row = el("button", `rev-row agent-row tone-${tone}`);
  row.type = "button";
  const folder = session.cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? session.key.agent;
  const { doing, trail } = agentWords(session);
  row.append(tag, el("span", "rev-title", folder), el("span", "rev-age", ago), el("span", "rev-sub agent-doing", doing));
  if (trail) row.append(el("span", "rev-sub agent-trail", trail));
  row.addEventListener("click", (event) => {
    event.stopPropagation();
    seen();
  });
  return row;
}

/** What a tool asks to do, in words (#256); any other is "wants to use <tool>". */
const WANTS = new Map<string, "card.wantsRun" | "card.wantsEdit" | "card.wantsWrite" | "card.wantsRead" | "card.wantsFetch">([
  ["Bash", "card.wantsRun"],
  ["Edit", "card.wantsEdit"],
  ["MultiEdit", "card.wantsEdit"],
  ["NotebookEdit", "card.wantsEdit"],
  ["Write", "card.wantsWrite"],
  ["Read", "card.wantsRead"],
  ["WebFetch", "card.wantsFetch"],
]);

/**
 * A permission (#256): who asks for what, in words, and where; what runs;
 * the risks Rust found to be facts; one filled button, Allow once, with Deny
 * beside it. Always counts for good: it is a click away, far to the left,
 * and says exactly what it would allow.
 */
let moreOpen: string | null = null;

/** A card as a line: who wants what, and where. */
export function cardLine(approval: PendingApproval): HTMLElement[] {
  const wants = WANTS.get(approval.tool_name);
  const asks = approval.questions.length > 0 ? t("island.asks") : wants ? t(wants) : t("card.wantsTool", approval.tool_name);
  const folder = approval.folder?.split(/[\\/]/).filter(Boolean).at(-1);
  const words = el("span", "say-text");
  words.append(el("b", undefined, `${agentName(approval.session.agent)} ${asks}`), el("small", undefined, [folder, approval.detail].filter(Boolean).join(" · ")));
  return [agentIcon(approval.session.agent), words];
}

export function approvalCard(approval: PendingApproval, mascot: Mascot, rerender: () => void): HTMLElement {
  const id = approval.request_id;
  const card = el("div", "card approval permission");
  card.dataset.card = id;
  notePresses(card, id);
  lightUp(card, id);

  const agent = approval.session.agent;
  const wants = WANTS.get(approval.tool_name);
  const who = el("span", "card-who");
  const asks = wants ? t(wants) : t("card.wantsTool", approval.tool_name);
  // A helper asking (#257) is named, with its sticker; its conversation is the folder's.
  const helper = approval.helper;
  if (helper) who.append(sticker(helper, mascot), el("b", undefined, helper), ` ${t("card.helper")} ${asks}`);
  else who.append(el("b", undefined, agentName(agent)), ` ${asks}`);
  const head = el("div", "card-head");
  head.append(agentIcon(agent), who);
  // A tool with no words of its own is named in the phrase already.
  if (wants) head.append(el("span", "card-tool", approval.tool_name));
  card.append(head);

  const where = el("div", "card-where");
  const folder = approval.folder?.split(/[\\/]/).filter(Boolean).at(-1);
  if (folder) where.append(`${t(helper ? "card.inChatOf" : "card.inFolder")} `, el("code", undefined, folder), " · ");
  // Asked from the island (#86): it waits 9 minutes, and there is no terminal to answer in.
  where.append(approval.request ? el("span", "card-from", t("card.fromIsland")) : terminalLink(id));
  card.append(where);

  if (approval.detail) {
    const detail = el("div", "detail");
    if (approval.tool_name === "Bash") detail.append(el("i", undefined, "$"));
    detail.append(approval.detail);
    card.append(detail);
  }
  if (approval.diff.length > 0) {
    const diff = diffView(approval.diff);
    diff.dataset.scroll = `diff:${approval.request_id}`;
    card.append(diff);
    if (approval.diff_hidden > 0) {
      card.append(el("div", "meta", t("card.moreLines", approval.diff_hidden)));
    }
  }

  const risks = [approval.outside_project && t("card.outsideProject"), approval.outside_sandbox && t("card.outsideSandbox")];
  if (risks.some(Boolean)) {
    const row = el("div", "card-risks");
    for (const risk of risks) if (risk) row.append(el("span", "card-risk", risk));
    card.append(row);
  }

  const actions = el("div", "actions");
  const rule = approval.always_rule;
  if (rule) {
    const open = moreOpen === id;
    if (open) {
      const always = button("card-rule", "", settled(id, () =>
        void api.respond(id, "always").then((holds) => {
          // Only a rule written down: not for a card gone meanwhile, nor one the disk refused.
          if (holds) ruleSaved(rule, rerender);
        }),
      ));
      always.append(el("b", undefined, alwaysLabel(rule)), el("small", undefined, alwaysScope(rule)));
      card.append(always);
    }
    const more = button("btn-neutral card-always", t("card.more"), () => {
      moreOpen = open ? null : id;
      rerender();
    });
    more.setAttribute("aria-expanded", String(open));
    actions.append(more);
  }
  actions.append(button("btn-neutral card-deny", t("card.deny"), settled(id, () => void api.respond(id, "deny"))));
  actions.append(button("btn-allow", t("card.allow"), settled(id, () => void api.respond(id, "allow"))));
  card.append(actions);

  return card;
}

/** Its buttons light up once a click on them counts (`SETTLE_MS`, #242), however often the card is drawn again. */
export function lightUp(card: HTMLElement, id: string): void {
  if (!shownAt.has(id)) shownAt.set(id, performance.now());
  const left = SETTLE_MS - (performance.now() - (shownAt.get(id) ?? 0));
  if (left <= 0) card.classList.add("card--ready");
  else window.setTimeout(() => card.classList.add("card--ready"), left);
}

/**
 * The permission card a click went to: ↵ allows it and esc denies it, until
 * a click goes elsewhere (#256). Never without that click: the island does
 * not take the keyboard by itself (ADR 0006), and Always has no key.
 */
let armed: string | null = null;
const CONTROLS = "button, a, input, textarea, select, [contenteditable], [role=button]";

/**
 * A click that took the island's keys, or `null` for any other: pressed and
 * let go on a permission card past its buttons, and counting as a click on
 * its buttons would (`answers`), it gives the card ↵ and esc; a click on one
 * of its buttons, even one dropped as too early or dragged on or off it, or
 * anywhere else, takes them away.
 */
export function armCard(click: MouseEvent | null): void {
  armed = null;
  const target = click?.target;
  if (!click || !(target instanceof Element) || target.closest(CONTROLS)) return;
  const card = target.closest<HTMLElement>(".permission");
  const id = card?.dataset.card;
  // Where it was let go: a press dragged onto a button sends its click to the card all the same.
  const at = document.elementFromPoint(click.clientX, click.clientY);
  if (!card || id === undefined || !at || at.closest(CONTROLS) || !card.contains(at)) return;
  const from = press?.id === id && !press.control ? press : null;
  const now = performance.now();
  if (from && answers(shownAt.get(id) ?? now, from, now)) armed = id;
}

/** ↵ or esc for the permission card in view (`inView`, its id); true when the key was the card's. */
export function cardKey(event: KeyboardEvent, inView: string | null): boolean {
  // A focused control keeps its keys: ↵ on Always is that button's, as a click would be.
  const onControl = event.target instanceof Element && event.target.closest(CONTROLS) !== null;
  const plain = !(event.repeat || event.isComposing || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || onControl);
  const decision = keyAnswer(armed, inView, event.key, plain);
  if (!decision || !armed) return false;
  event.preventDefault();
  const id = armed;
  armed = null;
  void api.respond(id, decision);
  return true;
}

/** "Rule saved ✓" where the card was, for a moment after an Always (#256). */
let saved: { scope: string; until: number } | null = null;
const SAVED_MS = 2500;

/** What a screen reader says of it: one region there from the start, apart from the redraws, its words written anew. */
const heard = el("div", "heard-only");
heard.setAttribute("role", "status");
document.body.append(heard);

function ruleSaved(rule: AlwaysRule, rerender: () => void): void {
  saved = { scope: alwaysScope(rule), until: performance.now() + SAVED_MS };
  const words = `${t("card.ruleSaved")} · ${saved.scope}`;
  heard.textContent = "";
  requestAnimationFrame(() => { heard.textContent = words; });
  rerender();
  window.setTimeout(rerender, SAVED_MS);
}

export function savedNote(): HTMLElement | null {
  if (!saved || performance.now() >= saved.until) return null;
  const note = el("div", "rule-saved");
  note.append(el("i", undefined, "✓"), el("b", undefined, t("card.ruleSaved")), `· ${saved.scope}`);
  return note;
}

/** When each card was first drawn (#242, `settle.ts`), since it was last out of sight. */
const shownAt = new Map<string, number>();

/** The island folded: a card seen again is new to the eye, and waits its moment anew (#256). */
export function cardsOutOfSight(): void {
  shownAt.clear();
}
/** The press a click comes from: a slow release is still the early press, and its count tells a double click. */
let press: (Press & { id: string; control: boolean }) | null = null;
// Only the click right after it: a press dragged off, or on a card's text,
// never times a later key. The click comes in the same turn as the mouseup.
window.addEventListener("mouseup", () => window.setTimeout(() => { press = null; }), true);

/**
 * Every card notes the presses on it, before its buttons, or the click that
 * arms it (`armCard`), hear the click. Only the primary button's, timed from
 * the pointer's own start: a touch's mouse events may all come at its end,
 * and a second button pressed meanwhile is no new press. The mouse event
 * then gives its click count, on the same card only.
 */
export function notePresses(card: HTMLElement, id: string): void {
  card.addEventListener("pointerdown", (event) => {
    if (!event.isPrimary || event.button !== 0) return;
    const control = event.target instanceof Element && event.target.closest(CONTROLS) !== null;
    press = { id, at: performance.now(), count: 1, control };
  }, true);
  card.addEventListener("mousedown", (event) => {
    if (event.button === 0 && press?.id === id) press.count = event.detail;
  }, true);
}

/** `act`, for a click that answers the card (`answers`); any other is dropped. */
export function settled(id: string, act: () => void): () => void {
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
  if (moreOpen && !liveRequestIds.has(moreOpen)) moreOpen = null;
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
  // A helper's question names it, as its approvals do (#257).
  head.append(el("span", "meta", approval.helper ? `${approval.helper} ${t("card.helper")}` : approval.session.agent));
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
