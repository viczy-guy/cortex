/**
 * The Jira bot (#309): you ask, it reads Jira and Confluence with your own
 * account and answers. A change waits on a card, here or on the closed
 * island grown into it, with exactly what would go to Jira; the conversation
 * is Rust's (`src-tauri/src/jira.rs`), only what you are looking at lives here.
 */

import { button, copy, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type JiraChange, type JiraItem, type JiraLine, type RequestsView } from "../../shared/ipc";
import { icon } from "../../shared/ui/kit";
import { lightUp, notePresses, settled } from "../cards/cards";
import { keepFocus } from "../history/history";
import { face } from "./face";
import { dropField, fieldText, fillField, textField } from "../notices/field";
import { nowHere } from "../tasks/store";
import { tooLong } from "./long";
import { plain } from "./plain";
import { changeTitle, errorWords, fieldName, madeLine, stepLines } from "./words";

export interface JiraActions {
  redraw: () => void;
  /** Its section, open. */
  go: () => void;
}

const FIELD = "jira";
const MAX_ASK = 4_000;
const MAX_COMMENT = 8_000;

let items: JiraItem[] = [];
/** The model picked, until Ferlo closes; "": the quick one, as it comes. */
let model = "";
let menu = false;
let sending = false;
/** Why the last question, or your answer to its card, did not go. */
let error: string | null = null;
/** The comments you changed on the card that waits, and whether they are being changed. */
const edits = new Map<number, string>();
let editing = false;
/** "Edit" just pressed: the keys go to the comment, its card in view. */
let editNow = false;
/** The card put away to its line, by its question's id. */
let folded = 0;
/** The last answer you saw. */
let seen = 0;
/** What just ended, for its balloon: until when, once it was drawn (#313). */
let told: { id: number; until: number | null } | null = null;
const TOLD_MS = 12_000;
let wantKeys = false;
/** The message of yours being rewritten, by its id; `fixNow`, just opened: the keys go to it. */
let fixing: number | null = null;
let fixNow = false;
/** A new question stays at the top as its answer grows, until you scroll. */
let follow = false;

const last = (): JiraItem | null => items.at(-1) ?? null;
const open = (item: JiraItem): boolean => item.state === "reading" || item.state === "asking" || item.state === "changing";
const editKey = (item: JiraItem, at: number): string => `jira ${item.id} ${at}`;
const fixKey = (id: number): string => `jira fix ${id}`;

/** What Rust says of the conversation; how the question ended, when it just did. */
export function setJira(view: JiraItem[]): "done" | "failed" | null {
  const before = last();
  items = view;
  if (before?.state === "asking" && jiraAsking()?.id !== before.id) {
    before.changes.forEach((_, at) => dropField(editKey(before, at)));
    edits.clear();
    editing = false;
    error = null;
  }
  const now = last();
  if (fixing !== null && !items.some((item) => item.id === fixing)) stopFixing();
  if (told && now?.id !== told.id) told = null;
  if (!before || now?.id !== before.id || !open(before) || (now.state !== "done" && now.state !== "failed")) return null;
  told = { id: now.id, until: null };
  return now.state;
}

function stopFixing(): void {
  if (fixing !== null) dropField(fixKey(fixing));
  fixing = null;
}

/** Its changes wait for you. */
export const jiraAsking = (): JiraItem | null => (last()?.state === "asking" ? last() : null);
/** The same, its card not put away. */
export const jiraUp = (): JiraItem | null => (jiraAsking()?.id === folded ? null : jiraAsking());
/** A change that waits, or an answer not seen yet. */
export function jiraWaits(): JiraItem | null {
  const item = last();
  if (!item || item.state === "asking") return item;
  return (item.state === "done" || item.state === "failed") && item.id > seen ? item : null;
}

/** At work now: reading, or making the changes you allowed. */
export const jiraBusy = (): JiraItem | null => (last()?.state === "reading" || last()?.state === "changing" ? last() : null);

/** What its balloon says: for its seconds, and while the pointer is on it (`looking`). */
export function jiraSays(looking: boolean): JiraItem | null {
  const item = last();
  if (!told || !item || item.id <= seen || (told.until !== null && Date.now() >= told.until && !looking)) told = null;
  return told && item;
}

