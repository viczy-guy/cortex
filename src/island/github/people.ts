/**
 * "Who notifies you" (#308): for each person and robot, whether their pull
 * requests tell you, only stand in the list, or hide; a search among them,
 * then on GitHub, in the repositories in sight; and the same choice from a
 * pull request's own "⋯". Kept and applied in Rust (`cortex_core::people`).
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type GithubSummary, type People, type Person, type PullRequest, type Tell } from "../../shared/ipc";
import { fold } from "../../shared/ui/kit";
import { focusOnDraw, keepFocus } from "../history/history";
import { dropField, fieldText, fillField, textField } from "../notices/field";
import { face } from "./faces";
import { found, knownNow, whoKey } from "./who";

const SEARCH = "who notifies";
const MAX_QUERY = 60;
/** A stop in the typing, before GitHub is asked. */
const TYPED_MS = 400;

const TELLS: Tell[] = ["notify", "list", "hide"];

let open = false;
/** The pull request whose "⋯" is open. */
let menu: string | null = null;
/** What failed last: a choice not kept. */
let failed: string | null = null;
/** What GitHub found for the words in the field; `null` people, still looking. */
interface Search {
  people: { login: string; name?: string }[] | null;
  failed: string | null;
}
let onGithub: Search | null = null;
let typed: number | undefined;

const redrawAfter = (call: Promise<void>, redraw: () => void): void => {
  failed = null;
  call.catch((error: unknown) => {
    failed = fromRust(String(error));
  }).finally(redraw);
};

/** One choice of a few, the one that holds pressed. */
function choices(name: string, key: string, tells: Tell[], on: Tell | null, pick: (tell: Tell) => void): HTMLElement {
  const node = el("div", "convs-views who-tells");
  node.setAttribute("role", "group");
  node.setAttribute("aria-label", name);
  for (const tell of tells) {
    const one = keepFocus(button(`convs-view${tell === on ? " on" : ""}`, t(`who.${tell}`), () => pick(tell)), `who ${key} ${tell}`);
    one.setAttribute("aria-pressed", String(tell === on));
    node.append(one);
  }
  return node;
}

const choose = (person: Person, redraw: () => void): void => redrawAfter(api.githubTell(person), redraw);

function row(sign: HTMLElement, name: string, why: string, tells: HTMLElement): HTMLElement {
  const node = el("div", "who-row");
  const words = el("span", "who-words");
  words.append(el("b", undefined, name), el("small", undefined, why));
  node.append(sign, words, tells);
  return node;
}

function personRow(who: { login: string; name?: string; bot: boolean }, why: string, on: Tell | null, redraw: () => void): HTMLElement {
  const name = who.name ?? who.login;
  const sign = face(who.bot ? `${who.login}[bot]` : who.login, "box-face", name);
  const pick = (tell: Tell): void => choose({ login: who.login, name: who.name, bot: who.bot, tell }, redraw);
  return row(sign, name, why ? `@${who.login} · ${why}` : `@${who.login}`, choices(name, whoKey(who), TELLS, on, pick));
}

/** The button at the top of PRs. */
export function whoButton(redraw: () => void): HTMLElement {
  const node = keepFocus(button("btn-neutral who-open", t("who.title"), () => {
    open = !open;
    if (!open) closed();
    redraw();
  }), "who open");
  node.setAttribute("aria-expanded", String(open));
  return node;
}

function closed(): void {
  open = false;
  failed = null;
  onGithub = null;
  window.clearTimeout(typed);
  dropField(SEARCH);
}

/** Asks GitHub once the typing stops; an answer to older words is let go. */
function look(query: string, redraw: () => void): void {
  window.clearTimeout(typed);
  onGithub = null;
  if (query.replace(/^@/, "").length < 2) return;
  const now: Search = { people: null, failed: null };
  onGithub = now;
  typed = window.setTimeout(() => {
    api.githubFindPeople(query).then((people) => {
      now.people = people;
    }, (error: unknown) => {
      now.failed = fromRust(String(error));
    }).finally(() => {
      if (onGithub === now) redraw();
    });
  }, TYPED_MS);
}

