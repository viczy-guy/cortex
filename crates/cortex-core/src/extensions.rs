//! What each agent has installed (#227): its plugins, skills and subagents,
//! by name and what for. Pure: the app hands in what Claude Code answered and
//! the few files of the Codex's it reads. Only shown: Ferlo installs, removes
//! or changes nothing, and never keeps an item's settings.

use serde::Serialize;
use serde_json::Value;

/// Items listed per group, at most.
pub const MAX_ITEMS: usize = 200;
const MAX_NAME: usize = 80;
const MAX_ABOUT: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub name: String,
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plugin {
    pub name: String,
    pub about: String,
    /// Its skills' names.
    pub skills: Vec<String>,
}

/// One agent's: plugins, its own skills, subagents, and the commands that
/// come with it (Claude Code's).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Extensions {
    pub plugins: Vec<Plugin>,
    pub skills: Vec<Item>,
    pub agents: Vec<Item>,
    pub builtin: Vec<String>,
}

/// From Claude Code's answer to `initialize`: its commands (a plugin's as
/// `plugin:skill`, its own marked `builtin`) and its agents. A plugin's
/// description starts with its name in brackets: dropped.
pub fn claude_extensions(initialize: &Value) -> Extensions {
    let mut out = Extensions::default();
    let list = |key: &str| {
        initialize
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    for command in list("commands") {
        let Some(name) = command.get("name").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let raw = command
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if command.get("builtin").and_then(Value::as_bool) == Some(true) {
            if out.builtin.len() < MAX_ITEMS {
                out.builtin.push(cap(name, MAX_NAME));
            }
            continue;
        }
        // A plugin's command is `plugin:skill`, its description starting with
        // the plugin in brackets; another name with a colon (an MCP prompt, a
        // folder's skill) is a skill.
        let of_plugin = name
            .split_once(':')
            .filter(|(plugin, _)| !plugin.is_empty() && raw.starts_with(&format!("({plugin})")));
        let Some((plugin, skill)) = of_plugin else {
            if out.skills.len() < MAX_ITEMS {
                out.skills.push(Item {
                    name: cap(name, MAX_NAME),
                    about: about_of(raw),
                });
            }
            continue;
        };
        let about = about_of(raw.strip_prefix(&format!("({plugin})")).unwrap_or(raw));
        // What the plugin is for: the skill named as it says it; another
        // skill's text would speak for the whole plugin.
        let names_it = skill == plugin;
        let plugin = cap(plugin, MAX_NAME);
        match out.plugins.iter().position(|p| p.name == plugin) {
            Some(at) => {
                let known = &mut out.plugins[at];
                if known.skills.len() < MAX_ITEMS {
                    known.skills.push(cap(skill, MAX_NAME));
                }
                if names_it {
                    known.about = about;
                }
            }
            None if out.plugins.len() < MAX_ITEMS => out.plugins.push(Plugin {
                name: plugin,
                about: if names_it { about } else { String::new() },
                skills: vec![cap(skill, MAX_NAME)],
            }),
            None => {}
        }
    }
    for agent in list("agents") {
        let Some(name) = agent
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        if out.agents.len() < MAX_ITEMS {
            out.agents.push(Item {
                name: cap(name, MAX_NAME),
                about: about_of(
                    agent
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                ),
            });
        }
    }
    out
}

/// A `SKILL.md`'s front matter (between its first two `---` lines): its
/// `name` and `description`. `None` without a name.
pub fn skill_front_matter(text: &str) -> Option<Item> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut block: Vec<&str> = Vec::new();
    let mut closed = false;
    for line in lines {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        block.push(line);
    }
    // Not closed: what follows may be the body's own examples.
    if !closed {
        return None;
    }
    let (mut name, mut about) = (None, String::new());
    let mut at = 0;
    while at < block.len() {
        let line = block[at];
        at += 1;
        if let Some(value) = line.strip_prefix("name:") {
            name = Some(unquote(value));
        } else if let Some(value) = line.strip_prefix("description:") {
            let value = value.trim();
            if matches!(value, ">" | ">-" | ">+" | "|" | "|-" | "|+") {
                // A folded or literal block: its indented lines.
                let mut parts = Vec::new();
                while at < block.len()
                    && (block[at].starts_with(' ')
                        || block[at].starts_with('\t')
                        || block[at].trim().is_empty())
                {
                    parts.push(block[at].trim());
                    at += 1;
                }
                about = parts.join(" ");
            } else {
                // A plain value may go on over indented lines, or start under its key.
                let mut parts = vec![unquote(value)];
                while at < block.len()
                    && (block[at].starts_with(' ') || block[at].starts_with('\t'))
                    && !block[at].trim().is_empty()
                {
                    parts.push(block[at].trim().to_owned());
                    at += 1;
                }
                about = parts.join(" ").trim().to_owned();
            }
        }
    }
    let name = name.filter(|n| !n.is_empty())?;
    Some(Item {
        name: cap(&name, MAX_NAME),
        about: about_of(&about),
    })
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        value[1..value.len() - 1].trim()
    } else {
        value
    }
    .to_owned()
}

