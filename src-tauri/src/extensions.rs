//! What each agent has installed (#227), for Settings → Skills and plugins.
//! Claude Code's comes in the answer its models came in; the Codex's from a
//! few of its files, each read within a size, links not followed out of its
//! folder. Only read: nothing is installed, removed or changed.

use std::io::Read;
use std::path::{Path, PathBuf};

use cortex_core::extensions::{self as core, Extensions, Plugin, MAX_ITEMS};
use serde::Serialize;
use tauri::AppHandle;

/// A `SKILL.md` or a plugin's manifest, at most.
const MAX_SMALL: u64 = 64 << 10;
/// The Codex's `config.toml`, at most: only its plugin tables are read.
const MAX_CONFIG: u64 = 256 << 10;
/// Entries of a folder looked at, at most, before any is kept.
const MAX_SCAN: usize = 1000;

#[derive(Debug, Serialize)]
pub struct ExtensionsView {
    /// `None` while Claude Code's answer has not come (or it is not found).
    claude: Option<Extensions>,
    claude_found: bool,
    /// Its answer is on the way; `false` with no answer: it could not be read.
    claude_pending: bool,
    codex: Extensions,
    codex_found: bool,
}

/// `ask`: ask Claude Code again if it has not answered (the page shown);
/// otherwise only what is known (the agents' view changed meanwhile).
#[tauri::command(async)]
pub fn agents_extensions(app: AppHandle, ask: bool) -> ExtensionsView {
    let known = crate::requests::extensions_now(&app, ask);
    ExtensionsView {
        claude: known.claude,
        claude_found: known.claude_found,
        claude_pending: known.claude_pending,
        codex: codex_home()
            .map(|home| codex_extensions(&home))
            .unwrap_or_default(),
        codex_found: known.codex_found,
    }
}

/// `CODEX_HOME`, else `~/.codex`.
pub(crate) fn codex_home() -> Option<PathBuf> {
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
    // Every path read must still be in the Codex's folder once its links are
    // resolved: a linked folder never takes the reading elsewhere.
    let Ok(home) = std::fs::canonicalize(home) else {
        return Extensions::default();
    };
    let home = home.as_path();
    let skills = folders(home, &home.join("skills"))
        .into_iter()
        .filter_map(|dir| {
            core::skill_front_matter(&read_small(home, &dir.join("SKILL.md"), MAX_SMALL)?)
        })
        .take(MAX_ITEMS)
        .collect();
    let config = read_small(home, &home.join("config.toml"), MAX_CONFIG).unwrap_or_default();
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
    let cached = home.join("plugins").join("cache").join(market).join(&name);
    let newest = folders(home, &cached)
        .into_iter()
        .max_by_key(|dir| std::fs::metadata(dir).and_then(|m| m.modified()).ok());
    let about = newest
        .as_ref()
        .and_then(|dir| {
            read_small(
                home,
                &dir.join(".codex-plugin").join("plugin.json"),
                MAX_SMALL,
            )
        })
        .map(|manifest| core::plugin_about(&manifest))
        .unwrap_or_default();
    let skills = newest
        .map(|dir| folders(home, &dir.join("skills")))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|dir| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .take(MAX_ITEMS)
        .collect();
    Plugin {
        name,
        about,
        skills,
    }
}

/// The folders in `dir` (itself in `home`) with a plain name, not links nor
/// hidden, sorted; of its first [`MAX_SCAN`] entries.
fn folders(home: &Path, dir: &Path) -> Vec<PathBuf> {
    if !inside(home, dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .take(MAX_SCAN)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            core::is_plain(&name) && !name.starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// `path`, its links resolved, is in `home` (itself resolved).
fn inside(home: &Path, path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|real| real.starts_with(home))
}

/// A small text file in `home`, cut at `max` bytes; `None` when it is not a
/// plain file (a link included), is elsewhere once resolved, or cannot be
/// read.
fn read_small(home: &Path, path: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || !inside(home, path) {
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
        let outside = std::env::temp_dir().join(format!("ferlo-ext-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&outside);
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
        // Out of the Codex's folder: a skill reached through a linked folder.
        std::fs::create_dir_all(outside.join("leak")).unwrap();
        std::fs::write(outside.join("leak/SKILL.md"), "---\nname: leak\n---\n").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(home.join("config.toml"), skill.join("linked.md")).unwrap();
            std::os::unix::fs::symlink(&outside, home.join("plugins/cache/linked")).unwrap();
        }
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
        {
            let real = std::fs::canonicalize(&home).unwrap();
            assert_eq!(read_small(&real, &skill.join("linked.md"), MAX_SMALL), None);
            assert!(folders(&real, &home.join("plugins/cache/linked")).is_empty());
            assert_eq!(
                read_small(
                    &real,
                    &home.join("plugins/cache/linked/leak/SKILL.md"),
                    MAX_SMALL
                ),
                None
            );
        }
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
