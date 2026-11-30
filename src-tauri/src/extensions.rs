//! What each agent has installed (#227), for Settings → Skills and plugins.
//! Claude Code's comes in the answer its models came in; the Codex's from a
//! few of its files, each read within a size, links not followed. Only read:
//! nothing is installed, removed or changed.

use std::io::Read;
use std::path::{Path, PathBuf};

use cortex_core::extensions::{self as core, Extensions, Plugin, MAX_ITEMS};
use serde::Serialize;
use tauri::AppHandle;

/// A `SKILL.md` or a plugin's manifest, at most.
const MAX_SMALL: u64 = 64 << 10;
/// The Codex's `config.toml`, at most: only its plugin tables are read.
const MAX_CONFIG: u64 = 256 << 10;

#[derive(Debug, Serialize)]
pub struct ExtensionsView {
    /// `None` while Claude Code's answer has not come (or it is not found).
    claude: Option<Extensions>,
    claude_found: bool,
    codex: Extensions,
    codex_found: bool,
}

#[tauri::command(async)]
pub fn agents_extensions(app: AppHandle) -> ExtensionsView {
    let (claude, claude_found, codex_found) = crate::requests::extensions_now(&app);
    ExtensionsView {
        claude,
        claude_found,
        codex: codex_home()
            .map(|home| codex_extensions(&home))
            .unwrap_or_default(),
        codex_found,
    }
}

/// `CODEX_HOME`, else `~/.codex`.
fn codex_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("CODEX_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(home));
    }
    // Dev aid, as for the agents' runs: their own home while Ferlo runs from a throwaway one.
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        return Some(PathBuf::from(home).join(".codex"));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".codex"))
}

fn codex_extensions(home: &Path) -> Extensions {
    let skills = folders(&home.join("skills"))
        .into_iter()
        .filter_map(|dir| core::skill_front_matter(&read_small(&dir.join("SKILL.md"), MAX_SMALL)?))
        .collect();
    let config = read_small(&home.join("config.toml"), MAX_CONFIG).unwrap_or_default();
    let plugins = core::codex_plugins(&config)
        .into_iter()
        .map(|(name, market)| codex_plugin(home, name, &market))
        .collect();
    Extensions {
        plugins,
        skills,
        ..Extensions::default()
    }
}

/// A plugin turned on, with what its newest copy in the Codex's cache says.
fn codex_plugin(home: &Path, name: String, market: &str) -> Plugin {
    let newest = folders(&home.join("plugins").join("cache").join(market).join(&name))
        .into_iter()
        .max_by_key(|dir| std::fs::metadata(dir).and_then(|m| m.modified()).ok());
    let about = newest
        .as_ref()
        .and_then(|dir| read_small(&dir.join(".codex-plugin").join("plugin.json"), MAX_SMALL))
        .map(|manifest| core::plugin_about(&manifest))
        .unwrap_or_default();
    let skills = newest
        .map(|dir| folders(&dir.join("skills")))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|dir| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    Plugin {
        name,
        about,
        skills,
    }
}

/// The folders in `dir` with a plain name, not links nor hidden, sorted;
/// [`MAX_ITEMS`] at most.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            core::is_plain(&name) && !name.starts_with('.')
        })
        .map(|e| e.path())
        .take(MAX_ITEMS)
        .collect();
    out.sort();
    out
}

/// A small text file, cut at `max` bytes; `None` when it is not a plain
/// file (a link included) or cannot be read.
fn read_small(path: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(max)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_core::extensions::Item;

    #[test]
    fn the_codex_skills_and_plugins_are_read_from_its_folder_and_links_are_not() {
        let home = std::env::temp_dir().join(format!("ferlo-ext-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let skill = home.join("skills").join("terragrunt");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: terragrunt\ndescription: Infra.\n---\n",
        )
        .unwrap();
        std::fs::create_dir_all(home.join("skills").join(".system")).unwrap();
        let version = home.join("plugins/cache/openai-bundled/browser/1.0");
        std::fs::create_dir_all(version.join(".codex-plugin")).unwrap();
        std::fs::create_dir_all(version.join("skills").join("open")).unwrap();
        std::fs::write(
            version.join(".codex-plugin/plugin.json"),
            r#"{"description":"Browser."}"#,
        )
        .unwrap();
        std::fs::write(
            home.join("config.toml"),
            "token = \"x\"\n[plugins.\"browser@openai-bundled\"]\nenabled = true\n",
        )
        .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join("config.toml"), skill.join("linked.md")).unwrap();
        let ext = codex_extensions(&home);
        assert_eq!(
            ext.skills,
            [Item {
                name: "terragrunt".into(),
                about: "Infra.".into()
            }]
        );
        assert_eq!(
            ext.plugins,
            [Plugin {
                name: "browser".into(),
                about: "Browser.".into(),
                skills: vec!["open".into()]
            }]
        );
        #[cfg(unix)]
        assert_eq!(read_small(&skill.join("linked.md"), MAX_SMALL), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
