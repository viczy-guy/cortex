/**
 * Tasks (#307): the field that reads a sentence, the list, the agenda, and a
 * task open in place. View helpers only: what a sentence means, when a task
 * is told and what a click does to it are Rust's.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, MEETING_LEADS, type Task, type TaskLink, type TaskWhen } from "../../shared/ipc";
import { focusOnDraw, keepFocus } from "../history/history";
import { dropField, fieldText, fillField, textField } from "../notices/field";
import { changeTasks, nowHere, plain, type SeenTask, taskOf, tasksFailed, tasksNow } from "./store";
import { columns, FIRST_HOUR, hourAt, LAST_HOUR } from "./when";
import { dayWords, leadWords, metaWords, TONE, weekday } from "./words";

export interface TaskActions {
  redraw: () => void;
  /** A word at the section's foot, with Undo when there is a way back. */
  toast: (text: string, back?: () => void) => void;
  /** Lights a task's row, in sight. */
  light: (id: string) => void;
  lit: (id: string) => boolean;
  /** Opens what a task is tied to. */
  follow: (link: TaskLink) => void;
  /** What is in sight to tie one to. */
  links: () => TaskLink[];
  /** Before a line goes: once it did, the keys go on to the next one. */
  onward: () => () => void;
}

const PRIORITIES = ["normal", "important", "urgent"] as const;
const REPEATS = [null, "daily", "weekdays", "weekly"] as const;
const GROUPS: readonly TaskWhen[] = ["late", "today", "tomorrow", "soon", "none", "done"];
/** The done ones drawn at once; the rest, on a click. */
const DONE_SHOWN = 5;
/** What is written goes to the file this long after the last key. */
const SAVE_MS = 800;
const NEW = "task new";

let layout: "list" | "agenda" = "list";
/** The agenda's day, counted from today. */
let dayAt = 0;
/** The task open, by its id, and what of it is. */
let open: string | null = null;
let more = false;
let linking = false;
let allDone = false;
/** The agenda's empty hour clicked: the field writes there. */
let slot: { day: string; time: string } | null = null;
/** Written in the open task, not saved yet. */
let typed: { title?: string; note?: string } = {};
let saving: number | undefined;

const FIELDS = ["name", "note", "step", "when"] as const;
const field = (id: string, name: (typeof FIELDS)[number]): string => `task ${name} ${id}`;

/** The last save, while it is on its way. */
let flying: Promise<boolean> | null = null;

/** Saves the open task with what is written in it, over what it is by then; `false` when it could not: what was written stays. */
async function save(changes?: (task: Task) => Partial<Task>): Promise<boolean> {
  window.clearTimeout(saving);
  const id = open;
  const task = id === null ? undefined : taskOf(id);
  const words = typed;
  typed = {};
  if (!task || (!changes && Object.keys(words).length === 0)) return flying ?? true;
  // A name wiped out stays what it was.
  const { title, ...rest } = words;
  const going: Promise<boolean> = changeTasks(() => {
    const now = plain(taskOf(task.id) ?? task);
    return { do: "edit", task: { ...now, ...rest, ...(title?.trim() ? { title } : {}), ...changes?.(now) } };
  }).then((kept) => {
    if (!kept && open === id) typed = { ...words, ...typed };
    if (flying === going) flying = null;
    return kept !== null;
  });
  flying = going;
  return going;
}

/** The task at `id` open, or none; one not saved stays open, with why. */
function turnTo(id: string | null, actions: TaskActions): void {
  const turn = (): void => {
    if (open !== null) for (const name of FIELDS) dropField(field(open, name));
    open = id;
    more = false;
    linking = false;
  };
  if (!flying && Object.keys(typed).length === 0) turn();
  else void save().then((kept) => {
    // Gone meanwhile: nothing to keep it for.
    if (kept || (open !== null && !taskOf(open))) turn();
    actions.redraw();
  });
}

/** The island closed: an hour picked in the agenda was for that look. */
export function tasksClosed(): void {
  slot = null;
  dayAt = 0;
  allDone = false;
}

