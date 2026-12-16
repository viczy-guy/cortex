//! A change the bot asks for, read whole: what its card cannot show is
//! refused, so nothing you did not see goes to Jira.

use serde::Serialize;
use serde_json::{json, Value};

use super::seen::Seen;
use super::TOOLS_REFUSED;

/// A text your card shows whole, in characters.
const MAX_TEXT: usize = 8_000;
const MAX_ROWS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Comment,
    Move,
    Edit,
    Create,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Move => "move",
            Self::Edit => "edit",
            Self::Create => "create",
        }
    }
}

/// A field, as it is (when it was read) and as it would be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// As Jira names it; empty for where the card stands.
    pub name: String,
    pub before: Option<String>,
    /// Empty: cleared.
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    #[serde(skip)]
    pub(super) tool: String,
    /// What goes to Jira, exactly.
    #[serde(skip)]
    pub(super) input: Value,
    /// Its call, once made.
    #[serde(skip)]
    pub(super) call: Option<String>,
    pub kind: Kind,
    /// The site it goes to, when you have more than one.
    pub site: Option<String>,
    /// The card, or the project of a new one.
    pub key: String,
    /// The card's name, when it was read; a new one's.
    pub title: String,
    pub url: Option<String>,
    /// The comment, or a new card's description.
    pub text: Option<String>,
    pub rows: Vec<Row>,
    /// Whether it went through; `None` until it answers.
    pub made: Option<bool>,
}

impl Change {
    pub(super) fn same(&self, other: &Change) -> bool {
        self.tool == other.tool && self.input == other.input
    }

    /// The same tool on the same card: it is this one it means.
    pub(super) fn asked_by(&self, tool: &str, input: &Value) -> bool {
        let key = |v: &Value| {
            v["issueIdOrKey"]
                .as_str()
                .or(v["projectKey"].as_str())
                .map(str::to_owned)
        };
        self.tool == tool && key(&self.input) == key(input)
    }

    /// The comment as you left it; `None` when it cannot go.
    pub(super) fn rewrite(&mut self, text: &str) -> Option<()> {
        let text = text.trim();
        if self.kind != Kind::Comment || text.is_empty() || !showable(text) {
            return None;
        }
        self.input["commentBody"] = json!(text);
        self.text = Some(text.to_owned());
        Some(())
    }
}

/// "PROJ-12".
pub fn is_key(text: &str) -> bool {
    text.len() <= 60
        && text.split_once('-').is_some_and(|(project, number)| {
            is_project(project) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
        })
}