/// The plugins the Codex's `config.toml` turns on, as (name, marketplace):
/// its `[plugins."name@marketplace"]` tables without `enabled = false`.
/// Nothing else of the file is read.
pub fn codex_plugins(config: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String, bool)> = Vec::new();
    let mut current: Option<usize> = None;
    let mut open: Option<&str> = None;
    for line in config.lines() {
        // Inside a multi-line string (an MCP server's environment, say): its
        // lines are text, never a table.
        if let Some(quote) = open {
            if line.matches(quote).count() % 2 == 1 {
                open = None;
            }
            continue;
        }
        for quote in ["\"\"\"", "'''"] {
            if line.matches(quote).count() % 2 == 1 {
                open = Some(quote);
            }
        }
        // A string opened here belongs to the table it is in.
        if open.is_some() {
            continue;
        }
        let line = line.trim();
        if line.starts_with('[') {
            current = None;
            // `[ plugins."name@market" ] # a comment`: what is between the brackets.
            let Some(head) = line
                .strip_prefix('[')
                .and_then(|l| l.split_once(']'))
                .map(|(inside, _)| inside.trim())
            else {
                continue;
            };
            let inner = head
                .strip_prefix("plugins.\"")
                .and_then(|l| l.strip_suffix('"'))
                .or_else(|| {
                    head.strip_prefix("plugins.'")
                        .and_then(|l| l.strip_suffix('\''))
                });
            let Some((name, market)) = inner.and_then(|i| i.split_once('@')) else {
                continue;
            };
            if is_plain(name) && is_plain(market) && out.len() < MAX_ITEMS {
                out.push((name.to_owned(), market.to_owned(), true));
                current = Some(out.len() - 1);
            }
        } else if let Some(at) = current {
            // `enabled` itself, not `enabled_tools`.
            let key = line.split_once('=').map(|(key, _)| key.trim());
            if let Some(value) = line
                .strip_prefix("enabled")
                .filter(|_| key == Some("enabled"))
            {
                let value = value
                    .trim_start()
                    .strip_prefix('=')
                    .map(|v| v.split('#').next().unwrap_or("").trim());
                out[at].2 = value != Some("false");
            }
        }
    }
    out.into_iter()
        .filter(|(_, _, on)| *on)
        .map(|(name, market, _)| (name, market))
        .collect()
}

/// A name that can be a folder's: letters, digits, `.`, `_` and `-`, no `..`.
pub fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A Codex plugin's manifest (`.codex-plugin/plugin.json`): what it is for.
pub fn plugin_about(manifest: &str) -> String {
    serde_json::from_str::<Value>(manifest)
        .ok()
        .and_then(|v| v.get("description").and_then(Value::as_str).map(about_of))
        .unwrap_or_default()
}

/// What an item is for: its first paragraph, on one line.
fn about_of(text: &str) -> String {
    let first = text.trim().split("\n\n").next().unwrap_or("");
    cap(
        &first.split_whitespace().collect::<Vec<_>>().join(" "),
        MAX_ABOUT,
    )
}