/** Esc: the open task closes; `false` when none is. */
export function closeTask(actions: TaskActions): boolean {
  if (open === null) return false;
  focusOnDraw(`task ${open}`);
  turnTo(null, actions);
  actions.redraw();
  return true;
}

/** From the reminder, Home or a line: the list, with that task open and lit. */
export function openTask(id: string, actions: TaskActions): void {
  layout = "list";
  if (open !== id) turnTo(id, actions);
  actions.light(id);
}

/** Done, or to do again, with the way back. */
export async function setDone(task: SeenTask, done: boolean, actions: TaskActions): Promise<void> {
  if (open === task.id) await save();
  const before = plain(taskOf(task.id) ?? task);
  const onward = actions.onward();
  const view = await changeTasks({ do: "done", id: task.id, done });
  if (view && done) {
    const next = view.tasks.find((one) => one.id === task.id);
    const again = next && !next.done && next.day ? ` · ${t("tasks.next", dayWords(next.day, nowHere()))}` : "";
    if (!again && open === task.id) turnTo(null, actions);
    actions.toast(`${t("needs.doneSay", task.title)}${again}`, restore(before, actions));
  } else actions.redraw();
  onward();
}

const restore = (task: Task, actions: TaskActions) => (): void => {
  void changeTasks({ do: "restore", task }).then(actions.redraw);
};

/** Put off to tomorrow, with the way back. */
export async function toTomorrow(task: SeenTask, actions: TaskActions): Promise<void> {
  const before = plain(task);
  if (await changeTasks({ do: "tomorrow", id: task.id })) actions.toast(t("tasks.toTomorrowSay", task.title), restore(before, actions));
  else actions.redraw();
}

async function remove(task: SeenTask, actions: TaskActions): Promise<void> {
  if (!(await save())) {
    actions.redraw();
    return;
  }
  const before = plain(taskOf(task.id) ?? task);
  turnTo(null, actions);
  if (await changeTasks({ do: "delete", id: task.id })) actions.toast(t("tasks.deletedSay", task.title), restore(before, actions));
  else actions.redraw();
}

/** The sentence written becomes a task, lit where it went. */
async function add(text: string, actions: TaskActions): Promise<void> {
  if (!text.trim()) return;
  const view = await changeTasks(slot ? { do: "add_at", text, ...slot } : { do: "add", text });
  if (!view?.added) {
    actions.redraw();
    return;
  }
  const { id, moved } = view.added;
  slot = null;
  fillField(NEW, "", 0);
  const task = taskOf(id);
  // In the agenda, its day comes in sight.
  const at = view.agenda.findIndex((day) => day.ids.includes(id));
  if (layout === "agenda" && at >= 0) dayAt = at;
  actions.light(id);
  if (moved && task?.time) actions.toast(t("tasks.moved", task.time));
  else actions.redraw();
}

/** Why the last change did not go: under the field, and where the open task was being changed. */
const failure = (): HTMLElement[] => {
  const why = tasksFailed();
  return why ? [el("p", "box-error task-error", why)] : [];
};

/** The section: its head, the field, and the list or the agenda. */
export function taskItems(actions: TaskActions): HTMLElement[] {
  const words = el("div");
  words.append(el("h2", undefined, t("tabs.tasks")), el("p", undefined, t(layout === "list" ? "tasks.aboutList" : "tasks.aboutAgenda")));
  const head = el("div", "main-head");
  const file = button("btn-text task-file", t("tasks.file"), () => void api.tasksShowFile().catch(() => { /* No file yet, or no file manager. */ }));
  head.append(words, file);
  const line = el("div", "task-new");
  const write = textField(NEW, {
    placeholder: slot ? t("tasks.newAt", slot.time) : t("tasks.new"),
    label: t("tasks.newLabel"),
    max: 500,
    line: true,
    onInput: () => undefined,
    onSubmit: () => void add(write.value, actions),
    onEscape: () => {
      slot = null;
      fillField(NEW, "", 0);
      write.blur();
      actions.redraw();
    },
  });
  line.append(write);
  if (slot) {
    const at = button("task-chip", `${dayWords(slot.day, nowHere())} · ${slot.time} ×`, () => {
      slot = null;
      actions.redraw();
    });
    at.setAttribute("aria-label", t("tasks.slotOff"));
    line.append(at);
  }
  line.append(pills(t("tasks.layout"), "layout", [["list", t("tasks.list")], ["agenda", t("tasks.agenda")]], layout, (one) => {
    layout = one;
    actions.redraw();
  }));
  return [head, line, ...failure(), ...(layout === "list" ? list(actions) : agenda(actions))];
}

