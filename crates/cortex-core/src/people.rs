//! Who may tell you (#308): for each person or robot, whether the pull
//! requests they open tell you, only stand in the list, or hide. Anyone not
//! chosen yet follows the choice for new people, or for new robots.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::github::{is_valid_login, GithubSummary, PullRequest};
use crate::notices::{notices, watched, Notice, NoticeKind};

/// People and robots chosen, at most.
pub const MAX_CHOSEN: usize = 200;
pub const MAX_NAME_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    /// On the island, with its sound, counted.
    #[default]
    Notify,
    /// In PRs only: no notice, no sound, not counted.
    List,
    /// Out of sight, under "Hidden".
    Hide,
}

/// GitHub may have a person and a robot by the same login: they are two.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub bot: bool,
    pub tell: Tell,
}

impl Person {
    fn is(&self, login: &str, bot: bool) -> bool {
        self.bot == bot && self.login.eq_ignore_ascii_case(login)
    }

    /// A login GitHub allows, and a name on one short line.
    fn checked(mut self) -> Option<Self> {
        self.name = self.name.as_deref().and_then(person_name);
        is_valid_login(&self.login).then_some(self)
    }
}

/// A person's name as GitHub has it, on one line, cut; none when empty.
pub fn person_name(name: &str) -> Option<String> {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    (!clean.is_empty()).then(|| crate::session::truncate(clean, MAX_NAME_CHARS))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct People {
    /// Whoever is not chosen yet: people, never hidden, and robots.
    pub new_people: Tell,
    pub new_bots: Tell,
    pub chosen: Vec<Person>,
}

impl Default for People {
    /// People tell you, as always; a robot only stands in the list.
    fn default() -> Self {
        Self {
            new_people: Tell::Notify,
            new_bots: Tell::List,
            chosen: Vec::new(),
        }
    }
}

impl People {
    /// What was kept, each piece checked: a broken one is left out, never the rest.
    pub fn from_json(v: &Value) -> Self {
        let tell = |key: &str| serde_json::from_value::<Tell>(v[key].clone()).ok();
        let mut people = Self::default();
        if let Some(tell) = tell("new_people") {
            people.set_new(false, tell);
        }
        if let Some(tell) = tell("new_bots") {
            people.set_new(true, tell);
        }
        for person in v["chosen"].as_array().into_iter().flatten() {
            if let Ok(person) = serde_json::from_value::<Person>(person.clone()) {
                people.set(person);
            }
        }
        people
    }

    /// Whether whoever comes next tells you. New people are never hidden:
    /// nobody's first request may go unseen.
    pub fn set_new(&mut self, bots: bool, tell: Tell) {
        if bots {
            self.new_bots = tell;
        } else if tell != Tell::Hide {
            self.new_people = tell;
        }
    }

    /// The choice for one of them; false when it cannot be kept.
    pub fn set(&mut self, person: Person) -> bool {
        let Some(mut person) = person.checked() else {
            return false;
        };
        if let Some(kept) = self
            .chosen
            .iter_mut()
            .find(|kept| kept.is(&person.login, person.bot))
        {
            person.name = person.name.or(kept.name.take());
            *kept = person;
            return true;
        }
        let room = self.chosen.len() < MAX_CHOSEN;
        if room {
            self.chosen.push(person);
        }
        room
    }

    fn chosen(&self, login: &str, bot: bool) -> Option<Tell> {
        let person = self.chosen.iter().find(|p| p.is(login, bot))?;
        Some(person.tell)
    }

    fn of(&self, pull: &PullRequest) -> Tell {
        let new = if pull.author_bot {
            self.new_bots
        } else {
            self.new_people
        };
        pull.author
            .as_deref()
            .and_then(|login| self.chosen(login, pull.author_bot))
            .unwrap_or(new)
    }
}

/// What an account tells, as the user chose of each person: the notices, the
/// lists without the hidden ones, the Atlantis tab. Run again on the same
/// answer, it starts over from all GitHub sent: a choice shows at once.
///
/// What was said to the user always tells: a mention, changes asked, an
/// approval, an assignment. Their own pull requests are never touched.
pub fn apply(summary: &mut GithubSummary, people: &People) {
    let hidden = std::mem::take(&mut summary.hidden);
    summary.review_requests_total += hidden.len() as u32;
    summary.review_requests.extend(hidden);
    let merged = std::mem::take(&mut summary.hidden_merged);
    summary.approved_merged.extend(merged);
    for pull in summary
        .review_requests
        .iter_mut()
        .chain(&mut summary.approved_merged)
    {
        pull.tell = people.of(pull);
    }
    // As GitHub lists them, however many times they moved.
    let newest = |a: &PullRequest, b: &PullRequest| b.updated_at.cmp(&a.updated_at);
    summary.review_requests.sort_by(newest);
    summary.approved_merged.sort_by(newest);

    let (told, hushed): (Vec<Notice>, Vec<Notice>) = notices(summary)
        .into_iter()
        .partition(|notice| tells(notice, summary, people));
    summary.notices = told;
    summary.hushed = hushed.into_iter().map(|notice| notice.key).collect();

    let hide = |pulls: &mut Vec<PullRequest>| -> Vec<PullRequest> {
        let (hidden, shown) = std::mem::take(pulls)
            .into_iter()
            .partition(|pull| pull.tell == Tell::Hide);
        *pulls = shown;
        hidden
    };
    summary.hidden = hide(&mut summary.review_requests);
    summary.hidden_merged = hide(&mut summary.approved_merged);
    summary.review_requests_total = summary
        .review_requests_total
        .saturating_sub(summary.hidden.len() as u32);
    summary.atlantis = watched(summary);
}

fn tells(notice: &Notice, summary: &GithubSummary, people: &People) -> bool {
    let among = |pulls: &[PullRequest]| {
        pulls
            .iter()
            .find(|pull| pull.url == notice.url)
            .is_none_or(|pull| pull.tell == Tell::Notify)
    };
    match notice.kind {
        NoticeKind::Review | NoticeKind::PlanDestroys | NoticeKind::PlanFailed => {
            among(&summary.review_requests)
        }
        NoticeKind::Merged | NoticeKind::MergedUnapplied => among(&summary.approved_merged),
        // On your own pull requests: only whoever you chose yourself is quiet.
        NoticeKind::Comment => {
            let by = notice.by.as_deref().unwrap_or_default();
            people.chosen(by, false).unwrap_or_default() == Tell::Notify
        }
        _ => true,
    }
}

/// Repositories asked about, and people each brings.
const MAX_FIND_REPOS: usize = 8;
const FIND_PER_REPO: usize = 8;
const MAX_FOUND: usize = 12;
const MAX_FIND_CHARS: usize = 60;

/// Someone GitHub found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What was typed, as GitHub searches it: without the "@", two characters at
/// least.
pub fn find_words(typed: &str) -> Option<String> {
    let words: String = typed.chars().filter(|c| !c.is_control()).collect();
    let words = words.trim().trim_start_matches('@').trim();
    (2..=MAX_FIND_CHARS)
        .contains(&words.chars().count())
        .then(|| words.to_owned())
}

/// The repositories of the pull requests in sight: where people are looked for.
pub fn find_repos(summary: &GithubSummary) -> Vec<String> {
    let mut seen = BTreeSet::new();
    summary
        .review_requests
        .iter()
        .chain(&summary.mine)
        .chain(&summary.hidden)
        .chain(&summary.approved_merged)
        .chain(&summary.merged)
        .map(|pull| pull.repo.clone())
        .filter(|repo| crate::notices::is_repo_name(repo) && seen.insert(repo.to_lowercase()))
        .take(MAX_FIND_REPOS)
        .collect()
}

/// One GraphQL request for who takes part in `count` repositories, by name
/// or login: the words and the repositories go as variables (`q`, `o0`,
/// `n0`…), never pasted into it.
pub fn find_query(count: usize) -> String {
    let vars: String = (0..count)
        .map(|i| format!(", $o{i}: String!, $n{i}: String!"))
        .collect();
    let fields: String = (0..count)
        .map(|i| {
            format!(
                " r{i}: repository(owner: $o{i}, name: $n{i}) {{ mentionableUsers(query: $q, first: {FIND_PER_REPO}) {{ nodes {{ login name }} }} }}"
            )
        })
        .collect();
    format!("query($q: String!{vars}) {{{fields} }}")
}

/// Who GitHub found, each once, in the repositories' order.
pub fn parse_found(json: &str) -> Option<Vec<Found>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let repos = v.get("data")?.as_object()?;
    let mut found: Vec<Found> = Vec::new();
    let people = (0..MAX_FIND_REPOS)
        .filter_map(|i| repos.get(&format!("r{i}")))
        .filter_map(|repo| repo.pointer("/mentionableUsers/nodes")?.as_array())
        .flatten();
    for person in people {
        let Some(login) = person["login"].as_str().filter(|l| is_valid_login(l)) else {
            continue;
        };
        if found.len() < MAX_FOUND && !found.iter().any(|f| f.login.eq_ignore_ascii_case(login)) {
            found.push(Found {
                login: login.into(),
                name: person["name"].as_str().and_then(person_name),
            });
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notices::tests::{pull, summary};
    use serde_json::json;

    fn by(login: &str, bot: bool, number: u64) -> PullRequest {
        let mut pull = pull("acme/api", number);
        pull.author = Some(login.into());
        pull.author_bot = bot;
        pull.updated_at = format!("2026-12-16T10:00:{number:02}Z");
        pull
    }

    fn person(login: &str, bot: bool, tell: Tell) -> Person {
        Person {
            login: login.into(),
            name: None,
            bot,
            tell,
        }
    }

    fn asked(pulls: Vec<PullRequest>) -> GithubSummary {
        let total = pulls.len() as u32;
        GithubSummary {
            review_requests: pulls,
            review_requests_total: total,
            ..summary()
        }
    }

    fn numbers(pulls: &[PullRequest]) -> Vec<u64> {
        pulls.iter().map(|pull| pull.number).collect()
    }

    #[test]
    fn a_person_tells_and_a_new_robot_only_stands_in_the_list() {
        let mut s = asked(vec![by("ana", false, 2), by("dependabot", true, 1)]);
        apply(&mut s, &People::default());
        assert_eq!(numbers(&s.review_requests), [2, 1]);
        assert_eq!(s.notices.len(), 1);
        assert_eq!(s.notices[0].number, 2);
        assert_eq!(s.hushed.len(), 1);
        assert!(s.hidden.is_empty());
    }

    #[test]
    fn a_hidden_one_leaves_the_list_and_the_count_and_comes_back_whole() {
        let mut s = asked(vec![by("ana", false, 3), by("Bruno", false, 2)]);
        s.review_requests_total = 30;
        let mut people = People::default();
        assert!(people.set(person("bruno", false, Tell::Hide)));
        for _ in 0..3 {
            apply(&mut s, &people);
            assert_eq!(numbers(&s.review_requests), [3]);
            assert_eq!(numbers(&s.hidden), [2]);
            assert_eq!(s.review_requests_total, 29);
            assert_eq!(s.notices.len(), 1);
        }
        assert!(people.set(person("bruno", false, Tell::Notify)));
        apply(&mut s, &people);
        assert_eq!(numbers(&s.review_requests), [3, 2]);
        assert_eq!((s.review_requests_total, s.notices.len()), (30, 2));
        assert!(s.hidden.is_empty() && s.hushed.is_empty());
    }

    #[test]
    fn only_the_ones_you_choose_when_new_people_stay_in_the_list() {
        let mut people = People::default();
        people.set_new(false, Tell::List);
        people.set(person("ana", false, Tell::Notify));
        let mut s = asked(vec![by("ana", false, 2), by("bruno", false, 1)]);
        apply(&mut s, &people);
        assert_eq!(s.notices.iter().map(|n| n.number).collect::<Vec<_>>(), [2]);
        // Nobody new is ever hidden.
        people.set_new(false, Tell::Hide);
        assert_eq!(people.new_people, Tell::List);
    }

    #[test]
    fn a_person_and_a_robot_by_one_login_are_two() {
        let mut people = People::default();
        people.set(person("cursor", true, Tell::Hide));
        let mut s = asked(vec![by("cursor", false, 2), by("cursor", true, 1)]);
        apply(&mut s, &people);
        assert_eq!(numbers(&s.review_requests), [2]);
        assert_eq!(numbers(&s.hidden), [1]);
    }

    #[test]
    fn your_own_pull_requests_are_never_touched() {
        let mut own = by("dependabot", true, 1);
        own.checks = crate::github::Checks::Failing;
        let mut s = asked(Vec::new());
        s.mine = vec![own];
        let mut people = People::default();
        people.set(person("dependabot", true, Tell::Hide));
        apply(&mut s, &people);
        assert_eq!(numbers(&s.mine), [1]);
        assert_eq!(s.notices.len(), 1);
    }

    #[test]
    fn one_you_approved_and_merged_follows_its_author() {
        let mut merged = by("release-bot", true, 4);
        merged.merged_at = Some("1970-01-01T00:00:00Z".into());
        merged.you_approved = true;
        let mut s = asked(Vec::new());
        s.approved_merged = vec![merged];
        let mut people = People::default();
        people.set_new(true, Tell::Notify);
        apply(&mut s, &people);
        assert_eq!((s.notices.len(), s.approved_merged.len()), (1, 1));
        people.set_new(true, Tell::List);
        apply(&mut s, &people);
        assert_eq!((s.notices.len(), s.approved_merged.len()), (0, 1));
        people.set_new(true, Tell::Hide);
        apply(&mut s, &people);
        assert_eq!((s.hidden_merged.len(), s.approved_merged.len()), (1, 0));
        assert!(s.hidden.is_empty());
    }

    #[test]
    fn the_choices_round_trip_and_a_broken_piece_costs_only_itself() {
        let mut people = People::default();
        people.set_new(false, Tell::List);
        people.set(Person {
            name: Some("Ana Souza".into()),
            ..person("ana", false, Tell::Hide)
        });
        let json = serde_json::to_value(&people).unwrap();
        assert_eq!(People::from_json(&json), people);
        assert_eq!(People::from_json(&Value::Null), People::default());
        let odd = People::from_json(&json!({
            "new_people": "hide", "new_bots": "loud",
            "chosen": [
                {"login": "-x", "tell": "list"},
                {"login": "bo", "tell": "shout"},
                {"login": "cy", "name": "\n", "tell": "list"},
                7
            ]
        }));
        assert_eq!(odd.new_people, Tell::Notify);
        assert_eq!(odd.new_bots, Tell::List);
        assert_eq!(odd.chosen, [person("cy", false, Tell::List)]);
    }

    #[test]
    fn a_choice_made_again_replaces_and_keeps_the_name() {
        let mut people = People::default();
        people.set(Person {
            name: Some("Ana".into()),
            ..person("ana", false, Tell::List)
        });
        people.set(person("ANA", false, Tell::Notify));
        assert_eq!(people.chosen.len(), 1);
        assert_eq!(people.chosen[0].name.as_deref(), Some("Ana"));
        assert_eq!(people.chosen[0].tell, Tell::Notify);
        for i in 0..MAX_CHOSEN {
            people.set(person(&format!("p{i}"), false, Tell::List));
        }
        assert_eq!(people.chosen.len(), MAX_CHOSEN);
        assert!(!people.set(person("one-more", false, Tell::List)));
        assert!(people.set(person("p1", false, Tell::Hide)));
    }

    #[test]
    fn a_search_sends_its_words_as_variables_and_reads_each_person_once() {
        assert_eq!(find_words(" @ana "), Some("ana".into()));
        assert_eq!(find_words("@a"), None);
        assert_eq!(find_words(&"a".repeat(61)), None);
        let query = find_query(2);
        assert!(query.starts_with("query($q: String!, $o0: String!, $n0: String!, $o1"));
        assert!(!query.contains("ana"));
        let found = parse_found(
            &json!({"data": {
                "r0": {"mentionableUsers": {"nodes": [{"login": "ana", "name": "Ana Souza"}, {"login": "-x"}]}},
                "r1": null,
                "r2": {"mentionableUsers": {"nodes": [{"login": "Ana", "name": ""}, {"login": "anabel", "name": null}]}}
            }})
            .to_string(),
        )
        .unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name.as_deref(), Some("Ana Souza"));
        assert_eq!((found[1].login.as_str(), &found[1].name), ("anabel", &None));
        assert_eq!(parse_found("{}"), None);
    }

    #[test]
    fn people_are_looked_for_in_the_repositories_in_sight() {
        let mut s = asked(vec![by("ana", false, 1), by("ana", false, 2)]);
        s.mine = vec![pull("acme/web", 3), pull("ACME/api", 4)];
        assert_eq!(find_repos(&s), ["acme/api", "acme/web"]);
    }
}
