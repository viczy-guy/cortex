//! Approving a pull request, or asking for changes, from its box in the
//! island (#91): only one that asks the account for its review, as Ferlo
//! last read it, sent to GitHub's own id for it, with words checked here
//! (ADR 0007).

use serde::Deserialize;
use serde_json::Value;

use crate::github::{is_node_id, GithubSummary, PullRequest};
use crate::suggestion::{clean_text, TextError};

/// Ferlo's page, which the review's last line links to.
pub const FERLO_URL: &str = "https://github.com/viczy-guy/cortex";

/// The one write a review is, sent through `gh api graphql` with `id`,
/// `event` and `body` as its variables: to the pull request's own id, which
/// a renamed repository, its name taken by another, never moves.
pub const MUTATION: &str = "mutation($id: ID!, $event: PullRequestReviewEvent!, $body: String!) { addPullRequestReview(input: {pullRequestId: $id, event: $event, body: $body}) { pullRequestReview { state pullRequest { id } } } }";

/// What the box sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approve,
    RequestChanges,
}

impl Verdict {
    /// GitHub's `event` for it.
    pub fn event(self) -> &'static str {
        match self {
            Self::Approve => "APPROVE",
            Self::RequestChanges => "REQUEST_CHANGES",
        }
    }

    /// The `state` of the review GitHub makes of it.
    fn state(self) -> &'static str {
        match self {
            Self::Approve => "APPROVED",
            Self::RequestChanges => "CHANGES_REQUESTED",
        }
    }
}

/// The pull request at `url` asking this account for its review, as Ferlo
/// read it, and still the one the box showed (GitHub's `id` for it): the only
/// kind it reviews.
pub fn asking<'a>(summary: &'a GithubSummary, url: &str, id: &str) -> Option<&'a PullRequest> {
    summary
        .review_requests
        .iter()
        .find(|pull| pull.url == url && pull.node_id == id)
}

/// Where a review of `pull` goes: GitHub's own id for it, from Ferlo's read,
/// when it has GitHub's shape.
pub fn target(pull: &PullRequest) -> Option<&str> {
    is_node_id(&pull.node_id).then_some(pull.node_id.as_str())
}

/// The review's words: for changes, yours first (GitHub asks for some),
/// checked as a suggestion's are; then the line that says Ferlo sent it.
pub fn body(verdict: Verdict, text: &str, mark: &str) -> Result<String, TextError> {
    match verdict {
        Verdict::Approve => Ok(mark.to_owned()),
        Verdict::RequestChanges => Ok(format!("{}\n\n{mark}", clean_text(text)?)),
    }
}

