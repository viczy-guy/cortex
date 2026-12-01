//! What each agent's CLI says it offers: its models and their efforts, and
//! Claude Code's menu, read on its control channel.

use super::*;

/// A model as the box lists it (#219): what the CLI takes (`id`, "" for the
/// agent's default), its name, what it is for, the efforts it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub about: String,
    pub efforts: Vec<String>,
}

/// Models listed, at most.
const MAX_MODELS: usize = 30;
const MAX_MODEL_NAME: usize = 60;
const MAX_MODEL_ABOUT: usize = 160;
const MAX_EFFORTS: usize = 8;

fn efforts_of(list: Option<&Value>, key: Option<&str>) -> Vec<String> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| match key {
            Some(key) => e.get(key)?.as_str(),
            None => e.as_str(),
        })
        .filter(|e| valid_effort(e))
        .take(MAX_EFFORTS)
        .map(str::to_owned)
        .collect()
}

/// The models Codex lists (`codex debug models`), best first, at most `max`.
pub fn codex_models(catalog: &str, max: usize) -> Vec<ModelInfo> {
    let Ok(value) = serde_json::from_str::<Value>(catalog) else {
        return Vec::new();
    };
    let mut models: Vec<(i64, ModelInfo)> = value
        .get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| m.get("visibility").and_then(Value::as_str) == Some("list"))
        .filter_map(|m| {
            let slug = m.get("slug")?.as_str().filter(|s| is_slug(s))?;
            let text = |key: &str, max: usize| {
                cap(m.get(key).and_then(Value::as_str).unwrap_or("").trim(), max)
            };
            let name = text("display_name", MAX_MODEL_NAME);
            let priority = m
                .get("priority")
                .and_then(Value::as_i64)
                .unwrap_or(i64::MAX);
            let model = ModelInfo {
                id: slug.to_owned(),
                name: if name.is_empty() {
                    slug.to_owned()
                } else {
                    name
                },
                about: text("description", MAX_MODEL_ABOUT),
                efforts: efforts_of(m.get("supported_reasoning_levels"), Some("effort")),
            };
            Some((priority, model))
        })
        .collect();
    models.sort_by_key(|(priority, _)| *priority);
    // Listed twice (two priorities): kept where it ranks best.
    let mut seen = std::collections::HashSet::new();
    models.retain(|(_, m)| seen.insert(m.id.clone()));
    models.into_iter().map(|(_, m)| m).take(max).collect()
}

/// What Claude Code says it offers (#219): its model menu, and whether
/// Ultracode can be turned on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeCatalog {
    pub models: Vec<ModelInfo>,
    pub ultracode: bool,
    /// Its plugins, skills and subagents, from the same answer (#227).
    pub extensions: crate::extensions::Extensions,
}

/// `claude -p` that only answers what it knows, on its control channel: no
/// session kept, no hooks, no MCP servers, and nothing reaches a model.
pub fn claude_catalog_args() -> Vec<String> {
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ]
    .map(String::from)
    .to_vec()
}

/// What [`claude_catalog_args`] gets on standard input: its menu of models
/// (`initialize`) and its settings in effect (`get_settings`).
pub const CLAUDE_CATALOG_ASK: &str = concat!(
    r#"{"type":"control_request","request_id":"models","request":{"subtype":"initialize"}}"#,
    "\n",
    r#"{"type":"control_request","request_id":"settings","request":{"subtype":"get_settings"}}"#,
    "\n",
);

/// What Claude Code answered to [`CLAUDE_CATALOG_ASK`]; `None` without its
/// menu (a version without it): the box then lists [`CLAUDE_MODELS`].
pub fn claude_catalog(output: &str) -> Option<ClaudeCatalog> {
    let answer = |id: &str| {
        output
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
            .find(|v| {
                v.get("type").and_then(Value::as_str) == Some("control_response")
                    && v.pointer("/response/request_id").and_then(Value::as_str) == Some(id)
            })
            .and_then(|v| v.pointer("/response/response").cloned())
    };
    let menu = answer("models")?;
    // Its plugins, skills and subagents come in the same answer (#227), even
    // without a model menu.
    let extensions = crate::extensions::claude_extensions(&menu);
    let mut models: Vec<ModelInfo> = Vec::new();
    for m in menu
        .get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(value) = m.get("value").and_then(Value::as_str) else {
            continue;
        };
        // Its own default is the box's "": no `--model` then.
        let id = if value == "default" { "" } else { value };
        if !valid_model(id) || models.iter().any(|known| known.id == id) {
            continue;
        }
        let text = |key: &str, max: usize| {
            cap(m.get(key).and_then(Value::as_str).unwrap_or("").trim(), max)
        };
        models.push(ModelInfo {
            id: id.to_owned(),
            name: text("displayName", MAX_MODEL_NAME),
            about: text("description", MAX_MODEL_ABOUT),
            efforts: efforts_of(m.get("supportedEffortLevels"), None),
        });
        if models.len() == MAX_MODELS {
            break;
        }
    }
    if models.is_empty() && extensions == crate::extensions::Extensions::default() {
        return None;
    }
    let ultracode = answer("settings")
        .and_then(|s| s.pointer("/applied/ultracodeAvailable")?.as_bool())
        .unwrap_or(false);
    Some(ClaudeCatalog {
        models,
        ultracode,
        extensions,
    })
}
