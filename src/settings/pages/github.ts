/**
 * Settings → GitHub (#38): the pull request pill on or off, signing in
 * through the GitHub CLI, what else it notifies (#260), and the accounts
 * shown. Ferlo never saves a token.
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api, GITHUB_CLI_URL, GITHUB_DEVICE_URL, type GithubStatus, NOTICE_SWITCHES } from "../../shared/ipc";
import { badge, banner, errorLine, group, item, pageTitle, row, saved, section, sectionFoot, setBadge, setText, switchRow, type Tone } from "../../shared/ui/kit";
import { momentMascot } from "../../shared/mascot-moments";
import { changed, S } from "../state";

let busy = false;
/** Counts the status events: a read begun before one is older than it. */
let revision = 0;
let draw: () => void = () => undefined;
let turnOn: () => void = () => undefined;

export function githubLabel({ accounts, state, message }: GithubStatus): string {
  return {
    off: t("common.off"),
    checking: accounts.length > 0 ? t("common.on") : t("common.checking"),
    ok: t("common.on"),
    no_gh: t("github.noGh"),
    signed_out: t("github.signedOut"),
    error: message ? fromRust(message) : t("github.failed"),
  }[state];
}

/** A change, then the status read again; `save` says "Saved ✓" for a setting (not for an action). */
async function changeGithub(change: () => Promise<void>, error: HTMLElement, save = false): Promise<void> {
  if (busy) return;
  busy = true;
  setText(error, "");
  draw();
  try {
    await change();
    const before = revision;
    const value = await api.githubStatus();
    if (revision === before) S.github = value;
    if (save) saved();
  } catch (reason) {
    setText(error, fromRust(String(reason)));
  } finally {
    busy = false;
    draw();
    changed();
  }
}