/// Whether GitHub's answer is that review, made on that pull request. An
/// error beside it does not undo it: saying it failed would invite another.
pub fn reviewed(response: &str, verdict: Verdict, pull: &PullRequest) -> bool {
    let Ok(answer) = serde_json::from_str::<Value>(response) else {
        return false;
    };
    let made = &answer["data"]["addPullRequestReview"]["pullRequestReview"];
    made["state"] == verdict.state()
        && target(pull).is_some_and(|id| made["pullRequest"]["id"] == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{Checks, Review};

    fn pull(repo: &str, number: u64, url: &str) -> PullRequest {
        PullRequest {
            repo: repo.into(),
            number,
            title: "Fila de jobs".into(),
            url: url.into(),
            draft: false,
            author: Some("ana".into()),
            checks: Checks::Passing,
            review: Review::Required,
            updated_at: String::new(),
            plan: None,
            head: String::new(),
            head_oid: String::new(),
            requested_at: None,
            requested_by: Some("ana".into()),
            node_id: "PR_kwDOA1b2c35Rja3q".into(),
            additions: 1,
            deletions: 0,
            files: 1,
            check_runs: Vec::new(),
            approved_by: Vec::new(),
            approved_at: None,
            changes: Vec::new(),
            merged_at: None,
            merged_by: None,
            base: None,
            ..PullRequest::default()
        }
    }

    #[test]
    fn a_review_goes_to_githubs_own_id_for_the_pull_request_only() {
        let mut asked = pull("mt/x", 412, "https://github.com/mt/x/pull/412");
        assert_eq!(target(&asked), Some("PR_kwDOA1b2c35Rja3q"));
        for bad in ["", "PR_x y", "PR_x\n", "PR_\"x\""] {
            asked.node_id = bad.into();
            assert_eq!(target(&asked), None, "{bad:?}");
        }
        asked.node_id = "a".repeat(101);
        assert_eq!(target(&asked), None);
        // Its words go as variables, never into the mutation itself.
        assert!(MUTATION
            .starts_with("mutation($id: ID!, $event: PullRequestReviewEvent!, $body: String!)"));
    }

    #[test]
    fn only_a_pull_request_asking_for_the_review_is_reviewed() {
        let asked = pull("mt/x", 1, "https://github.com/mt/x/pull/1");
        let mine = pull("mt/x", 2, "https://github.com/mt/x/pull/2");
        let summary = GithubSummary {
            login: "voce".into(),
            mine: vec![mine.clone()],
            mine_total: 1,
            review_requests: vec![asked.clone()],
            review_requests_total: 1,
            fetched_at_ms: 0,
            merged: vec![],
            approved_merged: vec![],
            marks: vec![],
            quotes: std::collections::BTreeMap::new(),
            failed_runs: vec![],
            notices: vec![],
            atlantis: vec![],
            ..GithubSummary::default()
        };
        let id = asked.node_id.as_str();
        assert_eq!(asking(&summary, &asked.url, id), Some(&asked));
        assert_eq!(asking(&summary, &mine.url, id), None);
        assert_eq!(asking(&summary, "https://github.com/mt/x/pull/9", id), None);
        // Another pull request at that address than the one the box showed.
        assert_eq!(asking(&summary, &asked.url, "PR_kwDOOther"), None);
        assert_eq!(asking(&summary, &asked.url, ""), None);
    }

    #[test]
    fn an_approval_says_ferlo_sent_it_and_changes_carry_your_words_first() {
        let mark = "Enviado pelo [Ferlo](https://github.com/viczy-guy/cortex).";
        assert_eq!(body(Verdict::Approve, "ignored", mark).as_deref(), Ok(mark));
        assert_eq!(
            body(Verdict::RequestChanges, "  Troque por Path::join.\r\n", mark).as_deref(),
            Ok("Troque por Path::join.\n\nEnviado pelo [Ferlo](https://github.com/viczy-guy/cortex).")
        );
        // GitHub asks for words with changes: none, nothing goes.
        assert_eq!(
            body(Verdict::RequestChanges, " \n ", mark),
            Err(TextError::Empty)
        );
        assert_eq!(
            body(Verdict::RequestChanges, &"a".repeat(2001), mark),
            Err(TextError::TooLong)
        );
    }

    #[test]
    fn only_githubs_answer_for_that_review_counts() {
        let asked = pull("mt/x", 412, "https://github.com/mt/x/pull/412");
        let made = |state: &str, id: &str| {
            format!(
                r#"{{"data":{{"addPullRequestReview":{{"pullRequestReview":{{"state":"{state}","pullRequest":{{"id":"{id}"}}}}}}}}}}"#
            )
        };
        let here = "PR_kwDOA1b2c35Rja3q";
        assert!(reviewed(&made("APPROVED", here), Verdict::Approve, &asked));
        assert!(reviewed(
            &made("CHANGES_REQUESTED", here),
            Verdict::RequestChanges,
            &asked
        ));
        // Another state, another pull request, or no review at all.
        assert!(!reviewed(
            &made("COMMENTED", here),
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed(
            &made("APPROVED", here),
            Verdict::RequestChanges,
            &asked
        ));
        assert!(!reviewed(
            &made("APPROVED", "PR_kwDOOther"),
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed(
            r#"{"data":{"addPullRequestReview":null},"errors":[{"message":"no"}]}"#,
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed("not json", Verdict::Approve, &asked));
        // Made, with an error beside it: it was made.
        let partly = format!(
            r#"{{"data":{{"addPullRequestReview":{{"pullRequestReview":{{"state":"APPROVED","pullRequest":{{"id":"{here}"}}}}}}}},"errors":[{{"message":"x"}}]}}"#
        );
        assert!(reviewed(&partly, Verdict::Approve, &asked));
        // A pull request without GitHub's id for it is never taken as reviewed.
        let mut unknown = asked.clone();
        unknown.node_id = String::new();
        assert!(!reviewed(&made("APPROVED", ""), Verdict::Approve, &unknown));
    }

    #[test]
    fn the_verdicts_come_from_the_page_by_name() {
        assert_eq!(
            serde_json::from_str::<Verdict>(r#""request_changes""#).ok(),
            Some(Verdict::RequestChanges)
        );
        assert_eq!(Verdict::Approve.event(), "APPROVE");
        assert!(serde_json::from_str::<Verdict>(r#""comment""#).is_err());
    }
}
