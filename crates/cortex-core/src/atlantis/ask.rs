//! Asking Atlantis from the island (#163): `atlantis plan` or `atlantis
//! apply` as a comment on the pull request, its words built here from what
//! Ferlo read, never from the page (ADR 0007). Atlantis decides the rest:
//! its rules (approval, mergeable, locks) still stand.

use super::{named_for_atlantis, Plan, Project, Stage};
use crate::github::{is_node_id, GithubSummary};
use serde::Deserialize;
use serde_json::Value;

/// A name or a folder, at most this long, to go in a comment.
const MAX_WORD: usize = 200;

/// What the island may ask Atlantis for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    Plan,
    Apply,
}

/// "atlantis apply -p name", or by its folder (and workspace, unless the
/// default one); `None` when a name could be read as more than one word,
/// or as a flag.
pub(super) fn apply_one(project: &Project) -> Option<String> {
    if project.named {
        return word(&project.name).then(|| format!("atlantis apply -p {}", project.name));
    }
    if !word(&project.dir) || !word(&project.workspace) {
        return None;
    }
    Some(if project.workspace == "default" {
        format!("atlantis apply -d {}", project.dir)
    } else {
        format!("atlantis apply -d {} -w {}", project.dir, project.workspace)
    })
}

/// One word Atlantis reads as it is: letters, digits and `._/-`, never a
/// flag nor a way up a folder.
fn word(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_WORD
        && !name.starts_with('-')
        && !name.split('/').any(|part| part == "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
}

/// Atlantis may plan again: a plan stands, or it or its apply failed.
pub(super) fn can_plan(plan: &Plan) -> bool {
    matches!(
        plan.stage,
        Stage::Planned | Stage::PlanFailed | Stage::ApplyFailed
    )
}

/// Atlantis may apply: planned, or its apply refused (the plan stands); and
/// only a plan whose statuses Atlantis's own account wrote, every one, its
/// numbers being the ones the island asks about.
pub(super) fn can_apply(plan: &Plan) -> bool {
    let stands = plan.stage == Stage::Planned
        || (plan.stage == Stage::ApplyFailed && plan.refused.is_some());
    stands && named_for_atlantis(&plan.author) && !plan.foreign
}

/// The comment that asks for `ask` on this plan, for one project of it
/// (`project`, Atlantis's id for it) or all; `None` when the plan cannot
/// take it: running, applied, locked by another pull request, not
/// Atlantis's own, or that project applied already.
pub fn comment(plan: &Plan, ask: Ask, project: Option<&str>) -> Option<String> {
    match (ask, project) {
        (Ask::Plan, None) if can_plan(plan) => Some("atlantis plan".into()),
        (Ask::Apply, None) if can_apply(plan) => Some("atlantis apply".into()),
        (Ask::Apply, Some(id)) if can_apply(plan) => plan
            .targets
            .iter()
            .find(|t| t.id == id && !t.applied)
            .map(|t| t.command.clone()),
        _ => None,
    }
}

/// Where the comment goes, GitHub's own id for the pull request, and its
/// words: one of the account's open pull requests (its own, or one asking
/// its review) at `url`, with the plan the island showed (`planned_at`).
pub fn place(
    summary: &GithubSummary,
    url: &str,
    planned_at: &str,
    ask: Ask,
    project: Option<&str>,
) -> Option<(String, String)> {
    let pull = summary
        .mine
        .iter()
        .chain(&summary.review_requests)
        .find(|pull| pull.url == url && is_node_id(&pull.node_id))?;
    let plan = pull
        .plan
        .as_ref()
        .filter(|plan| !planned_at.is_empty() && plan.planned_at == planned_at)?;
    Some((pull.node_id.clone(), comment(plan, ask, project)?))
}

/// The pull request's latest plan status, as GitHub has it: read again, as
/// the account, just before its comment goes (`id`, its own id).
pub const LATEST: &str = r#"query($id: ID!) { node(id: $id) { ... on PullRequest { commits(last: 1) { nodes { commit { status { context(name: "atlantis/plan") { createdAt } } } } } } } }"#;

/// Whether GitHub's answer to [`LATEST`] still has the plan the island
/// showed: Ferlo's own read may be seconds old, and `atlantis apply`
/// applies whichever plan is the latest.
pub fn still_latest(response: &str, planned_at: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(response) else {
        return false;
    };
    let at = v.pointer("/data/node/commits/nodes/0/commit/status/context/createdAt");
    !planned_at.is_empty() && at.and_then(Value::as_str) == Some(planned_at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlantis::{Refusal, Target};

    fn project(name: Option<&str>, dir: &str, workspace: &str) -> Project {
        Project {
            name: name.unwrap_or(dir).into(),
            dir: dir.into(),
            workspace: workspace.into(),
            named: name.is_some(),
            ..Project::default()
        }
    }

    fn target(id: &str, applied: bool) -> Target {
        Target {
            label: id.into(),
            id: id.into(),
            command: format!("atlantis apply -p {id}"),
            add: 1,
            change: 0,
            destroy: 0,
            env: None,
            production: false,
            applied,
        }
    }

    fn plan(stage: Stage) -> Plan {
        let mut plan = crate::notices::tests::plan(stage, 1, 0);
        plan.targets = vec![target("iam", false), target("rds", true)];
        plan.author = "atlantis-acme[bot]".into();
        plan
    }

    #[test]
    fn a_project_is_applied_alone_by_its_name_else_by_its_folder_and_workspace() {
        let cases = [
            (
                project(Some("prod_iam"), "envs/prod/iam", "default"),
                Some("atlantis apply -p prod_iam"),
            ),
            (
                project(None, "envs/prod/iam", "default"),
                Some("atlantis apply -d envs/prod/iam"),
            ),
            (
                project(None, "envs/prod/iam", "blue"),
                Some("atlantis apply -d envs/prod/iam -w blue"),
            ),
            (project(None, ".", "default"), Some("atlantis apply -d .")),
            // Never a second word, a flag, a way up, a quote or a new line.
            (project(Some("a b"), "x", "default"), None),
            (project(Some("-w"), "x", "default"), None),
            (project(None, "../etc", "default"), None),
            (project(None, "x", "a;b"), None),
            (project(Some("a`b"), "x", "default"), None),
            (project(Some("a\nb"), "x", "default"), None),
            (project(Some(""), "x", "default"), None),
        ];
        for (project, want) in cases {
            assert_eq!(apply_one(&project).as_deref(), want, "{project:?}");
        }
        assert_eq!(
            apply_one(&project(Some(&"a".repeat(201)), "x", "default")),
            None
        );
    }

    #[test]
    fn only_a_plan_that_can_take_it_gets_a_comment() {
        for stage in [Stage::Planned, Stage::PlanFailed, Stage::ApplyFailed] {
            assert_eq!(
                comment(&plan(stage), Ask::Plan, None).as_deref(),
                Some("atlantis plan")
            );
        }
        for stage in [
            Stage::Planning,
            Stage::Applying,
            Stage::Applied,
            Stage::Locked,
        ] {
            assert_eq!(comment(&plan(stage), Ask::Plan, None), None, "{stage:?}");
            assert_eq!(comment(&plan(stage), Ask::Apply, None), None, "{stage:?}");
        }
        assert_eq!(
            comment(&plan(Stage::Planned), Ask::Apply, None).as_deref(),
            Some("atlantis apply")
        );
        // A failed apply is applied again only when Atlantis refused it: its plan stands.
        assert_eq!(comment(&plan(Stage::ApplyFailed), Ask::Apply, None), None);
        let mut refused = plan(Stage::ApplyFailed);
        refused.refused = Some(Refusal::Approval);
        assert_eq!(
            comment(&refused, Ask::Apply, None).as_deref(),
            Some("atlantis apply")
        );
        // One project: by its id, once; never a plan of one.
        let planned = plan(Stage::Planned);
        assert_eq!(
            comment(&planned, Ask::Apply, Some("iam")).as_deref(),
            Some("atlantis apply -p iam")
        );
        assert_eq!(
            comment(&planned, Ask::Apply, Some("rds")),
            None,
            "applied already"
        );
        assert_eq!(comment(&planned, Ask::Apply, Some("nope")), None);
        assert_eq!(comment(&planned, Ask::Plan, Some("iam")), None);
        // A status anyone who may push wrote: its numbers may lie, never applied.
        let mut forged = plan(Stage::Planned);
        forged.author = "someone".into();
        assert_eq!(comment(&forged, Ask::Apply, None), None);
        assert_eq!(comment(&forged, Ask::Apply, Some("iam")), None);
        assert_eq!(
            comment(&forged, Ask::Plan, None).as_deref(),
            Some("atlantis plan")
        );
    }

    #[test]
    fn a_comment_goes_only_while_the_plan_shown_is_still_the_latest_on_github() {
        let answer = |at: &str| {
            serde_json::json!({"data": {"node": {"commits": {"nodes": [{"commit": {"status": {"context": {"createdAt": at}}}}]}}}})
                .to_string()
        };
        let at = "2026-11-25T10:00:00Z";
        assert!(still_latest(&answer(at), at));
        // Another plan since, none, or not an answer at all: nothing goes.
        assert!(!still_latest(&answer("2026-11-25T10:03:00Z"), at));
        assert!(!still_latest(&answer(""), ""));
        assert!(!still_latest(r#"{"data": {"node": null}}"#, at));
        assert!(!still_latest("not json", at));
    }

    #[test]
    fn a_comment_goes_only_to_the_pull_request_and_plan_the_island_showed() {
        let mut summary = crate::notices::tests::summary();
        let mut pull = crate::notices::tests::pull("mt/infra-live", 812);
        pull.node_id = "PR_kwDOA1b2c35Rja3q".into();
        pull.plan = Some(plan(Stage::Planned));
        let (url, at) = (pull.url.clone(), plan(Stage::Planned).planned_at);
        summary.mine = vec![pull];
        assert_eq!(
            place(&summary, &url, &at, Ask::Apply, None),
            Some(("PR_kwDOA1b2c35Rja3q".into(), "atlantis apply".into()))
        );
        // Another plan since, none shown, another address: nothing goes.
        assert_eq!(
            place(&summary, &url, "2020-01-01T00:00:00Z", Ask::Apply, None),
            None
        );
        assert_eq!(place(&summary, &url, "", Ask::Apply, None), None);
        assert_eq!(
            place(
                &summary,
                "https://github.com/x/y/pull/1",
                &at,
                Ask::Apply,
                None
            ),
            None
        );
        // Without GitHub's own id for it, nor a merged one (not open).
        let mut unknown = summary.clone();
        unknown.mine[0].node_id = String::new();
        assert_eq!(place(&unknown, &url, &at, Ask::Apply, None), None);
        let mut merged = summary.clone();
        merged.merged = std::mem::take(&mut merged.mine);
        assert_eq!(place(&merged, &url, &at, Ask::Apply, None), None);
        // A review request's too: Atlantis decides whether it may.
        let mut asked = summary.clone();
        asked.review_requests = std::mem::take(&mut asked.mine);
        assert_eq!(
            place(&asked, &url, &at, Ask::Plan, None).map(|p| p.1),
            Some("atlantis plan".into())
        );
    }
}