fn cap(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_codes_answer_gives_plugins_skills_agents_and_its_own_commands() {
        let answer = serde_json::json!({
            "commands": [
                {"name": "review", "description": "Review a PR", "builtin": true},
                {"name": "ponytail:ponytail", "description": "(ponytail) Lazy senior dev mode.\n\nMore."},
                {"name": "ponytail:ponytail-audit", "description": "(ponytail) Audit."},
                {"name": "docx", "description": "Word documents"},
                {"name": "  ", "description": "nameless"},
                {"description": "no name"}
            ],
            "agents": [{"name": "Explore", "description": "Read-only search"}, {"name": ""}]
        });
        let ext = claude_extensions(&answer);
        assert_eq!(ext.builtin, ["review"]);
        assert_eq!(ext.plugins.len(), 1);
        assert_eq!(ext.plugins[0].name, "ponytail");
        assert_eq!(ext.plugins[0].about, "Lazy senior dev mode.");
        assert_eq!(ext.plugins[0].skills, ["ponytail", "ponytail-audit"]);
        assert_eq!(
            ext.skills,
            [Item {
                name: "docx".into(),
                about: "Word documents".into()
            }]
        );
        assert_eq!(
            ext.agents,
            [Item {
                name: "Explore".into(),
                about: "Read-only search".into()
            }]
        );
        assert_eq!(claude_extensions(&Value::Null), Extensions::default());
    }

    #[test]
    fn a_skill_says_its_name_and_what_for_in_its_front_matter() {
        let text = "---\nname: terragrunt-devops-mt\ndescription: \"Use esta skill para Terragrunt.\"\n---\n# Body";
        assert_eq!(
            skill_front_matter(text),
            Some(Item {
                name: "terragrunt-devops-mt".into(),
                about: "Use esta skill para Terragrunt.".into()
            })
        );
        assert_eq!(skill_front_matter("# No front matter"), None);
        assert_eq!(skill_front_matter("---\ndescription: x\n---"), None);
        let long = format!("---\nname: a\ndescription: {}\n---", "y".repeat(400));
        assert_eq!(
            skill_front_matter(&long).unwrap().about.chars().count(),
            MAX_ABOUT
        );
        // Not closed: the body's own examples never count.
        assert_eq!(
            skill_front_matter("---\nname: a\n# Body\ndescription: secret"),
            None
        );
        let folded = "---\nname: b\ndescription: >-\n  Folded over\n  two lines.\n---";
        assert_eq!(
            skill_front_matter(folded).unwrap().about,
            "Folded over two lines."
        );
        // Brackets of its own stay: only a plugin's command drops its plugin's.
        let own = "---\nname: c\ndescription: (experimental) Does X\n---";
        assert_eq!(
            skill_front_matter(own).unwrap().about,
            "(experimental) Does X"
        );
    }

    #[test]
    fn the_codex_plugins_are_its_tables_turned_on_and_nothing_else() {
        let config = r#"
model = "gpt"
api_key = "secret"
[plugins."pdf@openai-primary-runtime"]
enabled = true

[plugins."browser@openai-bundled"]
enabled = false
[plugins."visualize@openai-bundled"]
[plugins."../../etc@x"]
enabled = true
[plugins."quiet@openai-bundled"]
enabled = false # off for now
[plugins.'single@market']
[mcp_servers.github]
enabled = true
env = { NOTE = """
[plugins."fake@inside-a-string"]
""" }
"#;
        assert_eq!(
            codex_plugins(config),
            [
                ("pdf".to_owned(), "openai-primary-runtime".to_owned()),
                ("visualize".to_owned(), "openai-bundled".to_owned()),
                ("single".to_owned(), "market".to_owned())
            ]
        );
        assert!(!is_plain("..") && !is_plain("a/b") && is_plain("openai-bundled"));
        assert_eq!(
            plugin_about(r#"{"description":"Browser plugin\n\nAliases: @browser"}"#),
            "Browser plugin"
        );
        assert_eq!(plugin_about("not json"), "");
    }

    #[test]
    fn only_a_plugins_own_command_counts_as_its_and_its_namesake_says_what_it_is_for() {
        let answer = serde_json::json!({
            "commands": [
                {"name": "kit:audit", "description": "(kit) Audits."},
                {"name": "kit:kit", "description": "(kit) The kit itself."},
                {"name": "github:pr", "description": "An MCP prompt"},
                {"name": "solo:do", "description": "(solo) Does."}
            ]
        });
        let ext = claude_extensions(&answer);
        let kit = &ext.plugins[0];
        assert_eq!(
            (kit.name.as_str(), kit.about.as_str()),
            ("kit", "The kit itself.")
        );
        assert_eq!(kit.skills, ["audit", "kit"]);
        // No skill named as the plugin: no text speaks for all of it.
        assert_eq!(ext.plugins[1].about, "");
        assert_eq!(ext.skills[0].name, "github:pr");
    }

    #[test]
    fn plain_descriptions_go_on_over_indented_lines() {
        let under = "---\nname: x\ndescription:\n  Does a thing\n  across lines\n---";
        assert_eq!(
            skill_front_matter(under).unwrap().about,
            "Does a thing across lines"
        );
        let wrapped = "---\nname: y\ndescription: Starts here\n  and ends here.\nother: z\n---";
        assert_eq!(
            skill_front_matter(wrapped).unwrap().about,
            "Starts here and ends here."
        );
    }

    #[test]
    fn a_plugin_turned_off_stays_off_whatever_follows_its_enabled() {
        let config = "[plugins.\"a@m\"]\nenabled = false\nenabled_tools = [\"x\"]\n\
            [plugins.\"b@m\"]\nnote = \"\"\"\nhello\n\"\"\"\nenabled = false\n\
            [ plugins.\"c@m\" ] # docs\n";
        assert_eq!(codex_plugins(config), [("c".to_owned(), "m".to_owned())]);
    }
}