/** The panel, while open. */
export function whoPanel(summaries: GithubSummary[], people: People, redraw: () => void): HTMLElement[] {
  if (!open) return [];
  const box = el("section", "who");
  box.setAttribute("aria-label", t("who.title"));
  const head = el("div", "belt-head");
  const close = keepFocus(button("belt-x", "×", () => {
    if (document.activeElement === close) focusOnDraw("who open");
    closed();
    redraw();
  }), "who close");
  close.className = "belt-x";
  close.setAttribute("aria-label", `${t("common.close")} · ${t("who.title")}`);
  head.append(el("b", undefined, t("who.title")), el("span", "belt-when"), close);
  const query = fieldText(SEARCH).trim();
  const field = textField(SEARCH, {
    placeholder: t("who.search"),
    label: t("who.searchLabel"),
    max: MAX_QUERY,
    line: true,
    onInput: () => {
      look(fieldText(SEARCH).trim(), redraw);
      redraw();
    },
    onSubmit: () => undefined,
    onEscape: () => {
      if (fieldText(SEARCH)) {
        // Emptied, the keys still in it.
        fillField(SEARCH, "", 0);
        look("", redraw);
      } else {
        closed();
        focusOnDraw("who open");
      }
      redraw();
    },
  });
  box.append(head, field, ...(failed ? [el("p", "box-error", t("who.failed", failed))] : []));
  const all = knownNow(summaries, people);
  const why = (who: (typeof all)[number]): string => (who.asks > 0 ? t("who.asks", who.asks) : who.chosen ? t("who.chosen") : "");
  const group = (name: string, rows: HTMLElement[]): HTMLElement[] => (rows.length > 0 ? [el("div", "main-title", `${name} · ${rows.length}`), ...rows] : []);
  const draw = (list: typeof all): HTMLElement[] => list.map((who) => personRow(who, why(who), who.tell, redraw));
  if (query) {
    const mine = all.filter((who) => found(who, query, fold));
    const more = (onGithub?.people ?? []).filter((person) => !all.some((who) => whoKey(who) === whoKey({ ...person, bot: false })));
    box.append(...group(t("who.yours"), draw(mine)), ...group(t("who.onGithub"), more.map((person) => personRow({ ...person, bot: false }, "", null, redraw))));
    const say = onGithub?.failed ? t("who.findFailed", onGithub.failed) : onGithub && !onGithub.people ? t("who.finding") : mine.length + more.length === 0 ? t("who.none", query) : "";
    if (say) box.append(el("p", "belt-note", say));
    return [box];
  }
  const fresh = (bots: boolean, tells: Tell[], on: Tell, name: string, what: string): HTMLElement =>
    row(el("span", "box-face face-initial", "+"), name, what, choices(name, bots ? "new bots" : "new people", tells, on, (tell) => redrawAfter(api.githubTellNew(bots, tell), redraw)));
  box.append(
    el("div", "main-title", t("who.fresh")),
    fresh(false, ["notify", "list"], people.new_people, t("who.newPeople"), t(people.new_people === "notify" ? "who.newPeopleAll" : "who.newPeopleOnly")),
    fresh(true, TELLS, people.new_bots, t("who.newBots"), t("who.newBotsSay")),
    ...group(t("who.people"), draw(all.filter((who) => !who.bot))),
    ...group(t("who.bots"), draw(all.filter((who) => who.bot))),
    el("p", "belt-note", t("who.mentions")),
  );
  return [box];
}

/** A pull request's "⋯": under its buttons, whether whoever opened it tells you, and `more`. */
export function whoMenu(pull: PullRequest, name: string, more: HTMLElement[], redraw: () => void): { button: HTMLElement; panel: HTMLElement | null } | null {
  const login = pull.author;
  if (!login) return null;
  const who = pull.author_name ?? login;
  const on = menu === pull.url;
  const dots = keepFocus(button("btn-neutral", "⋯", () => {
    menu = on ? null : pull.url;
    failed = null;
    redraw();
  }), `who menu ${pull.url}`);
  dots.title = t("who.more");
  dots.setAttribute("aria-label", `${t("who.more")} · ${name}`);
  dots.setAttribute("aria-expanded", String(on));
  if (!on) return { button: dots, panel: null };
  const panel = el("div", "who-menu");
  const bot = pull.author_bot === true;
  panel.append(el("span", "belt-note", t("who.of", who)), choices(t("who.of", who), `pull ${pull.url}`, TELLS, pull.tell, (tell) => choose({ login, name: pull.author_name, bot, tell }, redraw)), ...more);
  if (failed) panel.append(el("p", "box-error", t("who.failed", failed)));
  return { button: dots, panel };
}