function list(actions: TaskActions): HTMLElement[] {
  const { tasks } = tasksNow();
  if (tasks.length === 0) {
    const none = el("div", "task-none");
    none.append(el("b", undefined, t("tasks.none")), ...([1, 2, 3] as const).map((n) => el("p", undefined, t(`tasks.example${n}`))));
    return [none];
  }
  return GROUPS.flatMap((when) => {
    const group = tasks.filter((task) => task.when === when);
    if (group.length === 0) return [];
    const shown = when === "done" && !allDone ? group.slice(0, DONE_SHOWN) : group;
    const rows = el("div", "task-rows");
    for (const task of shown) rows.append(...taskRow(task, actions));
    if (shown.length < group.length) {
      rows.append(button("btn-text", t("home.more", group.length - shown.length), () => {
        allDone = true;
        actions.redraw();
      }));
    }
    return [el("div", `main-title${when === "late" ? " main-title--late" : ""}`, `${t(`tasks.group.${when}`)} · ${group.length}`), rows];
  });
}

function circle(className: string, done: boolean, label: string, act: () => void, key: string): HTMLElement {
  const node = keepFocus(button(`task-circle ${className}`, done ? "✓" : "", act), key);
  node.setAttribute("role", "checkbox");
  node.setAttribute("aria-checked", String(done));
  node.setAttribute("aria-label", label);
  return node;
}

/** A task's line: a click opens what it holds under it, and the next one closes it. `go`, where its click leads, when not to itself. */
export function taskRow(task: SeenTask, actions: TaskActions, go?: () => void): HTMLElement[] {
  const shown = !go && open === task.id && !task.done;
  const row = el("div", `task tone-${TONE[task.priority]}${task.done ? " task--done" : ""}${shown ? " task--open" : ""}${actions.lit(task.id) ? " lit" : ""}`);
  row.append(circle("", task.done !== null, t("tasks.check", task.title), () => void setDone(task, task.done === null, actions), `task check ${task.id}`));
  const turn = (): void => {
    if (task.done) return;
    turnTo(shown ? null : task.id, actions);
    actions.redraw();
  };
  const body = keepFocus(button("task-go", "", go ?? turn), `task ${task.id}`);
  body.append(el("b", undefined, task.title));
  row.append(body);
  // The line's own click, said: the keys have the line.
  const fold = button("task-x task-fold", shown ? "▴" : "▾", turn);
  fold.title = t(shown ? "tasks.close" : "tasks.open");
  fold.tabIndex = -1;
  fold.setAttribute("aria-hidden", "true");
  if (!go && !task.done) body.setAttribute("aria-expanded", String(shown));
  if (shown) {
    row.append(fold);
    return [row, sheet(task, actions)];
  }
  body.append(el("small", task.when === "late" ? "late" : undefined, metaWords(task, nowHere())));
  if (task.done) return [row];
  if (task.priority !== "normal") row.append(el("span", "task-tag", t(`tasks.priority.${task.priority}`)));
  const link = task.links[0];
  if (!go && task.when !== "tomorrow") {
    const later = button("task-later", t("tasks.toTomorrow"), () => void toTomorrow(task, actions));
    later.setAttribute("aria-label", `${t("tasks.toTomorrow")} · ${task.title}`);
    row.append(later);
  }
  // Its number alone: the line is the task's.
  if (link && !go) row.append(chip(link, actions, link.label.split(" ")[0]));
  if (!go) row.append(fold);
  return [row];
}

