//! Replying to a comment from its box in the island (#261): beside the
//! comment Ferlo read, in the conversation on its line of code or in its pull
//! request's or issue's, with words checked as a suggestion's (ADR 0007).

use serde::Serialize;
use serde_json::Value;

use crate::github::{is_node_id, GithubSummary};
use crate::notices::{Mark, Quote};

/// Where a reply goes: beside the comment, as GitHub keeps it. The island
/// hears only which of them; where exactly stays here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum Place {
    /// On a line of code: that line's conversation, through the comment
    /// that opened it (GitHub takes no reply to a reply), whose id is
    /// GitHub's only: a renamed repository never moves it.
    Line {
        #[serde(skip)]
        repo: String,
        #[serde(skip)]
        number: u64,
        #[serde(skip)]
        top: u64,
    },
    /// On a pull request, or an issue: its conversation, found from GitHub's
    /// own id for the comment.
    Pull {
        #[serde(skip)]
        comment: String,
    },
    Issue {
        #[serde(skip)]
        comment: String,
    },
}

/// Where a reply to the comment behind `mark`, read as `words`, goes.
pub fn place(mark: &Mark, words: &Quote) -> Option<Place> {
    // "repos/o/r/pulls/comments/78": on a line of code.
    let on_line = mark.comment.as_deref()?.split('/').nth(3) == Some("pulls");
    if on_line {
        return Some(Place::Line {
            repo: mark.repo.clone(),
            number: mark.number,
            top: words.top?,
        });
    }
    let comment = words.node_id.clone()?;
    Some(if mark.pull {
        Place::Pull { comment }
    } else {
        Place::Issue { comment }
    })
}

/// Where a reply from the box with this notice goes, as Ferlo last read
/// the account: only beside the comment the box showed (`url`, its own).
pub fn place_of(summary: &GithubSummary, key: &str, url: &str) -> Option<Place> {
    summary
        .notices
        .iter()
        .find(|notice| notice.key == key && notice.url == url)?
        .reply
        .clone()
}

/// On a line of code, the reply is one write to the REST API's replies.
pub fn replies_path(repo: &str, number: u64, top: u64) -> String {
    format!("repos/{repo}/pulls/{number}/comments/{top}/replies")
}

/// Whether GitHub's answer is a reply made, in that line's conversation.
pub fn replied(response: &str, top: u64) -> bool {
    serde_json::from_str::<Value>(response)
        .is_ok_and(|answer| answer["in_reply_to_id"] == top && answer["id"].is_u64())
}

/// What a comment on a pull request or an issue is on, asked through
/// `gh api graphql` with `id` as its variable.
pub const SUBJECT: &str =
    "query($id: ID!) { node(id: $id) { ... on IssueComment { pullRequest { id } issue { id } } } }";

/// GitHub's id for it, from the answer to [`SUBJECT`]: the pull request
/// (whose comment's `issue` GitHub answers with it too), else the issue;
/// none for a comment gone.
pub fn subject(response: &str) -> Option<String> {
    let answer: Value = serde_json::from_str(response).ok()?;
    let on = &answer["data"]["node"];
    let id = on["pullRequest"]["id"]
        .as_str()
        .or_else(|| on["issue"]["id"].as_str());
    id.filter(|id| is_node_id(id)).map(str::to_owned)
}

/// The reply in a conversation, with `id` (from [`subject`]) and `body` as
/// its variables.
pub const COMMENT: &str = "mutation($id: ID!, $body: String!) { addComment(input: {subjectId: $id, body: $body}) { subject { id } commentEdge { node { id } } } }";