/** The balloon is drawn: how long it still has, and whether it is new to the eye. */
export function jiraTelling(): { left: number; fresh: boolean } {
  const fresh = told?.until === null;
  if (told && fresh) told.until = Date.now() + TOLD_MS;
  return { left: Math.max(0, (told?.until ?? 0) - Date.now()), fresh };
}

/** Put away, or told by the open island: its line stays until you see the answer. */
export function jiraTold(): void {
  told = null;
}

export function foldJira(): void {
  folded = jiraAsking()?.id ?? 0;
}

export function sawJira(): void {
  const item = last();
  // Not one still on its way: its answer is yet to be seen.
  if (item && !open(item)) seen = item.id;
}

/** Its section opened by your click: the keys go to the question. */
export function jiraOpened(): void {
  wantKeys = !editNow;
  // Else the section's button, which had them, takes them back.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  menu = false;
}

export const jiraCardId = (item: JiraItem): string => `jira ${item.id}`;
/** What its line says: the same, nothing to draw again. */
export const jiraKey = (item: JiraItem): string => `${jiraCardId(item)} ${item.state}`;

/** Its face among who answers in Agents' box: its name with the pointer on it, its section on a click. */
export function jiraPuck(go: () => void): HTMLButtonElement {
  const node = button("ask-puck ask-bot", "", go);
  node.dataset.who = "jira";
  node.append(face(20, jiraBusy() ? "thinks" : undefined));
  node.setAttribute("aria-label", t("tabs.jira"));
  return node;
}

/** A change that waits, or an answer that came, as a line: the pill's, the peek's and Home's. */
export function jiraLine(item: JiraItem): HTMLElement[] {
  const sign = el("span", "say-sign");
  sign.append(face(18));
  const words = el("span", "say-text");
  const asks = item.state === "asking";
  words.append(
    el("b", undefined, t(asks ? "jira.asks" : item.state === "failed" ? "jira.could" : "jira.answered")),
    el("small", undefined, asks ? item.changes.map(changeTitle).join(" · ") : item.ask),
  );
  return [sign, words];
}

/** A page of yours, in the browser. */
function link(url: string, text: string, className = "jira-link"): HTMLButtonElement {
  const node = button(className, text, () => void api.jiraOpen(url).catch(() => { /* Not a site of yours anymore: nothing opens. */ }));
  node.title = url;
  return node;
}

/** What it wrote: lines of text, its links only to your sites (Rust's check, again on the click). */
function lines(all: JiraLine[]): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (const line of all) {
    const node = el(line.item ? "li" : "p");
    for (const piece of line.pieces) {
      const made = piece.url ? link(piece.url, piece.text) : el(piece.code ? "code" : piece.strong ? "b" : "span", undefined, piece.text);
      if (piece.url && piece.strong) made.classList.add("jira-strong");
      node.append(made);
    }
    const list = out.at(-1);
    if (!line.item) out.push(node);
    else if (list instanceof HTMLUListElement) list.append(node);
    else {
      const made = el("ul");
      made.append(node);
      out.push(made);
    }
  }
  return out;
}

/** "✓", a ring that turns, or "✗", and what it is about. */
export function did(all: { text: string; ok: boolean | null }[]): HTMLElement[] {
  if (all.length === 0) return [];
  const list = el("div", "jira-did");
  for (const { text, ok } of all) {
    const row = el("span", ok === false ? "no" : undefined);
    row.append(ok === null ? el("i", "hist-spin") : el("i", undefined, ok ? "✓" : "✗"), el("span", undefined, text));
    list.append(row);
  }
  return [list];
}

