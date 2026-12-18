import type { AccountStatus, GithubSummary } from "../../shared/ipc";

export type SummarizedAccount = AccountStatus & { summary: GithubSummary };

export function shownAccounts(accounts: AccountStatus[]): SummarizedAccount[] {
  return accounts.filter((account): account is SummarizedAccount => account.shown && account.summary !== null);
}
