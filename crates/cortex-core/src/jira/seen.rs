//! What the bot read of the cards, kept to say on a change's card what it
//! changes: their names, where they stand, the moves they have. Only from
//! where Jira itself puts them in an answer, never from a text someone wrote.

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use super::change::{is_key, name_of};

/// Where an answer lists cards or people.
const HOLDERS: [&str; 8] = [
    "issues", "issue", "nodes", "results", "values", "items", "data", "users",
];
const MAX_DEPTH: usize = 6;

#[derive(Debug, Default)]
pub struct Seen {
    /// The sites' addresses: "acme.atlassian.net".
    pub sites: BTreeSet<String>,
    /// A site's id to its address.
    hosts: HashMap<String, String>,
    cards: HashMap<(String, String), Value>,
    /// Where each move leads, by card and move.
    moves: HashMap<(String, String, String), String>,
    people: HashMap<String, String>,
}

/// The host of an https address, or the text itself when it is one already.
pub fn host_of(text: &str) -> Option<&str> {
    let host = text
        .strip_prefix("https://")
        .unwrap_or(text)
        .split(['/', '?', '#'])
        .next()?;
    let plain = host
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'));
    (plain && host.contains('.') && !host.starts_with('.') && host.len() <= 253).then_some(host)
}

impl Seen {
    /// The answer to a tool that reads, which went through.
    pub fn keep(&mut self, tool: &str, input: &Value, data: &Value) {
        if tool == "getAccessibleAtlassianResources" {
            for site in data.as_array().into_iter().flatten() {
                if let (Some(id), Some(host)) =
                    (site["id"].as_str(), site["url"].as_str().and_then(host_of))
                {
                    self.sites.insert(host.to_owned());
                    self.hosts.insert(id.to_owned(), host.to_owned());
                }
            }
            return;
        }
        let cloud = input["cloudId"].as_str().unwrap_or_default();
        // A site given by its address, and it answered: it is yours.
        if let Some(host) = host_of(cloud) {
            self.sites.insert(host.to_owned());
        }
        let cloud = self.cloud(cloud);
        if let (Some(key), Some(moves)) = (
            input["issueIdOrKey"].as_str().filter(|k| is_key(k)),
            data["transitions"].as_array(),
        ) {
            for one in moves {
                let id = one["id"].as_str().unwrap_or_default();
                let to = one["to"]["name"].as_str().or(one["name"].as_str());
                if let Some(to) = to {
                    self.moves.insert(
                        (cloud.clone(), key.to_owned(), id.to_owned()),
                        to.to_owned(),
                    );
                }
            }
        }
        self.walk(&cloud, data, 0);
    }

    fn walk(&mut self, cloud: &str, data: &Value, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match data {
            Value::Array(all) => all.iter().for_each(|one| self.walk(cloud, one, depth + 1)),
            Value::Object(object) => {
                self.person(data);
                if let Some(key) = data["key"].as_str().filter(|k| is_key(k)) {
                    let fields = if data["fields"].is_object() {
                        &data["fields"]
                    } else {
                        data
                    };
                    for who in ["assignee", "reporter", "creator"] {
                        self.person(&fields[who]);
                    }
                    self.cards
                        .insert((cloud.to_owned(), key.to_owned()), fields.clone());
                }
                for holder in HOLDERS {
                    if let Some(inside) = object.get(holder) {
                        self.walk(cloud, inside, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn person(&mut self, data: &Value) {
        let id = data["accountId"].as_str().or(data["account_id"].as_str());
        let name = data["displayName"].as_str().or(data["name"].as_str());
        if let (Some(id), Some(name)) = (id, name) {
            self.people.insert(id.to_owned(), name.to_owned());
        }
    }

    /// The same site, by its address when that is known.
    fn cloud(&self, cloud: &str) -> String {
        self.hosts
            .get(cloud)
            .map(String::as_str)
            .or_else(|| host_of(cloud))
            .unwrap_or(cloud)
            .to_owned()
    }

    fn card(&self, cloud: &str, key: &str) -> Option<&Value> {
        self.cards.get(&(self.cloud(cloud), key.to_owned()))
    }

    /// A card's field as you would read it; `None` when it was not read.
    pub fn field(&self, cloud: &str, key: &str, field: &str) -> Option<String> {
        let value = self.card(cloud, key)?.get(field)?;
        Some(name_of(value, self))
    }

    pub fn leads_to(&self, cloud: &str, key: &str, id: &str) -> Option<&str> {
        self.moves
            .get(&(self.cloud(cloud), key.to_owned(), id.to_owned()))
            .map(String::as_str)
    }

    pub fn person_named(&self, id: &str) -> Option<&str> {
        self.people.get(id).map(String::as_str)
    }

    /// The card's page, on a site that is yours.
    pub fn page(&self, cloud: &str, key: &str) -> Option<String> {
        let cloud = self.cloud(cloud);
        self.sites
            .contains(&cloud)
            .then(|| format!("https://{cloud}/browse/{key}"))
    }
}