/** One change, whole: which card, and what would go there. */
function changeNode(item: JiraItem, change: JiraChange, at: number, named: boolean, pages: boolean): HTMLElement {
  const node = el("div", "jira-change");
  const head = el("div", "jira-change-head");
  head.append(el("b", undefined, `${item.changes.length > 1 ? `${at + 1} · ` : ""}${changeTitle(change)}`));
  if (change.site) head.append(el("small", undefined, change.site));
  if (pages && change.url) head.append(link(change.url, "↗"));
  if (change.title && !named) head.append(el("span", undefined, change.title));
  node.append(head);
  for (const row of change.rows) {
    const line = el("div", "jira-row");
    if (row.name) line.append(el("small", undefined, fieldName(row.name)));
    if (row.before !== null) line.append(el("span", "jira-was", row.before || t("jira.empty")), el("i", undefined, "→"));
    line.append(el("span", "jira-will", row.after || t("jira.empty")));
    node.append(line);
  }
  if (change.text === null) return node;
  if (change.kind === "comment" && editing) {
    const text = textField(editKey(item, at), {
      placeholder: "",
      label: t("jira.comment"),
      max: MAX_COMMENT,
      value: edits.get(at) ?? change.text,
      onInput: () => undefined,
      onSubmit: () => undefined,
      onEscape: () => text.blur(),
    }, editNow && item.changes.findIndex((one) => one.kind === "comment") === at);
    if (text instanceof HTMLTextAreaElement) text.rows = Math.min(14, Math.max(3, text.value.split("\n").length + Math.floor(text.value.length / 80)));
    node.append(text);
  } else node.append(el("div", "jira-text", edits.get(at) ?? change.text));
  return node;
}

/** Your answer: the comments go as you left them. */
function answer(item: JiraItem, allow: boolean, actions: JiraActions): void {
  error = null;
  void api.jiraAnswer(item.id, allow, allow ? item.changes.map((_, at) => edits.get(at) ?? null) : []).catch(() => {
    // Late, its own view says so; else a comment it cannot take.
    if (jiraAsking()?.id !== item.id) return;
    error = "invalid";
    actions.redraw();
  });
}

/** The comments as you wrote them; one left empty is as it was. */
function keepEdits(item: JiraItem): void {
  item.changes.forEach((change, at) => {
    if (change.kind !== "comment") return;
    const text = fieldText(editKey(item, at)).trim();
    if (text && text !== change.text) edits.set(at, text);
    else edits.delete(at);
    dropField(editKey(item, at));
  });
  editing = false;
}

/** "Can I make these changes?": all of them at once; `fold`, on the closed island. */
export function jiraCard(item: JiraItem, actions: JiraActions, fold?: () => void): HTMLElement {
  const id = jiraCardId(item);
  // The look and the timing of an agent's permission: a click made for something else never allows it.
  const card = el("div", "card approval permission jira-card");
  card.setAttribute("role", "group");
  card.setAttribute("aria-label", t("jira.can", item.changes.length));
  notePresses(card, id);
  lightUp(card, id);
  const head = el("div", "card-head");
  head.append(face(20), el("span", "title", t("jira.can", item.changes.length)));
  if (fold) {
    const away = button("task-x", "–", fold);
    away.title = t("tasks.fold");
    away.setAttribute("aria-label", t("tasks.fold"));
    head.append(away);
  }
  // Folded while you wrote: what you wrote is what it shows, and what goes.
  if (fold && editing && !editNow) keepEdits(item);
  const long = fold !== undefined && tooLong(item.changes.map((change, at) => ({ ...change, text: edits.get(at) ?? change.text })));
  const urls = [...new Set(item.changes.flatMap((change) => change.url ?? []))];
  const changes = el("div", "jira-changes");
  item.changes.forEach((change, at) => changes.append(changeNode(item, change, at, item.changes[at - 1]?.title === change.title, urls.length > 1)));
  if (long) changes.classList.add("jira-changes--cut");
  card.append(head, changes, el("p", "jira-note", t("jira.asYou")));
  if (error && !fold) card.append(el("div", "ask-error", t("jira.err.comment")));
  const acts = el("div", "actions");
  const [page] = urls;
  if (page && urls.length === 1) acts.append(link(page, `${t("jira.openCard")} ↗`, "btn-neutral card-always"));
  acts.append(button("btn-neutral card-deny", t("jira.no"), settled(id, () => answer(item, false, actions))));
  if (long) acts.append(button("btn-neutral", `${t("jira.seeAll")} ›`, actions.go));
  else if (editing && !fold) {
    acts.append(button("btn-neutral", t("jira.edited"), () => {
      keepEdits(item);
      actions.redraw();
    }));
  } else {
    if (item.changes.some((change) => change.kind === "comment")) {
      acts.append(button("btn-neutral", t("jira.edit"), () => {
        editing = true;
        editNow = true;
        if (fold) actions.go();
        else actions.redraw();
      }));
    }
    acts.append(button("btn-allow", t("jira.allow"), settled(id, () => answer(item, true, actions))));
  }
  card.append(acts);
  return card;
}