const linkWords = ({ kind, label }: TaskLink, shown = label): string => `${t(`tasks.link.${kind}`)} ${shown}`;
const chip = (link: TaskLink, actions: TaskActions, shown?: string): HTMLElement => {
  const node = button("task-chip task-link", `${linkWords(link, shown)} ›`, () => actions.follow(link));
  node.title = link.label;
  return node;
};

/** What you write is kept a moment after you stop; only a failure is drawn. */
const written = (change: typeof typed, actions: TaskActions): void => {
  typed = { ...typed, ...change };
  window.clearTimeout(saving);
  saving = window.setTimeout(() => void save().then((kept) => !kept && actions.redraw()), SAVE_MS);
};

function named(task: SeenTask, actions: TaskActions): HTMLElement {
  const node = textField(field(task.id, "name"), {
    placeholder: "",
    label: t("tasks.name"),
    max: 200,
    line: true,
    value: task.title,
    onInput: () => written({ title: node.value }, actions),
    onSubmit: () => {
      node.blur();
      void save();
    },
    onEscape: () => node.blur(),
  });
  node.classList.add("task-name");
  return node;
}

/** The open task: what it is, its steps, what it is tied to, and when. */
function sheet(task: SeenTask, actions: TaskActions): HTMLElement {
  const node = el("div", `task-sheet tone-${TONE[task.priority]}`);
  node.dataset.task = task.id;
  const note = textField(field(task.id, "note"), {
    placeholder: t("tasks.notePlace"),
    label: t("tasks.note"),
    max: 4000,
    value: task.note,
    onInput: () => written({ note: note.value }, actions),
    onSubmit: () => void save().then(actions.redraw),
    onEscape: () => note.blur(),
  });
  if (note instanceof HTMLTextAreaElement) note.rows = Math.min(Math.max(note.value.split("\n").length + 1, 2), 8);
  node.append(named(task, actions), note, el("div", "main-title", task.steps.length > 0 ? `${t("tasks.steps")} · ${task.steps.filter((s) => s.done).length}/${task.steps.length}` : t("tasks.steps")));
  const change = (changes: (now: Task) => Partial<Task>): void => void save(changes).then(actions.redraw);
  task.steps.forEach((step, i) => {
    const line = el("div", `task-step${step.done ? " task--done" : ""}`);
    const off = button("task-x", "×", () => change((now) => ({ steps: now.steps.filter((_, at) => at !== i) })));
    off.setAttribute("aria-label", t("tasks.stepOff", step.text));
    line.append(
      circle("task-circle--small", step.done, t("tasks.check", step.text), () => change((now) => ({ steps: now.steps.map((s, at) => (at === i ? { ...s, done: !step.done } : s)) })), `task step ${task.id} ${i}`),
      el("span", undefined, step.text),
      off,
    );
    node.append(line);
  });
  const step = textField(field(task.id, "step"), {
    placeholder: t("tasks.stepNew"),
    label: t("tasks.stepNew"),
    max: 200,
    line: true,
    onInput: () => undefined,
    onSubmit: () => {
      const text = step.value.trim();
      if (!text) return;
      fillField(field(task.id, "step"), "", 0);
      change((now) => ({ steps: [...now.steps, { text, done: false }] }));
    },
    onEscape: () => step.blur(),
  });
  step.classList.add("task-bare");
  node.append(step, el("div", "main-title", t("tasks.tied")), tied(task, actions, change), el("div", "main-title", t("tasks.whenTitle")), ...timing(task, actions, change), ...failure());
  const foot = el("div", "task-foot");
  const meta = button("btn-text", more ? t("tasks.less") : t("tasks.change"), () => {
    more = !more;
    actions.redraw();
  });
  meta.setAttribute("aria-expanded", String(more));
  foot.append(button("btn-text task-delete", t("tasks.delete"), () => void remove(task, actions)), el("span", undefined, metaWords({ ...task, steps: [], note: "" }, nowHere())), meta);
  node.append(foot);
  return node;
}

