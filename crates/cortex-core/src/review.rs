//! Approving a pull request, or asking for changes, from its box in the
//! island (#91): only one that asks the account for its review, as Ferlo
//! last read it, with words checked here (ADR 0007).

use serde::Deserialize;

use crate::github::{is_valid_login, GithubSummary, PullRequest};
use crate::suggestion::{clean_text, TextError};

/// Ferlo's page, which the review's last line links to.
pub const FERLO_URL: &str = "https://github.com/viczy-guy/cortex";
/// GitHub's longest repository name.
const MAX_NAME: usize = 100;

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
/// read it: the only kind it reviews.
pub fn asking<'a>(summary: &'a GithubSummary, url: &str) -> Option<&'a PullRequest> {
    summary.review_requests.iter().find(|pull| pull.url == url)
}

/// The address a review of `pull` goes to, `repos/owner/name/pulls/412/reviews`,
/// when its repository and page have GitHub's own shape: nothing in them
/// can lead the call anywhere else.
pub fn endpoint(pull: &PullRequest) -> Option<String> {
    let (owner, name) = pull.repo.split_once('/')?;
    let name_ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    (is_valid_login(owner)
        && name_ok
        && pull.number > 0
        && pull.url == format!("https://github.com/{}/pull/{}", pull.repo, pull.number))
    .then(|| format!("repos/{}/pulls/{}/reviews", pull.repo, pull.number))
}

/// The review's words: for changes, yours first (GitHub asks for some),
/// checked as a suggestion's are; then the line that says Ferlo sent it.
pub fn body(verdict: Verdict, text: &str, mark: &str) -> Result<String, TextError> {
    match verdict {
        Verdict::Approve => Ok(mark.to_owned()),
        Verdict::RequestChanges => Ok(format!("{}\n\n{mark}", clean_text(text)?)),
    }
}

/// Whether GitHub's answer is that review, on that pull request.
pub fn reviewed(response: &str, verdict: Verdict, pull: &PullRequest) -> bool {
    #[derive(Deserialize)]
    struct Made {
        state: String,
        html_url: String,
    }
    serde_json::from_str::<Made>(response).is_ok_and(|made| {
        made.state == verdict.state()
            && made
                .html_url
                .strip_prefix(pull.url.as_str())
                .and_then(|rest| rest.strip_prefix("#pullrequestreview-"))
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    })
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
            requested_at: None,
            requested_by: Some("ana".into()),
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
            you_approved: false,
        }
    }

    #[test]
    fn a_review_goes_only_to_a_pull_request_of_githubs_own_shape() {
        let good = pull(
            "mt-org/infra.live_2",
            412,
            "https://github.com/mt-org/infra.live_2/pull/412",
        );
        assert_eq!(
            endpoint(&good).as_deref(),
            Some("repos/mt-org/infra.live_2/pulls/412/reviews")
        );
        for bad in [
            pull("mt/../x", 1, "https://github.com/mt/../x/pull/1"),
            pull("mt/..", 1, "https://github.com/mt/../pull/1"),
            pull("-mt/x", 1, "https://github.com/-mt/x/pull/1"),
            pull("mt/x?y", 1, "https://github.com/mt/x?y/pull/1"),
            pull("mt/x y", 1, "https://github.com/mt/x y/pull/1"),
            pull("mt", 1, "https://github.com/mt/pull/1"),
            pull("mt/x/y", 1, "https://github.com/mt/x/y/pull/1"),
            pull("mt/x", 0, "https://github.com/mt/x/pull/0"),
            // The page and the repository must say the same.
            pull("mt/x", 1, "https://github.com/other/x/pull/1"),
            pull("mt/x", 1, "https://github.com/mt/x/pull/2"),
            pull("mt/x", 1, "https://github.com/mt/x/issues/1"),
        ] {
            assert_eq!(endpoint(&bad), None, "{}", bad.repo);
        }
        assert_eq!(
            endpoint(&pull(
                &format!("mt/{}", "x".repeat(101)),
                1,
                &format!("https://github.com/mt/{}/pull/1", "x".repeat(101))
            )),
            None
        );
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
            off: vec![],
        };
        assert_eq!(asking(&summary, &asked.url), Some(&asked));
        assert_eq!(asking(&summary, &mine.url), None);
        assert_eq!(asking(&summary, "https://github.com/mt/x/pull/9"), None);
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
        let made =
            |state: &str, url: &str| format!(r#"{{"id":80,"state":"{state}","html_url":"{url}"}}"#);
        let here = "https://github.com/mt/x/pull/412#pullrequestreview-80";
        assert!(reviewed(&made("APPROVED", here), Verdict::Approve, &asked));
        assert!(reviewed(
            &made("CHANGES_REQUESTED", here),
            Verdict::RequestChanges,
            &asked
        ));
        // Another state, another pull request, another kind of page, or none.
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
            &made(
                "APPROVED",
                "https://github.com/mt/x/pull/4120#pullrequestreview-80"
            ),
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed(
            &made(
                "APPROVED",
                "https://github.com/mt/x/pull/412#issuecomment-80"
            ),
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed(
            &made(
                "APPROVED",
                "https://github.com/mt/x/pull/412#pullrequestreview-"
            ),
            Verdict::Approve,
            &asked
        ));
        assert!(!reviewed("not json", Verdict::Approve, &asked));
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