const COPY = "M5.5 5.5V3.7a1.2 1.2 0 0 1 1.2-1.2h5.6a1.2 1.2 0 0 1 1.2 1.2v5.6a1.2 1.2 0 0 1-1.2 1.2h-1.8M3.7 5.5h5.6a1.2 1.2 0 0 1 1.2 1.2v5.6a1.2 1.2 0 0 1-1.2 1.2H3.7a1.2 1.2 0 0 1-1.2-1.2V6.7a1.2 1.2 0 0 1 1.2-1.2z";
const PENCIL = "M10.6 3.1l2.3 2.3M3 13l.6-2.9 7.3-7.3a1.1 1.1 0 0 1 1.6 0l.7.7a1.1 1.1 0 0 1 0 1.6l-7.3 7.3z";

/** A small icon under a message, in sight with the pointer on it. */
function tool(path: string, label: string, key: string, onClick: (node: HTMLButtonElement) => void): HTMLButtonElement {
  const node: HTMLButtonElement = keepFocus(button("jira-tool", "", () => onClick(node)), key);
  node.append(icon(path, "jira-tool-icon"));
  node.title = label;
  node.setAttribute("aria-label", label);
  return node;
}

function copyTool(key: string, text: () => string): HTMLButtonElement {
  return tool(COPY, t("req.review.copy"), key, (node) => {
    void copy(text()).then((went) => {
      const said = t(went ? "suggest.copied" : "suggest.copyFailed");
      node.textContent = went ? "✓" : "✗";
      node.title = said;
      node.setAttribute("aria-label", said);
      window.setTimeout(() => node.replaceWith(copyTool(key, text)), 1500);
    });
  });
}

/** What you asked; being rewritten, its field in its place. */
function yours(item: JiraItem, actions: JiraActions): HTMLElement {
  const now = last();
  const busy = sending || (now !== null && open(now));
  const tools = el("div", "jira-tools");
  if (fixing !== item.id) {
    tools.append(copyTool(`jira copy ${item.id}`, () => item.ask));
    // One at a time: another would drop what you are writing.
    if (!busy && fixing === null) {
      tools.append(tool(PENCIL, t("jira.edit"), `jira fix ${item.id}`, () => {
        fixing = item.id;
        fixNow = true;
        actions.redraw();
      }));
    }
    const node = el("div", "jira-mine");
    node.append(el("div", "hist-you jira-you", item.ask), tools);
    return node;
  }
  const away = (): void => {
    stopFixing();
    actions.redraw();
  };
  const go = (): void => void send(fieldText(fixKey(item.id)), actions, item.id);
  const text = textField(fixKey(item.id), {
    placeholder: "",
    label: t("jira.edit"),
    max: MAX_ASK,
    value: item.ask,
    onInput: () => undefined,
    onSubmit: go,
    onEscape: away,
    enterSends: true,
  }, fixNow);
  fixNow = false;
  // On its way: what you would add now would be lost.
  text.readOnly = sending;
  if (text instanceof HTMLTextAreaElement) text.rows = Math.min(10, Math.max(2, text.value.split("\n").length + Math.floor(text.value.length / 70)));
  const again = button("btn-allow", t("suggest.send"), go);
  again.disabled = busy;
  tools.append(button("btn-neutral", t("common.cancel"), away), again);
  const node = el("div", "jira-mine jira-mine--fix");
  node.append(text, tools);
  return node;
}

/** Its answer, copied: the balloon's. */
export function jiraCopy(item: JiraItem): HTMLButtonElement {
  return copyTool(`jira copy answer ${item.id}`, () => plain([...item.answer, ...item.after]));
}