fn is_project(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_uppercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Short enough to be read, and with nothing that makes it read another way
/// than it is (the marks that turn the direction of a text).
fn showable(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT
        && !text
            .chars()
            .any(|c| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

/// A field's value as it goes: its name only when it is all there is, for
/// what is beside a name may say something else.
pub fn words_of(value: &Value, seen: &Seen) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(all) => all
            .iter()
            .map(|one| words_of(one, seen))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(object) => {
            let only = object.iter().next().filter(|_| object.len() == 1);
            match only.and_then(|(key, one)| Some((key.as_str(), one.as_str()?))) {
                Some(("accountId" | "id", id)) if seen.person_named(id).is_some() => {
                    seen.person_named(id).unwrap_or_default().to_owned()
                }
                Some(("displayName" | "name" | "value" | "key", name)) => name.to_owned(),
                _ => value.to_string(),
            }
        }
        other => other.to_string(),
    }
}

/// Who: by the account, also when it comes alone.
fn person_words(value: &Value, seen: &Seen) -> String {
    match value.as_str() {
        Some(id) => seen.person_named(id).unwrap_or(id).to_owned(),
        None => words_of(value, seen),
    }
}

/// A field as it is, in a word: only to compare, so its name is enough.
pub fn name_of(value: &Value, seen: &Seen) -> String {
    ["displayName", "name", "value"]
        .iter()
        .find_map(|k| value[*k].as_str())
        .map_or_else(|| words_of(value, seen), str::to_owned)
}

/// What goes along with every call and changes nothing.
const QUIET: [&str; 4] = [
    "cloudId",
    "actionSource",
    "responseContentFormat",
    "contentFormat",
];

/// The change `tool` would make with `input`, or why not, for the bot.
pub fn read_change(tool: &str, input: &Value, seen: &Seen) -> Result<Change, String> {
    let mut input = input.clone();
    let Some(object) = input.as_object_mut() else {
        return Err("No input.".into());
    };
    let known: &[&str] = match tool {
        "addCommentToJiraIssue" | "addOrEditJiraIssueComment" => &["issueIdOrKey", "commentBody"],
        "transitionJiraIssue" => &["issueIdOrKey", "transition", "targetStatus"],
        "editJiraIssue" => &["issueIdOrKey", "fields", "assignee"],
        "createJiraIssue" => &[
            "projectKey",
            "issueTypeName",
            "issueType",
            "summary",
            "description",
            "additional_fields",
            "assignee_account_id",
            "fields",
            "assignee",
            "labels",
            "parent",
            "priority",
        ],
        _ => return Err(TOOLS_REFUSED.into()),
    };
    object.retain(|_, value| !value.is_null());
    if let Some(other) = object
        .keys()
        .find(|k| !known.contains(&k.as_str()) && !QUIET.contains(&k.as_str()))
    {
        return Err(format!(
            "Not noted: Ferlo cannot show the person \"{other}\". Ask again without it, or tell them it is not possible here."
        ));
    }
    if object.get("contentFormat").is_some_and(|f| f != "markdown") {
        return Err("Not noted: write it in Markdown (contentFormat \"markdown\").".into());
    }
    // Said, since each tool has its own when it is not.
    if tool != "transitionJiraIssue" {
        object.insert("contentFormat".into(), json!("markdown"));
    }
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
    let cloud = text("cloudId");
    let Some(site) = seen.site(&cloud) else {
        return Err("Not noted: call getAccessibleAtlassianResources, then ask again with the cloudId of one of those sites.".into());
    };
    let mut change = if tool == "createJiraIssue" {
        created(tool, &input, seen)?
    } else {
        let key = text("issueIdOrKey");
        if !is_key(&key) {
            return Err("Not noted: give the issue by its key, such as PROJ-123.".into());
        }
        let mut change = Change {
            tool: tool.to_owned(),
            call: None,
            kind: Kind::Comment,
            title: seen.field(&cloud, &key, "summary").unwrap_or_default(),
            url: seen.page(&cloud, &key),
            text: None,
            rows: Vec::new(),
            made: None,
            site: None,
            key: key.clone(),
            input: input.clone(),
        };
        match tool {
            "transitionJiraIssue" => {
                change.kind = Kind::Move;
                change.rows = vec![Row {
                    name: String::new(),
                    before: seen.field(&cloud, &key, "status"),
                    after: leads_to(&input, seen, &cloud, &key)?,
                }];
            }
            "editJiraIssue" => {
                change.kind = Kind::Edit;
                change.rows = rows_of(&input["fields"], seen, |name| {
                    seen.field(&cloud, &key, name)
                })?;
                if let Some(who) = input.get("assignee") {
                    change.rows.push(Row {
                        name: "assignee".into(),
                        before: seen.field(&cloud, &key, "assignee"),
                        after: person_words(who, seen),
                    });
                }
                if change.rows.is_empty() {
                    return Err("Not noted: no field to change.".into());
                }
            }
            _ => {
                let body = text("commentBody");
                if body.trim().is_empty() {
                    return Err("Not noted: the comment is empty.".into());
                }
                change.text = Some(body);
            }
        }
        change
    };
    if seen.sites.len() > 1 {
        change.site = Some(site);
    }
    let shown = change
        .text
        .iter()
        .chain(change.rows.iter().flat_map(|r| [&r.name, &r.after]))
        .chain([&change.title]);
    if change.rows.len() > MAX_ROWS || !shown.into_iter().all(|text| showable(text)) {
        return Err(
            "Not noted: too much for the person to read at once. Make it shorter, in plain text."
                .into(),
        );
    }
    Ok(change)
}

/// Where a move leads: the state's name, never a number only.
fn leads_to(input: &Value, seen: &Seen, cloud: &str, key: &str) -> Result<String, String> {
    const READ_FIRST: &str =
        "Not noted: read the issue's transitions first, then ask again with the id of one of them, or with targetStatus and the status's name.";
    let to = match (input.get("transition"), input.get("targetStatus")) {
        (Some(by), None) => by,
        (None, Some(to)) => {
            if let (Some(name), 1) = (to["name"].as_str(), to.as_object().map_or(0, |o| o.len())) {
                return Ok(name.to_owned());
            }
            to
        }
        _ => return Err(READ_FIRST.into()),
    };
    to["id"]
        .as_str()
        .filter(|_| to.as_object().is_some_and(|o| o.len() == 1))
        .and_then(|id| seen.leads_to(cloud, key, id))
        .map(str::to_owned)
        .ok_or_else(|| READ_FIRST.into())
}

/// Fields to set: an object by name, or a list of `{name, value}`.
fn rows_of(
    fields: &Value,
    seen: &Seen,
    before: impl Fn(&str) -> Option<String>,
) -> Result<Vec<Row>, String> {
    let row = |name: &str, value: &Value| Row {
        name: name.to_owned(),
        before: before(name),
        after: words_of(value, seen),
    };
    match fields {
        Value::Null => Ok(Vec::new()),
        Value::Object(object) => Ok(object.iter().map(|(name, v)| row(name, v)).collect()),
        Value::Array(list) => list
            .iter()
            .map(|one| {
                let name = ["name", "id", "key"].iter().find_map(|k| one[*k].as_str());
                match (name, one.as_object().map(serde_json::Map::len)) {
                    (Some(name), Some(2)) if one.get("value").is_some() => {
                        Ok(row(name, &one["value"]))
                    }
                    _ => Err("Not noted: give each field as a name and a value.".to_owned()),
                }
            })
            .collect(),
        _ => Err("Not noted: the fields could not be read.".into()),
    }
}

/// A new card: everything it would have.
fn created(tool: &str, input: &Value, seen: &Seen) -> Result<Change, String> {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
    let project = text("projectKey");
    let title = text("summary");
    if !is_project(&project) || title.trim().is_empty() {
        return Err("Not noted: a new issue needs its project's key and a summary.".into());
    }
    if input.get("description").is_some_and(|d| !d.is_string()) {
        return Err("Not noted: write the description as a Markdown text.".into());
    }
    let mut rows = Vec::new();
    for (field, name) in [
        ("issueTypeName", "issuetype"),
        ("issueType", "issuetype"),
        ("assignee_account_id", "assignee"),
        ("assignee", "assignee"),
        ("parent", "parent"),
        ("priority", "priority"),
        ("labels", "labels"),
    ] {
        if let Some(value) = input.get(field) {
            rows.push(Row {
                name: name.into(),
                before: None,
                after: if name == "assignee" {
                    person_words(value, seen)
                } else {
                    words_of(value, seen)
                },
            });
        }
    }
    for fields in ["additional_fields", "fields"] {
        rows.extend(rows_of(&input[fields], seen, |_| None)?);
    }
    Ok(Change {
        tool: tool.to_owned(),
        input: input.clone(),
        call: None,
        kind: Kind::Create,
        key: project,
        title,
        url: None,
        site: None,
        text: Some(text("description")).filter(|d| !d.trim().is_empty()),
        rows,
        made: None,
    })
}