export function githubPage(page: HTMLElement): void {
  const error = errorLine();
  const act = (style: string, label: string, change: () => Promise<void>, save = false): HTMLButtonElement => {
    const node = button(style, label, () => void changeGithub(change, error, save));
    node.disabled = busy;
    return node;
  };

  const top = el("div", "page-body");
  const done = momentMascot("done");
  const won = group();
  const wonText = el("div", "row-text");
  const wonTitle = el("div", "row-title");
  wonText.append(wonTitle, el("div", "row-desc", t("github.connectedText")));
  const wonLine = el("div", "won");
  wonLine.append(done, wonText);
  won.append(wonLine);

  const shown = switchRow(t("github.showOnIsland"), t("github.note"), (on) => void changeGithub(() => api.githubSetEnabled(on), error, true));
  turnOn = () => void changeGithub(() => api.githubSetEnabled(true), error, true);
  const cli = row(t("github.cli"));
  const cliBadge = badge("");
  const refresh = button("btn-ghost", t("github.refresh"), () => void changeGithub(api.githubRefresh, error));
  cli.root.append(cliBadge, refresh);
  const main = group(shown.root, cli.root);

  // Also notify (#260): each of GitHub's other notices, in its color, on or off.
  const marksError = errorLine();
  const marks = NOTICE_SWITCHES.map((kind) => {
    const line = switchRow(t(`github.mark.${kind}`), t(`github.mark.${kind}.text`), (on) => void changeGithub(() => api.githubSetNotice(kind, on), marksError, true));
    const swatch = el("span", `row-icon tone-${kind === "changes_requested" ? "amber" : "blue"}`);
    swatch.append(el("i"));
    line.root.prepend(swatch);
    return { kind, line };
  });
  const alsoNotify = section(t("github.marks"));
  alsoNotify.append(group(...marks.map(({ line }) => line.root), marksError), sectionFoot(t("github.marksNote")));

  const accounts = section(t("github.accountsTitle"));
  const accountList = group();
  const addAccount = button("btn-ghost btn-inline", t("github.addAccount"), () => void changeGithub(api.githubSignIn, error));
  const accountsFoot = sectionFoot(`${t("github.accountsNote")} `);
  accountsFoot.append(addAccount);
  accounts.append(accountList, accountsFoot);

  page.append(pageTitle(t("nav.github"), t("page.github")), top, won, main, alsoNotify, accounts, error);

  let unread = false;
  draw = () => {
    const github = S.github;
    top.replaceChildren();
    won.hidden = true;
    accounts.hidden = true;
    alsoNotify.hidden = true;
    cli.root.hidden = true;
    shown.root.hidden = !github;
    if (!github) {
      if (S.githubError) setText(error, S.githubError);
      unread = S.githubError !== null;
      return;
    }
    // The first read's error: gone with the status (a change's error stays).
    if (unread) setText(error, "");
    unread = false;
    const { accounts: list, enabled, installer, state, task } = github;
    const running = task.kind === "installing" || task.kind === "signing_in";
    shown.control.set(enabled);
    shown.control.el.disabled = busy;
    if (enabled) {
      cli.root.hidden = false;
      alsoNotify.hidden = false;
      for (const { kind, line } of marks) {
        line.control.set(!github.notices_off.includes(kind));
        line.control.el.disabled = busy;
      }
      const ok = state === "ok";
      // The badge says the state; in words, only what failed (gh missing or signed out: the banner above).
      setText(cli.desc, state === "error" ? githubLabel(github) : "");
      const states: Record<GithubStatus["state"], [string, Tone]> = {
        ok: [t("tile.connected"), "ok"],
        checking: [t("common.checking"), "plain"],
        no_gh: [t("cli.notFound"), "warn"],
        signed_out: [t("tile.signIn"), "warn"],
        error: [t("tile.failed"), "warn"],
        off: ["", ""],
      };
      setBadge(cliBadge, ...states[state]);
      refresh.disabled = busy;
      // What to do first, at the top: get gh, or sign in.
      if (state === "no_gh") {
        const get = installer
          ? act("btn-primary", t("github.install"), api.githubInstall)
          : act("btn-primary", t("github.get"), () => api.openUrl(GITHUB_CLI_URL));
        get.disabled = busy || running;
        top.append(banner(t("github.bannerNoGh"), /Linux/i.test(navigator.userAgent) && !installer ? t("github.linuxNote") : t("github.bannerNoGhText"), get));
      } else if (state === "signed_out" && list.length === 0) {
        const signIn = act("btn-primary", t("github.signIn"), api.githubSignIn);
        signIn.disabled = busy || running;
        top.append(banner(t("github.bannerSignedOut"), t("github.bannerSignedOutText"), signIn));
      }
      // Signing in: the code to type on GitHub.
      if (task.kind === "installing" || task.kind === "signing_in") {
        const cancel = act("", t("common.cancel"), api.githubCancelTask);
        let line;
        if (task.kind === "installing") {
          line = row(t("github.installing"), "", cancel);
        } else if (task.code) {
          line = row(t("github.enterCode"), "", el("code", "github-device-code", task.code), act("btn-primary", t("github.open"), () => api.openUrl(GITHUB_DEVICE_URL)), cancel);
        } else {
          line = row(t("github.starting"), t("github.noCode"), cancel);
        }
        top.append(group(line.root));
      } else if (task.kind === "failed") {
        const failed = errorLine();
        setText(failed, fromRust(task.message));
        top.append(failed);
      }
      const active = list.find((account) => account.active && account.state === "ok") ?? list.find((account) => account.state === "ok");
      if (ok && active) {
        won.hidden = false;
        wonTitle.textContent = t("github.connectedAs", active.login);
      }
      if (list.length > 0) {
        accounts.hidden = false;
        addAccount.disabled = busy || running;
        accountList.replaceChildren(...list.map((account) => {
          const text = el("div", "row-text");
          text.append(el("div", "row-title", account.login));
          if (account.message) text.append(el("div", "row-desc", fromRust(account.message)));
          const tone = account.state === "ok" ? (account.active ? "ok" : "plain") : "warn";
          const label = account.state === "ok" ? (account.active ? t("github.activeBadge") : t("github.account")) : githubAccountLabel(account.state);
          return item(badge(label, tone), text, act("", account.shown ? t("github.hide") : t("github.show"), () => api.githubSetAccountShown(account.login, !account.shown), true));
        }));
      }
    }
  };
  draw();
}

function githubAccountLabel(state: "ok" | "error" | "signed_out" | "hidden"): string {
  return { ok: t("github.account"), error: t("github.failedShort"), signed_out: t("github.signedOut"), hidden: t("github.hiddenBadge") }[state];
}

/** A status event: newer than any read on its way. Drawn only when what shows changed: a redraw takes the focus off its buttons. */
export function githubEvent(shownChanged: boolean): void {
  revision++;
  if (shownChanged) draw();
}

export const drawGithub = (): void => draw();

/** The Overview's "Sign in to GitHub" with GitHub off: turned on as by its switch, a failure said on its page. */
export const turnOnGithub = (): void => turnOn();