/** The same question again. */
export const jiraRetry = (item: JiraItem, actions: JiraActions): void => void send(item.ask, actions);

/** A question, what it did for it and what it said. */
function itemNode(item: JiraItem, actions: JiraActions): HTMLElement {
  const node = el("div", "jira-item");
  const said = el("div", "jira-said");
  const steps = stepLines(item.steps);
  // Between two steps, and before the first: it thinks.
  if (item.state === "reading" && item.answer.length === 0 && steps.every((step) => step.ok !== null)) steps.push({ text: t("jira.thinking"), ok: null });
  said.append(...did(steps), ...lines(item.answer));
  if (item.state === "asking") said.append(jiraCard(item, actions));
  // Refused, they were never sent: nothing to say of each.
  else if (item.state === "changing" || item.state === "done" || item.state === "failed") said.append(...did(item.changes.map((change) => madeLine(change, item.state))));
  said.append(...lines(item.after));
  if (item.state === "refused") said.append(el("p", undefined, t(item.error === "late" ? "jira.late" : "jira.refused")));
  if (item.state === "stopped") said.append(el("p", "jira-note", t("jira.stopped")));
  if (item.state === "failed") {
    said.append(el("div", "ask-error", errorWords(item.error ?? "")));
    if (item === last() && item.changes.length === 0) said.append(keepFocus(button("btn-neutral jira-again", t("jira.again"), () => void send(item.ask, actions)), "jira again"));
  }
  if (!open(item) && item.answer.length + item.after.length > 0) {
    const tools = el("div", "jira-tools");
    tools.append(jiraCopy(item));
    said.append(tools);
  }
  const bot = el("div", "jira-bot");
  bot.append(face(24, item.state === "reading" || item.state === "changing" ? "thinks" : undefined), said);
  node.append(yours(item, actions), bot);
  return node;
}

/** Nothing asked yet: who it is, and what to ask. */
function hello(): HTMLElement {
  const node = el("div", "jira-hello");
  const words = el("p", "jira-hi");
  words.append(el("b", undefined, t("jira.hello")), el("span", undefined, t("jira.what")));
  const chips = el("div", "jira-chips");
  for (const example of ["jira.try.stuck", "jira.try.docs", "jira.try.move"] as const) {
    // Into the field, to be changed before it goes.
    chips.append(button("jira-chip", t(example), () => fillAsk(t(example))));
  }
  node.append(face(84), words, el("p", "jira-note", t("jira.how")), chips);
  return node;
}

let redraw = (): void => undefined;
function fillAsk(text: string): void {
  fillField(FIELD, text, text.length);
  redraw();
}

/** `insteadOf`: the question it rewrites, which Rust takes out of the conversation unless Jira changed since. */
async function send(text: string, actions: JiraActions, insteadOf: number | null = null): Promise<void> {
  const now = last();
  if (sending || !text.trim() || (now && open(now))) return;
  sending = true;
  error = null;
  menu = false;
  actions.redraw();
  try {
    await api.jiraAsk(text, model, nowHere().slice(0, 10), insteadOf);
    follow = true;
    if (insteadOf !== null) stopFixing();
    else if (fieldText(FIELD) === text) fillField(FIELD, "", 0);
  } catch (why) {
    error = String(why);
  }
  sending = false;
  actions.redraw();
}

