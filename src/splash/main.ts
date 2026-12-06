import { getVersion } from "@tauri-apps/api/app";

import { button, copy, el } from "../shared/dom";
import { fromRust, language, setLanguage, t } from "../shared/i18n";
import { api, releaseNotesUrl, UPDATE_CARDS, UPDATE_GONE, UPDATE_STARTED } from "../shared/ipc";
import { applyLook } from "../shared/look";
import { momentMascot } from "../shared/mascot-moments";
import { playSound, setSoundPrefs } from "../shared/sounds";
import { type Release, RELEASES } from "./news";
import { opening } from "./opening";
import { road } from "./road";
import { shown } from "./versions";

/** How long "Updating…" shows before the install starts, so it is seen at all. */
const UPDATING_MIN_MS = 1200;

// The prefs first: the language of every text and the mascot (#154).
const prefs = await api.islandPrefs().catch(() => null);
setLanguage(prefs?.language ?? "en");
if (prefs) {
  applyLook(prefs);
  // The opening plays at the volume picked (#259).
  setSoundPrefs(prefs);
}
const current = await getVersion().catch(() => null);
const root = document.querySelector<HTMLElement>("#splash");
const params = new URLSearchParams(window.location.search);
const mode = params.get("mode");
if (root && mode === "updating") updating(root);
else if (root && mode === "news") void news(root, shown(RELEASES, current, null));
else if (root) {
  // After an update, what came since the version used last; else what the running one brought.
  const updated = mode === "updated";
  const releases = shown(RELEASES, current, updated ? params.get("from") : null);
  // A new install gets only "Time to work!" (#264): to it, everything is new.
  const fresh = params.has("new");
  opening(root, {
    updated,
    version: current,
    mascot: prefs?.mascot ?? null,
    position: prefs?.position ?? "top",
    sound: Boolean(prefs?.sound && prefs.opening_sound),
    still: !(prefs?.opening ?? true),
    news: releases.length > 0 && !fresh ? () => void news(root, releases) : null,
  });
}

/**
 * What's new (#180): the newest version open, the ones skipped before it
 * folded. It stays until "Let's get to work" or the X, and never takes the
 * keyboard; the island appears meanwhile. In the windows' look, dark or
 * light as the system, the mascot smiling (#265). "See where it is ›" on a
 * card opens that page of Settings or that tab of the island, and the list
 * goes: it stays on top.
 */
async function news(root: HTMLElement, releases: Release[]): Promise<void> {
  const done = (): void => {
    api.splashDone().catch(() => { /* Rust closes the splash if IPC fails. */ });
  };
  const goTo = (where: NonNullable<Release["items"][number]["where"]>): void => {
    // Once: a second click would open it again and close the window twice.
    root.inert = true;
    const opened = "settings" in where ? api.openSettings(where.settings) : api.islandShow(where.island);
    // Its 10 s fallback ended as it grew: a failure anywhere gives the buttons back.
    opened.then(() => api.splashDone()).catch(() => {
      root.inert = false; // It stays, and can be tried again.
    });
  };
  const [latest, ...older] = releases;
  const head = el("header", "news-head");
  const title = el("div", "news-title");
  title.append(el("b", undefined, t("news.title", latest?.version ?? current ?? "")));
  if (latest) title.append(el("small", undefined, day(latest.date)));
  const close = el("button", "news-x", "\u00D7");
  close.type = "button";
  close.title = t("news.close");
  close.setAttribute("aria-label", t("news.close"));
  close.addEventListener("click", done);
  // "No mascot": nothing smiles there.
  if (prefs?.mascot !== "none") head.append(momentMascot("news", prefs?.mascot ?? null));
  head.append(title, close);

  const body = el("div", "news-body");
  if (latest) body.append(...release(latest, latest.items.length === 0, goTo));
  for (const r of older) {
    const section = el("details", "news-version");
    const summary = el("summary", undefined, `v${r.version} `);
    summary.append(el("small", undefined, `· ${day(r.date)}`));
    const items = el("div", "news-items");
    items.append(...release(r, true, goTo));
    section.append(summary, items);
    body.append(section);
  }

  const foot = el("footer", "news-foot");
  // `open_url` takes the running version's notes only: shown when they are the list's.
  if (current && latest?.version === current) {
    const notes = releaseNotesUrl(current);
    foot.append(button("", t("news.github"), () => {
      api.openUrl(notes).catch(() => { /* Nothing to undo. */ });
    }));
  }
  foot.append(button("btn-primary", t("news.go"), done));
  // Laid out hidden at the final width, so the window grows to what it holds.
  root.className = "news news--measuring";
  root.dataset.scheme = "system";
  root.replaceChildren(head, body, foot);
  // The pictures' heights count: measured once they are in.
  await Promise.all([...root.querySelectorAll("img")].map((image) => image.decode().catch(() => { /* Measured without it. */ })));
  const height = Math.ceil(root.getBoundingClientRect().height);
  // Rust grows the window and keeps it; failing that, its 10 s fallback closes it.
  await api.splashNews(height).catch(() => { /* Shown anyway. */ });
  root.classList.remove("news--measuring");
}