/// Whether GitHub's answer is a comment made, on that pull request or issue.
pub fn commented(response: &str, subject: &str) -> bool {
    serde_json::from_str::<Value>(response).is_ok_and(|answer| {
        let made = &answer["data"]["addComment"];
        made["subject"]["id"] == subject && made["commentEdge"]["node"]["id"].is_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notices::{notices, parse_marks, parse_quote};
    use serde_json::json;

    /// A notification as GitHub lists it, on `subject` ("pulls/91").
    fn marked(reason: &str, kind: &str, subject: &str, comment: &str) -> Mark {
        let list = json!([{
            "id": "3",
            "unread": true,
            "reason": reason,
            "updated_at": "2026-12-05T10:00:00Z",
            "repository": {"full_name": "o/loja-web"},
            "subject": {"title": "Fila", "type": kind, "url": format!("https://api.github.com/repos/o/loja-web/{subject}"), "latest_comment_url": format!("https://api.github.com/repos/o/loja-web/{comment}")},
        }]);
        parse_marks(&list.to_string()).remove(0)
    }

    fn words(extra: Value) -> Quote {
        let mut v = json!({
            "id": 78,
            "node_id": "PRRC_kwDOA1b2c35Rja3q",
            "user": {"login": "carla", "type": "User"},
            "body": "Isso quebra no Windows? @me",
            "html_url": "https://github.com/o/loja-web/pull/91#discussion_r78",
        });
        for (field, value) in extra.as_object().unwrap() {
            v[field] = value.clone();
        }
        parse_quote(&v.to_string(), "me").unwrap()
    }

    #[test]
    fn a_reply_goes_beside_the_comment_on_its_line_or_in_its_conversation() {
        let line = marked("author", "PullRequest", "pulls/91", "pulls/comments/78");
        // A comment that answers another: the conversation's first one.
        assert_eq!(
            place(&line, &words(json!({"in_reply_to_id": 70}))),
            Some(Place::Line {
                repo: "o/loja-web".into(),
                number: 91,
                top: 70
            })
        );
        assert_eq!(
            place(&line, &words(json!({}))),
            Some(Place::Line {
                repo: "o/loja-web".into(),
                number: 91,
                top: 78
            })
        );
        let said = words(json!({"node_id": "IC_kwDOA1b2c35Rja3q"}));
        let pull = marked("mention", "PullRequest", "pulls/88", "issues/comments/77");
        assert_eq!(
            place(&pull, &said),
            Some(Place::Pull {
                comment: "IC_kwDOA1b2c35Rja3q".into()
            })
        );
        let issue = marked("mention", "Issue", "issues/12", "issues/comments/77");
        assert_eq!(
            place(&issue, &said),
            Some(Place::Issue {
                comment: "IC_kwDOA1b2c35Rja3q".into()
            })
        );
        // Without GitHub's ids for it, nowhere.
        assert_eq!(place(&issue, &words(json!({"node_id": null}))), None);
        assert_eq!(
            place(&line, &words(json!({"id": null, "in_reply_to_id": 0}))),
            None
        );
        // The island hears only which.
        let told = |place: Place| serde_json::to_value(place).unwrap();
        assert_eq!(
            told(Place::Line {
                repo: "o/r".into(),
                number: 1,
                top: 2
            }),
            json!({"on": "line"})
        );
        assert_eq!(
            told(Place::Issue {
                comment: "IC_x".into()
            }),
            json!({"on": "issue"})
        );
    }

    #[test]
    fn only_the_comment_the_box_showed_takes_a_reply() {
        let mut s = crate::notices::tests::summary();
        s.login = "me".into();
        s.marks = vec![
            marked("author", "PullRequest", "pulls/91", "pulls/comments/78"),
            marked("assign", "PullRequest", "pulls/93", "issues/comments/77"),
        ];
        s.marks[1].thread = "5".into();
        s.quotes.insert(
            "repos/o/loja-web/pulls/comments/78".into(),
            Some(words(json!({}))),
        );
        s.notices = notices(&s);
        let url = "https://github.com/o/loja-web/pull/91#discussion_r78";
        let line = Some(Place::Line {
            repo: "o/loja-web".into(),
            number: 91,
            top: 78,
        });
        assert_eq!(place_of(&s, "comment:3:78", url), line);
        // Another comment's address, another notice, one with no words to answer.
        assert_eq!(
            place_of(
                &s,
                "comment:3:78",
                "https://github.com/o/loja-web/pull/91#discussion_r79"
            ),
            None
        );
        assert_eq!(place_of(&s, "comment:3:79", url), None);
        let assigned = s.notices[1].clone();
        assert_eq!(assigned.key, "assigned:5");
        assert_eq!(place_of(&s, &assigned.key, &assigned.url), None);
    }

    #[test]
    fn only_githubs_answer_for_that_place_counts() {
        assert_eq!(
            replies_path("o/r", 91, 70),
            "repos/o/r/pulls/91/comments/70/replies"
        );
        assert!(replied(r#"{"id": 80, "in_reply_to_id": 70}"#, 70));
        assert!(!replied(r#"{"id": 80, "in_reply_to_id": 71}"#, 70));
        assert!(!replied(r#"{"id": 80}"#, 70) && !replied("not json", 70));
        // No comment made, though the place is right.
        assert!(!replied(r#"{"in_reply_to_id": 70}"#, 70));
        // A pull request's comment: GitHub answers both with the pull request.
        let asked = r#"{"data": {"node": {"pullRequest": {"id": "PR_kwDOA1b2c35Rja3q"}, "issue": {"id": "PR_kwDOA1b2c35Rja3q"}}}}"#;
        assert_eq!(subject(asked).as_deref(), Some("PR_kwDOA1b2c35Rja3q"));
        let pull_first =
            r#"{"data": {"node": {"pullRequest": {"id": "PR_x"}, "issue": {"id": "I_x"}}}}"#;
        assert_eq!(subject(pull_first).as_deref(), Some("PR_x"));
        let issue = r#"{"data": {"node": {"pullRequest": null, "issue": {"id": "I_kwDOA1b2c3"}}}}"#;
        assert_eq!(subject(issue).as_deref(), Some("I_kwDOA1b2c3"));
        // A comment gone, or anything but one on a pull request or an issue.
        for gone in [
            r#"{"data": {"node": null}}"#,
            r#"{"data": {"node": {}}}"#,
            r#"{"data": {"node": {"issue": {"id": "x y"}}}}"#,
            "not json",
        ] {
            assert_eq!(subject(gone), None, "{gone}");
        }
        let made = r#"{"data": {"addComment": {"subject": {"id": "PR_kwDOA1b2c35Rja3q"}, "commentEdge": {"node": {"id": "IC_kwDOnew"}}}}}"#;
        assert!(commented(made, "PR_kwDOA1b2c35Rja3q"));
        assert!(!commented(made, "PR_kwDOOther"));
        // No comment made, though the place is right.
        let none = r#"{"data": {"addComment": {"subject": {"id": "PR_kwDOA1b2c35Rja3q"}, "commentEdge": null}}}"#;
        assert!(!commented(none, "PR_kwDOA1b2c35Rja3q"));
        assert!(!commented(
            r#"{"errors": [{"message": "x"}]}"#,
            "PR_kwDOA1b2c35Rja3q"
        ));
    }
}