/** Claude Code's models, without "as it comes": here that is the quick one. */
function modelPick(view: RequestsView | null, actions: JiraActions): { pick: HTMLElement; list: HTMLElement | null } {
  const models = (view?.agents.find((agent) => agent.id === "claude-code")?.models ?? []).filter((one) => one.id !== "");
  const quick = models.find((one) => one.id.includes("sonnet"));
  const chosen = models.find((one) => one.id === model) ?? quick;
  const pick = keepFocus(button(`ask-pick${models.length > 0 ? " ask-opt" : " ask-fixed"}${menu ? " on" : ""}`, "", () => {
    if (models.length === 0) return;
    menu = !menu;
    actions.redraw();
  }), "jira model");
  pick.append(el("b", undefined, chosen?.name || "Sonnet"));
  pick.setAttribute("aria-expanded", String(menu));
  pick.title = t("jira.model");
  if (!menu || models.length === 0) return { pick, list: null };
  const list = el("div", "ask-menu");
  list.append(el("div", "ask-menu-title", t("jira.model")));
  for (const one of models) {
    const on = one === chosen;
    const row = keepFocus(button(`ask-item ask-rich${on ? " on" : ""}`, "", () => {
      model = one.id;
      menu = false;
      wantKeys = true;
      actions.redraw();
    }), `jira model ${one.id}`);
    const text = el("span", "ask-rich-text");
    text.append(el("b", undefined, one.name), el("small", undefined, one.about));
    row.append(text, el("span", "ask-check", on ? "✓" : ""));
    row.setAttribute("aria-pressed", String(on));
    list.append(row);
  }
  return { pick, list };
}

/** Where you ask: ↵ sends, ■ stops it while it reads. */
function composer(view: RequestsView | null, actions: JiraActions): HTMLElement {
  const node = el("div", "jira-compose");
  const now = last();
  const go = (): void => void send(fieldText(FIELD), actions);
  const text = textField(FIELD, {
    placeholder: t("jira.placeholder"),
    label: t("jira.placeholder"),
    max: MAX_ASK,
    onInput: () => undefined,
    onSubmit: go,
    onEscape: () => text.blur(),
    enterSends: true,
  }, wantKeys);
  wantKeys = false;
  if (text instanceof HTMLTextAreaElement) text.rows = 2;
  const { pick, list } = modelPick(view, actions);
  const reading = now?.state === "reading";
  const act = keepFocus(button("ask-send", reading ? "■" : "↑", () => (reading ? void api.jiraStop(now.id) : go())), "jira send");
  act.title = t(reading ? "jira.stop" : "ask.send");
  act.setAttribute("aria-label", act.title);
  act.disabled = sending || (now !== null && open(now) && !reading);
  const row = el("div", "jira-compose-row");
  row.append(el("span", "ask-hint", now?.state === "asking" ? t("jira.first") : t("jira.hint")), pick, act);
  const box = el("div", "jira-field");
  box.append(text, row);
  if (list) node.append(list);
  if (error && now?.state !== "asking") node.append(el("div", "ask-error", errorWords(error)));
  node.append(box);
  return node;
}

/** The section: its name, the conversation, and where you ask. */
export function jiraItems(view: RequestsView | null, actions: JiraActions): HTMLElement[] {
  redraw = actions.redraw;
  const head = el("div", "jira-head");
  const words = el("div");
  words.append(el("h2", undefined, t("tabs.jira")), el("p", undefined, t("side.about.jira")));
  const now = last();
  const lock = el("span", "jira-lock", `🔒 ${t("jira.lock")}`);
  lock.title = t("jira.lockAbout");
  head.append(face(34, now?.state === "reading" ? "thinks" : undefined), words, lock);
  if (now && !open(now)) {
    const fresh = keepFocus(button("btn-neutral jira-new", "+", () => {
      error = null;
      wantKeys = true;
      void api.jiraClear();
    }), "jira new");
    fresh.title = t("jira.new");
    fresh.setAttribute("aria-label", t("jira.new"));
    head.append(fresh);
  }
  const thread = el("div", "jira-thread");
  thread.setAttribute("role", "log");
  thread.append(...(items.length > 0 ? items.map((item) => itemNode(item, actions)) : [hello()]));
  return [head, thread, composer(view, actions)];
}

/** Called once the open island drew it: a new question at the top, its answer under it. */
export function jiraDrawn(main: Element | null): void {
  if (editNow) {
    editNow = false;
    main?.querySelector(".jira-card")?.scrollIntoView({ block: "nearest" });
    return;
  }
  const item = main?.querySelector(".jira-item:last-child");
  if (!follow || !item) return;
  item.scrollIntoView({ block: "start" });
  const now = last();
  follow = now !== null && open(now);
  // Yours from your first scroll on.
  main?.addEventListener("wheel", () => { follow = false; }, { once: true, passive: true });
}
