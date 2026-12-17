/**
 * Settings → General → About: the mascot big, the version, What's new
 * (#180), the local-only policy and Quit, which the system asks about (#311).
 */

import { button, el } from "../../shared/dom";
import { fromRust, t } from "../../shared/i18n";
import { api } from "../../shared/ipc";
import { errorLine, setText } from "../../shared/ui/kit";
import { momentMascot } from "../../shared/mascot-moments";
import { asking, S } from "../state";

let draw: () => void = () => undefined;

export function aboutPart(page: HTMLElement): void {
  const error = errorLine();
  const head = el("div", "about");
  const tagline = el("p");
  const actions = el("div", "about-actions");
  // What's new opens in the app (#180); its "See it on GitHub" has the notes.
  const news = button("btn-primary", t("about.news"), () => {
    api.newsOpen().catch((reason: unknown) => setText(error, fromRust(String(reason))));
  });
  actions.append(news);
  head.append(momentMascot("about"), el("h1", undefined, "Ferlo"), tagline, actions, el("p", "about-note", t("about.note")));
  const quit = el("div", "about-quit");
  quit.append(button("btn-ghost btn-danger", t("about.quit"), () => void asking(() => api.quit()).catch((reason: unknown) => setText(error, fromRust(String(reason))))));
  page.append(head, error, quit);

  failed = (message) => setText(error, message);
  draw = () => {
    const commit = import.meta.env.VITE_CORTEX_COMMIT;
    tagline.textContent = !S.version ? "" : commit ? t("about.test", S.version, commit) : t("about.tagline", S.version);
    news.hidden = !S.version;
  };
  draw();
}

export const drawAbout = (): void => draw();

let failed: (message: string) => void = () => undefined;
/** The version could not be read: said on the page. */
export const versionFailed = (message: string): void => failed(message);