function tied(task: SeenTask, actions: TaskActions, change: (changes: (now: Task) => Partial<Task>) => void): HTMLElement {
  const node = el("div", "task-ties");
  for (const link of task.links) {
    const one = el("span", "task-tie");
    const off = button("task-x", "×", () => change((now) => ({ links: now.links.filter((l) => l.kind !== link.kind || l.to !== link.to) })));
    off.setAttribute("aria-label", t("tasks.tieOff", linkWords(link)));
    one.append(chip(link, actions), off);
    node.append(one);
  }
  const free = actions.links().filter((link) => !task.links.some((l) => l.kind === link.kind && l.to === link.to));
  if (task.links.length < 5) {
    const tie = keepFocus(button("task-chip", linking ? t("tasks.tieClose") : t("tasks.tie"), () => {
      linking = !linking;
      actions.redraw();
    }), "task tie");
    tie.setAttribute("aria-expanded", String(linking));
    node.append(tie);
  }
  if (linking) {
    const menu = el("div", "task-menu");
    for (const link of free) {
      menu.append(button("task-chip", linkWords(link), () => {
        linking = false;
        change((now) => ({ links: [...now.links, link] }));
      }));
    }
    if (free.length === 0) menu.append(el("p", "tab-none", t("tasks.tieNone")));
    node.append(menu);
  }
  return node;
}

/** One of a few, beside its name. */
function choice<T extends string | number | null>(name: string, key: string, options: readonly (readonly [T, string])[], on: T | undefined, pick: (value: T) => void): HTMLElement {
  const node = el("div", "task-choice");
  node.append(el("span", undefined, name), pills(name, key, options, on, pick));
  return node;
}

function pills<T extends string | number | null>(name: string, key: string, options: readonly (readonly [T, string])[], on: T | undefined, pick: (value: T) => void): HTMLElement {
  const node = el("div", "convs-views");
  node.setAttribute("role", "group");
  node.setAttribute("aria-label", name);
  for (const [value, label] of options) {
    const one = keepFocus(button(`convs-view${value === on ? " on" : ""}`, label, () => pick(value)), `task ${key} ${value}`);
    one.setAttribute("aria-pressed", String(value === on));
    node.append(one);
  }
  return node;
}

/** The urgency and the warning, in sight; the day, the hour and the repeat on a click. */
function timing(task: SeenTask, actions: TaskActions, change: (changes: (now: Task) => Partial<Task>) => void): HTMLElement[] {
  const urgency = choice(t("tasks.urgency"), "urgency", PRIORITIES.map((p) => [p, t(`tasks.priority.${p}`)] as const), task.priority, (priority) => change(() => ({ priority })));
  urgency.append(el("small", undefined, t(`tasks.does.${task.priority}`)));
  const leads = [...new Set([...MEETING_LEADS, task.lead])].sort((a, b) => a - b);
  const items = [urgency];
  if (task.time) items.push(choice(t("tasks.tell"), "lead", leads.map((lead) => [lead, leadWords(lead)] as const), task.lead, (lead) => change(() => ({ lead }))));
  if (!more) return items;
  const now = nowHere();
  items.push(choice(t("tasks.day"), "day", tasksNow().agenda.map(({ day }, i) => [day, i < 2 ? dayWords(day, now) : weekday(day)] as const), task.day ?? undefined, (day) => change(() => ({ day }))));
  const other = el("div", "task-choice");
  const write = textField(field(task.id, "when"), {
    placeholder: t("tasks.otherPlace"),
    label: t("tasks.other"),
    max: 100,
    line: true,
    onInput: () => undefined,
    onSubmit: () => {
      const text = write.value.trim();
      if (!text) return;
      void save().then((kept) => (kept ? changeTasks({ do: "when", id: task.id, text }) : null)).then((view) => {
        if (view) fillField(field(task.id, "when"), "", 0);
        actions.redraw();
      });
    },
    onEscape: () => write.blur(),
  });
  other.append(el("span", undefined, t("tasks.other")), write);
  items.push(other);
  items.push(choice(t("tasks.repeats"), "repeat", REPEATS.map((repeat) => [repeat, repeat ? t(`tasks.repeat.${repeat}`) : t("tasks.repeat.no")] as const), task.repeat, (repeat) => change(() => ({ repeat }))));
  return items;
}