/** A version's cards, then its fixes, folded unless `fixesOpen`. */
function release(r: Release, fixesOpen: boolean, goTo: (where: NonNullable<Release["items"][number]["where"]>) => void): HTMLElement[] {
  const lang = language();
  const nodes = r.items.map((item) => {
    const card = el("article", "news-item");
    if (item.image) {
      const image = el("img");
      image.src = item.image;
      image.alt = "";
      card.append(image);
    }
    const text = el("div", "news-text");
    text.append(el("b", undefined, item.title[lang]), el("span", undefined, item.text[lang]));
    const where = item.where;
    if (where) text.append(button("where", t("news.where"), () => goTo(where)));
    card.append(text);
    return card;
  });
  if (r.fixes.length > 0) {
    const fixes = el("details", "news-fixes");
    fixes.open = fixesOpen;
    const summary = el("summary", undefined, `${t("news.fixes")} `);
    summary.append(el("small", undefined, `(${r.fixes.length})`));
    const list = el("ul");
    for (const fix of r.fixes) list.append(el("li", undefined, fix[lang]));
    fixes.append(summary, list);
    nodes.push(fixes);
  }
  return nodes;
}

/** "26 de novembro de 2026", "November 26, 2026". */
function day(date: string): string {
  return new Intl.DateTimeFormat(language() === "pt" ? "pt-BR" : "en-US", { dateStyle: "long", timeZone: "UTC" }).format(new Date(`${date}T00:00:00Z`));
}

/**
 * "Updating…" (#265): the road at night while Rust installs. Installed, the
 * car leaves, with a short "vrum" when the opening's sounds are on, and Rust
 * restarts once it is gone. A failure never keeps the user from working: the
 * car stops, and a panel offers to go on with the version they have, to try
 * again, the details and to report it.
 */
function updating(root: HTMLElement): void {
  const scene = road(prefs?.mascot ?? null);
  root.className = "update";
  root.replaceChildren(scene.root);
  const versions = el("span");
  scene.hud.append(el("b", undefined, t("splash.updating")), versions, el("small", undefined, t("splash.takes")));
  Promise.all([getVersion(), api.updatesStatus()]).then(([from, status]) => {
    if (status.version) versions.textContent = `${from} → ${status.version}`;
  }).catch(() => { /* The versions are a nicety. */ });
  let panel: HTMLElement | null = null;

  void install();

  async function install(): Promise<void> {
    panel?.remove();
    scene.drive();
    await new Promise((resolve) => window.setTimeout(resolve, UPDATING_MIN_MS));
    try {
      await api.updatesInstall();
    } catch (error) {
      // A package dropped from the disk is downloaded again and offered again
      // on the island: nothing to retry from here. Unread, a retry is harmless.
      const ready = await api.updatesStatus().then((status) => status.state === "ready", () => true);
      failed(String(error), ready);
      return;
    }
    // Installed: Rust restarts once the car is gone (`CAR_LEAVES`).
    scene.leave();
    if (prefs?.sound && prefs.opening_sound) playSound("vrum", true);
  }

  function failed(error: string, retry: boolean): void {
    // A refusal (something started, a card waits, the package went): nothing broke, nothing to report.
    const refused = [UPDATE_STARTED, UPDATE_CARDS, UPDATE_GONE].includes(error);
    scene.stop(!retry);
    panel = el("div", "panel");
    panel.dataset.scheme = "system";
    panel.setAttribute("role", "alertdialog");
    panel.setAttribute("aria-label", t("splash.oops"));
    const head = el("div", "phead");
    head.append(el("span", "uicon", "!"), el("b", undefined, t("splash.oops")));
    const said = error === UPDATE_STARTED ? t("splash.started") : error === UPDATE_CARDS ? t("splash.cards") : retry ? t("splash.stopped") : `${t("splash.lost")} ${t("splash.again")}`;
    const row = el("div", "prow");
    const go = button("", t("splash.continue"), () => {
      api.splashDone().catch(() => { /* Rust closes the splash if IPC fails. */ });
    });
    const again = retry ? button("btn-primary", t("splash.retry"), () => void install()) : null;
    row.append(go, ...(again ? [again] : []));
    panel.append(head, el("p", undefined, said), row);
    if (!refused) {
      // This screen stays on top: Settings shows once it goes, as with "Continue".
      row.append(el("span", "sp"), button("link", t("splash.report"), () => {
        // One way out at a time: no "Try again" while Settings opens.
        row.inert = true;
        api.openSettings("problem").then(() => api.splashDone()).catch(() => {
          row.inert = false;
        });
      }));
      const text = [fromRust(error), versions.textContent].filter(Boolean).join("\n");
      const details = el("details", "udet");
      const copyIt = button("link copy", t("splash.copy"), () => {
        void copy(text).then((copied) => {
          copyIt.textContent = copied ? t("splash.copied") : t("splash.copy");
        });
      });
      details.append(el("summary", undefined, t("splash.details")), el("pre", undefined, text), copyIt);
      panel.append(details);
    }
    scene.root.append(panel);
    (again ?? go).focus();
  }
}
