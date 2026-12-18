/**
 * Settings → Suggestions (#250): an idea or a problem, as an
 * issue in Ferlo's repository. With a GitHub account connected it is sent
 * from here, and only on the click: Rust checks it and writes it (ADR 0007).
 * Without one: the browser's form filled in, or the text to copy.
 */

import { button, copy, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, type SuggestionKind } from "../../shared/ipc";
import { errorLine, group, pageTitle, row, section, sectionFoot, segmented, setText, stackRow, textArea } from "../../shared/ui/kit";
import { momentMascot } from "../../shared/mascot-moments";
import { onChange, S } from "../state";

/** As `cortex_core::suggestion::MAX_TEXT`. */
const MAX = 2000;
const KINDS: readonly SuggestionKind[] = ["idea", "broken", "other"];

/** The account it goes as: the one `gh` uses while Ferlo reads it, else the first Ferlo reads. */
function sender(): string | null {
  const accounts = S.github?.enabled ? S.github.accounts : [];
  return (accounts.find((a) => a.active && a.state === "ok") ?? accounts.find((a) => a.state === "ok"))?.login ?? null;
}

/** What is being written, for when the page is built again (the island, in another language); not what is on its way. */
let written: { kind: SuggestionKind; text: string } = { kind: "idea", text: "" };
let focus: () => void = () => undefined;
/** The menu bar's "Send a suggestion…" (#250): the box, the cursor in it. */
export const focusSuggestion = (): void => focus();
/** Something written for the user to read and send, never over what they typed (`false`). */
let draft: (kind: SuggestionKind, text: string) => boolean = () => false;
/** The update screen's "Report the problem" (#265): "Something doesn't work", with the failed install written. */
export async function writeProblem(): Promise<void> {
  focusSuggestion();
  const failure = await api.updatesFailure();
  if (failure) draft("broken", t("suggest.updateFailed", failure.from, failure.to, fromRust(failure.message)));
}
/** Home's "Ferlo stopped by itself" (#305): the same, with when and where. */
export async function writeCrash(): Promise<void> {
  focusSuggestion();
  const crash = await api.crashLast();
  // Not written over what you typed: it is told again at the next launch.
  if (crash && draft("broken", t("suggest.crashed", new Date(crash.at_ms).toLocaleString(), crash.version, crash.place))) await api.crashSeen();
}

export function suggestionPart(page: HTMLElement): void {
  page.append(pageTitle(t("nav.suggestion"), t("page.suggestion")), suggestionSection());
}

function suggestionSection(): HTMLElement {
  let kind = written.kind;
  /** "Ferlo 0.12.0 · macOS 26.2", from Rust: what goes with it. */
  let about = "";
  let sending = false;
  let number = 0;
  const error = errorLine();
  const failed = (reason: unknown): void => setText(error, fromRust(String(reason)));

  const kinds = segmented(t("suggest.kind"), KINDS.map((k) => [k, t(`suggest.kind.${k}`)] as const), (k) => {
    kind = k;
    written.kind = k;
  });
  kinds.set(kind);
  const top = el("div", "sug-top");
  top.append(el("span", "sug-label", t("suggest.kind")), kinds.el);
  const field = textArea(t("suggest.field"), MAX, t("suggest.placeholder"));
  field.input.value = written.text;
  const as = el("span");
  const line = el("div", "sug-foot");
  line.append(as, field.count);

  const copyButton = button("", t("suggest.copy"), () => {
    void copy(t("suggest.copyText", t(`suggest.kind.${kind}`), field.input.value.trim(), about)).then((copied) => {
      copyButton.textContent = copied ? t("suggest.copied") : t("suggest.copyFailed");
      window.setTimeout(() => {
        copyButton.textContent = t("suggest.copy");
      }, 1400);
    });
  });
  const browser = button("", t("suggest.browser"), () => {
    api.suggestionBrowser(kind, field.input.value).then((fits) => setText(error, fits ? "" : t("suggest.tooLong")), failed);
  });
  const send = button("btn-primary", t("suggest.send"), () => void sendIt());
  const actions = el("span", "sug-actions");
  actions.append(copyButton, browser, send);
  const note = row("", "", actions);
  const form = group(stackRow(top, field.root, line), note.root);

  const sent = el("div", "row-title");
  const words = el("div", "row-text");
  words.append(sent, el("div", "row-desc", t("suggest.sentText")));
  const open = button("", t("suggest.open"), () => {
    api.suggestionOpen(number).then(() => setText(error, ""), failed);
  });
  const won = el("div", "won");
  won.append(momentMascot("done"), words, open, button("btn-ghost", t("suggest.again"), () => focus()));
  const done = group(won);
  done.hidden = true;
  const foot = sectionFoot("");

  const draw = (): void => {
    written = { kind, text: sending ? "" : field.input.value };
    const login = sender();
    const empty = field.input.value.trim() === "";
    as.textContent = login ? [t("suggest.as", login), about].filter(Boolean).join(" · ") : about ? t("suggest.with", about) : "";
    setText(note.desc, login ? t("suggest.public") : t("suggest.signIn"));
    foot.textContent = login ? t("suggest.footSend") : t("suggest.footBrowser");
    send.hidden = !login;
    browser.hidden = login !== null;
    copyButton.disabled = empty;
    browser.disabled = empty;
    send.disabled = empty || sending;
  };

  async function sendIt(): Promise<void> {
    const login = sender();
    if (!login || sending) return;
    sending = true;
    // What is on its way stays as it is: it is cleared once sent.
    field.input.readOnly = true;
    send.textContent = t("suggest.sending");
    setText(error, "");
    draw();
    try {
      number = await api.suggestionSend(login, kind, field.input.value);
      sent.textContent = t("suggest.sent", number);
      field.input.value = "";
      form.hidden = true;
      done.hidden = false;
      open.focus();
    } catch (reason) {
      setText(error, t("suggest.failed", fromRust(String(reason))));
    } finally {
      sending = false;
      field.input.readOnly = false;
      send.textContent = t("suggest.send");
      // The count and the buttons: a value set from here fires no input.
      field.input.dispatchEvent(new Event("input"));
    }
  }

  focus = () => {
    done.hidden = true;
    form.hidden = false;
    field.input.focus();
  };
  draft = (k, text) => {
    if (sending || field.input.value.trim() !== "") return false;
    kind = k;
    kinds.set(k);
    field.input.value = text.slice(0, MAX);
    // The count and the buttons: a value set from here fires no input.
    field.input.dispatchEvent(new Event("input"));
    focus();
    return true;
  };
  field.input.addEventListener("input", draw);
  onChange(draw);
  void api.suggestionAbout().then((text) => {
    about = text;
    draw();
  }, () => undefined);
  // The count and the buttons: a value set from here fires no input.
  field.input.dispatchEvent(new Event("input"));

  const node = section(t("suggest.title"));
  node.append(form, done, error, foot);
  return node;
}