/** Seven days, then the hours of the one picked; an empty one is where the next task goes. */
function agenda(actions: TaskActions): HTMLElement[] {
  const view = tasksNow();
  const now = nowHere();
  const planned = view.agenda[dayAt] ?? view.agenda[0];
  if (!planned) return [];
  const byId = new Map(view.tasks.map((task) => [task.id, task]));
  const on = (ids: string[]): SeenTask[] => ids.flatMap((id) => byId.get(id) ?? []);
  const days = el("div", "task-days");
  days.setAttribute("role", "group");
  days.setAttribute("aria-label", t("tasks.day"));
  view.agenda.forEach(({ day, ids }, i) => {
    const pick = keepFocus(button(`task-day${day === planned.day ? " on" : ""}`, "", () => {
      dayAt = i;
      slot = null;
      actions.redraw();
    }), `task agenda ${i}`);
    const dots = el("span", "task-dots");
    for (const task of on(ids).slice(0, 4)) dots.append(el("i", `tone-${TONE[task.priority]}`));
    pick.setAttribute("aria-pressed", String(day === planned.day));
    pick.setAttribute("aria-label", `${dayWords(day, now)} · ${t("tasks.count", ids.length)}`);
    pick.append(el("small", undefined, i === 0 ? t("tasks.today") : weekday(day)), el("b", undefined, String(Number(day.slice(8)))), dots);
    days.append(pick);
  });

  const hours = el("div", "task-hours");
  const count = LAST_HOUR + 1 - FIRST_HOUR;
  hours.style.setProperty("--hours", String(count));
  for (let hour = FIRST_HOUR; hour <= LAST_HOUR; hour += 1) {
    const time = `${String(hour).padStart(2, "0")}:00`;
    const free = button(`task-hour${slot?.time === time && slot.day === planned.day ? " on" : ""}`, time, () => {
      slot = { day: planned.day, time };
      // The keys go to the field, with what is in it.
      fillField(NEW, fieldText(NEW), fieldText(NEW).length);
      actions.redraw();
    });
    free.dataset.add = t("tasks.addHere");
    free.setAttribute("aria-label", t("tasks.addAt", time));
    hours.append(free);
  }
  const here = on(planned.ids);
  const timed = here.flatMap((task) => (task.time ? [{ task, time: task.time }] : [])).sort((a, b) => a.time.localeCompare(b.time));
  const at = columns(timed.map(({ time }) => time), 1);
  timed.forEach(({ task, time }, i) => {
    const block = keepFocus(button(`task-block tone-${TONE[task.priority]}${open === task.id ? " on" : ""}${actions.lit(task.id) ? " lit" : ""}`, "", () => {
      turnTo(open === task.id ? null : task.id, actions);
      actions.redraw();
    }), `task block ${task.id}`);
    const { at: column, of } = at[i] ?? { at: 0, of: 1 };
    block.style.setProperty("--top", String(hourAt(time)));
    block.style.setProperty("--column", String(column));
    block.style.setProperty("--of", String(of));
    block.append(el("b", undefined, task.title), el("small", undefined, [time, task.lead > 0 ? leadWords(task.lead) : "", task.repeat ? t(`tasks.repeat.${task.repeat}`) : ""].filter(Boolean).join(" · ")));
    hours.append(block);
  });
  if (dayAt === 0 && Number(now.slice(11, 13)) >= FIRST_HOUR && Number(now.slice(11, 13)) <= LAST_HOUR) {
    const line = el("div", "task-now");
    line.title = t("tasks.now");
    line.style.setProperty("--top", String(hourAt(now.slice(11))));
    hours.append(line);
  }
  const chosen = timed.find(({ task }) => task.id === open)?.task;
  const loose = here.filter((task) => !task.time);
  const rows = el("div", "task-rows");
  for (const task of loose) rows.append(...taskRow(task, actions));
  return [days, hours, ...(chosen ? [sheet(chosen, actions)] : []), ...(loose.length > 0 ? [el("div", "main-title", `${t("tasks.noHour")} · ${loose.length}`), rows] : [])];
}
