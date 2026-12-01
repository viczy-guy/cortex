//! The agents' menus, read once per CLI found: Codex's models, Claude Code's
//! models and extensions (#219, #227), each from a quiet run of its CLI.

use super::*;

pub(super) fn found_now() -> HashMap<Agent, Option<PathBuf>> {
    [Agent::ClaudeCode, Agent::Codex]
        .into_iter()
        .map(|agent| (agent, find(agent)))
        .collect()
}

/// The agents' menus, read once per CLI found, each on a thread of its own;
/// the island is told when one comes.
pub(super) fn read_catalogs(app: &AppHandle, state: &RequestsState) {
    let found = found_now();
    let codex = found.get(&Agent::Codex).cloned().flatten();
    let claude = found.get(&Agent::ClaudeCode).cloned().flatten();
    let (read_codex, read_claude) = {
        let mut inner = state.lock();
        inner.found = found;
        let codex_first = inner.codex_models.is_none() && codex.is_some();
        if codex_first {
            inner.codex_models = Some(Vec::new());
        }
        // Asked once per CLI found (while one is read, not again); its
        // aliases meanwhile.
        let claude_new = claude.as_ref().filter(|path| {
            inner
                .claude_catalog
                .as_ref()
                .is_none_or(|(asked, _)| asked != *path)
        });
        if let Some(path) = claude_new {
            inner.claude_catalog = Some((path.clone(), None));
        }
        (codex.filter(|_| codex_first), claude_new.cloned())
    };
    if let Some(codex) = read_codex {
        let app = app.clone();
        std::thread::spawn(move || {
            let models = codex_catalog(&codex);
            // None read: asked again the next time the box opens.
            app.state::<RequestsState>().lock().codex_models =
                (!models.is_empty()).then_some(models);
            emit_view(&app);
        });
    }
    if let Some(claude) = read_claude {
        let app = app.clone();
        std::thread::spawn(move || {
            let catalog = claude_catalog(&claude);
            if catalog.is_none() {
                eprintln!("cortex: Claude Code's models not read; its aliases are listed");
            }
            {
                let state = app.state::<RequestsState>();
                let mut inner = state.lock();
                // Another CLI found meanwhile asked for its own.
                // None read (a busy start, a slow sign-in): asked again
                // the next time the box opens, as Codex's.
                if inner
                    .claude_catalog
                    .as_ref()
                    .is_some_and(|(asked, _)| *asked == claude)
                {
                    inner.claude_catalog = catalog.map(|catalog| (claude, Some(catalog)));
                }
            }
            emit_view(&app);
        });
    }
}

/// What Settings → Skills and plugins knows of the agents (#227).
pub struct KnownExtensions {
    pub claude: Option<cortex_core::extensions::Extensions>,
    pub claude_found: bool,
    /// Its answer is on the way.
    pub claude_pending: bool,
    pub codex_found: bool,
}

/// Claude Code's plugins, skills and subagents, from the answer its models
/// came in; asked for when `ask` and it has not answered (a failed answer is
/// asked again only so, never in a loop). And whether Ferlo found each CLI.
pub fn extensions_now(app: &AppHandle, ask: bool) -> KnownExtensions {
    let state = app.state::<RequestsState>();
    if ask {
        read_catalogs(app, &state);
    }
    let inner = state.lock();
    let claude = inner.found.get(&Agent::ClaudeCode).cloned().flatten();
    let (extensions, pending) = match (&inner.claude_catalog, &claude) {
        (Some((asked, catalog)), Some(found)) if asked == found => (
            catalog.as_ref().map(|c| c.extensions.clone()),
            catalog.is_none(),
        ),
        _ => (None, false),
    };
    KnownExtensions {
        claude: extensions,
        claude_found: claude.is_some(),
        claude_pending: pending,
        codex_found: inner.found.get(&Agent::Codex).is_some_and(Option::is_some),
    }
}

/// The models Codex lists, read once (`codex debug models`, 10 s at most).
fn codex_catalog(codex: &Path) -> Vec<ModelInfo> {
    run_quiet(
        codex,
        &["debug", "models"],
        &std::env::temp_dir(),
        None,
        Duration::from_secs(10),
    )
    .map(|text| core::codex_models(&text, CODEX_MODELS))
    .unwrap_or_default()
}

/// Claude Code's own menu (#219), asked on its control channel, in the
/// system's temporary folder: no folder's settings take part.
fn claude_catalog(claude: &Path) -> Option<ClaudeCatalog> {
    let args = core::claude_catalog_args();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run_quiet(
        claude,
        &args,
        &std::env::temp_dir(),
        Some(core::CLAUDE_CATALOG_ASK),
        CLAUDE_CATALOG_WAIT,
    )
    .and_then(|text| core::claude_catalog(&text))
}

/// What a CLI prints for `args` in `dir`, if it ends well within `wait` (it
/// is killed otherwise), with `input` on its standard input, or nothing.
pub(super) fn run_quiet(
    program: &Path,
    args: &[&str],
    dir: &Path,
    input: Option<&'static str>,
    wait: Duration,
) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(dir)
        .env("PATH", agent_path())
        .env_remove(core::ENV_VAR)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Dev aid, as for a request: the agent's own home (its sign-in).
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    crate::github::no_console(&mut command);
    let mut child = command.spawn().ok()?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        // Its own thread, closed once written: the CLI ends at its end.
        std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
    let reader = child.stdout.take().map(|pipe| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.take(4 << 20).read_to_string(&mut text);
            text
        })
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.and_then(|r| join_within(r, DRAIN))
}

/// 128 bits that cannot be guessed, without a crate: the standard library's
/// hasher keys come from the system's random source.
pub(crate) fn random_u128() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let half = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    (u128::from(half()) << 64) | u128::from(half())
}
