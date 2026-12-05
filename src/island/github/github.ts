import { el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import type { AccountStatus, GithubSummary, PullRequest } from "../../shared/ipc";
import { mergeLine, type AtlantisActions } from "../atlantis/act";
import type { Tone } from "../notch";
import { readyToMerge } from "./cares";
import { withLine } from "./reviews";

type SummarizedAccount = AccountStatus & { summary: GithubSummary };

export function shownAccounts(accounts: AccountStatus[]): SummarizedAccount[] {
  return accounts.filter((account): account is SummarizedAccount => account.shown && account.summary !== null);
}

/** A pull request of yours in its state's words and color: what asks the most first. */
function ownState(pr: PullRequest): { tone: Tone; say: string } {
  if (pr.checks === "failing") return { tone: "red", say: t("prs.failing") };
  if (pr.review === "changes_requested") return { tone: "amber", say: t("github.changes") };
  if (pr.review === "approved") return { tone: "blue", say: t("github.approved") };
  if (pr.draft) return { tone: "gray", say: t("github.draft") };
  if (pr.checks === "pending") return { tone: "gray", say: t("prs.pending") };
  return { tone: "gray", say: pr.checks === "passing" ? t("prs.passing") : "" };
}

export const ownTone = (pr: PullRequest): Tone => ownState(pr).tone;

/** The PRs tab's "Your PRs" (#255): each in its state's color; a click opens it. Under it, its Atlantis line and "Ready to merge" (#163). */
export function ownRows(accounts: SummarizedAccount[], open: (url: string) => void, atlantis: AtlantisActions): HTMLElement {
  const list = el("div", "rev-rows");
  const several = accounts.length > 1;
  let more = 0;
  for (const { login, summary } of accounts) {
    for (const pr of summary.mine) {
      const { tone, say } = ownState(pr);
      const row = el("button", `rev-row own-row tone-${tone}`);
      row.type = "button";
      row.title = t("rows.open", `${pr.repo}#${pr.number} ${pr.title}`);
      row.append(el("span", "rev-num", `#${pr.number}`), el("span", "rev-title", pr.title), el("span", say ? `pr-chip tone-${tone}` : "", say), el("span", "rev-sub rev-where", several ? `${pr.repo} · ${login}` : pr.repo));
      row.addEventListener("click", (event) => {
        event.stopPropagation();
        open(pr.url);
      });
      list.append(withLine(row, pr, atlantis, `tone-${tone}`, ...(readyToMerge(pr) ? [mergeLine(`${pr.repo}#${pr.number}`, () => open(pr.url))] : [])));
    }
    more += Math.max(0, summary.mine_total - summary.mine.length);
  }
  if (list.childElementCount === 0) list.append(el("p", "tab-none", t("github.nothing")));
  if (more > 0) list.append(el("div", "github-more", t("github.more", more)));
  return list;
}
