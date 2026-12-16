//! Who may tell the user (#308): their choices, in a file of their own, the
//! people GitHub finds, and what a robot wrote on a pull request. GitHub is
//! only read here.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use cortex_core::people::{
    find_query, find_repos, find_words, parse_found, Found, People, Person, Tell,
};
use cortex_core::robots::{parse_comments, RobotComment, COMMENTS_QUERY};

use crate::github::{self, GithubState};

const PEOPLE_FILE: &str = "github-people.json";
/// Every choice at its largest, with room to spare.
const MAX_PEOPLE_BYTES: u64 = 128 * 1024;

fn path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(PEOPLE_FILE))
}

pub fn load() -> People {
    path().map(|path| load_at(&path)).unwrap_or_default()
}

fn load_at(path: &Path) -> People {
    crate::files::read_bounded(path, MAX_PEOPLE_BYTES)
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .map(|v| People::from_json(&v))
        .unwrap_or_default()
}

fn save_at(path: &Path, people: &People) -> Result<(), String> {
    let json = serde_json::to_vec(people).map_err(|e| e.to_string())?;
    crate::files::write_private(path, &json).map_err(|e| e.to_string())
}

/// The choice for one person or robot: kept, and on the island at once.
#[tauri::command]
pub fn github_tell(app: AppHandle, person: Person) -> Result<(), String> {
    choose(&app, |people| people.set(person))
}

/// The choice for whoever is not in the list yet.
#[tauri::command]
pub fn github_tell_new(app: AppHandle, bots: bool, tell: Tell) -> Result<(), String> {
    choose(&app, |people| {
        people.set_new(bots, tell);
        true
    })
}

fn choose(app: &AppHandle, change: impl FnOnce(&mut People) -> bool) -> Result<(), String> {
    let path = path()?;
    app.state::<GithubState>()
        .choose_people(app, change, |people| save_at(&path, people))?;
    // One that tells again may have its analysis read.
    crate::analysis::look(app);
    Ok(())
}

/// People by name or login, in the repositories of the pull requests in
/// sight, as each account shown: only what was typed goes to GitHub.
#[tauri::command]
pub async fn github_find_people(app: AppHandle, query: String) -> Result<Vec<Found>, String> {
    let Some(words) = find_words(&query) else {
        return Ok(Vec::new());
    };
    let places = app.state::<GithubState>().read_each(find_repos);
    tauri::async_runtime::spawn_blocking(move || {
        let gh = github::find_gh().ok_or("GitHub CLI not found")?;
        find(&gh, &places, &words)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn find(gh: &Path, places: &[(String, Vec<String>)], words: &str) -> Result<Vec<Found>, String> {
    let mut found: Vec<Found> = Vec::new();
    let mut read = false;
    for (login, repos) in places.iter().filter(|(_, repos)| !repos.is_empty()) {
        let mut fields = vec![format!("q={words}")];
        for (i, repo) in repos.iter().enumerate() {
            let (owner, name) = repo.split_once('/').unwrap_or_default();
            fields.extend([format!("o{i}={owner}"), format!("n{i}={name}")]);
        }
        let answer = github::graphql(gh, login, &find_query(repos.len()), &fields);
        let Some(people) = answer.ok().and_then(|text| parse_found(&text)) else {
            continue;
        };
        read = true;
        for person in people {
            if !found
                .iter()
                .any(|f| f.login.eq_ignore_ascii_case(&person.login))
            {
                found.push(person);
            }
        }
    }
    if read || places.iter().all(|(_, repos)| repos.is_empty()) {
        Ok(found)
    } else {
        Err("GitHub request failed".into())
    }
}

/// What `robot` wrote on the pull request at `url`, read on your click:
/// only for one Ferlo shows that robot on, as the account it shows it for.
#[tauri::command]
pub async fn github_robot_comments(
    app: AppHandle,
    login: String,
    url: String,
    robot: String,
) -> Result<Vec<RobotComment>, String> {
    if !app.state::<GithubState>().has_robot(&login, &url, &robot) {
        return Err("That pull request is no longer in sight.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let gh = github::find_gh().ok_or("GitHub CLI not found")?;
        comments(&gh, &login, &url, &robot)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn comments(gh: &Path, login: &str, url: &str, robot: &str) -> Result<Vec<RobotComment>, String> {
    github::graphql(gh, login, COMMENTS_QUERY, &[format!("u={url}")])
        .ok()
        .and_then(|text| parse_comments(&text, robot, url))
        .ok_or_else(|| "GitHub request failed".into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::suggestion::tests::{calls, fake_gh};

    #[test]
    fn the_choices_come_back_from_their_own_file_and_a_broken_one_is_as_none() {
        let dir = std::env::temp_dir().join(format!("ferlo-people-{}", std::process::id()));
        let path = dir.join(PEOPLE_FILE);
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_at(&path), People::default());
        let mut people = People::default();
        people.set_new(true, Tell::Hide);
        for i in 0..cortex_core::people::MAX_CHOSEN {
            let name = Some("\u{1f431}".repeat(cortex_core::people::MAX_NAME_CHARS));
            let login = format!("{i:0>39}");
            people.set(Person {
                login,
                name,
                bot: false,
                tell: Tell::List,
            });
        }
        save_at(&path, &people).unwrap();
        // The longest there can be still comes back whole.
        assert_eq!(load_at(&path), people);
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(load_at(&path), People::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_search_is_one_read_for_each_account_with_the_words_apart() {
        let gh = fake_gh(
            r#"{"data":{"r0":{"mentionableUsers":{"nodes":[{"login":"ana","name":"Ana Souza"}]}}}}"#,
        );
        let places = [
            ("voce".to_owned(), vec!["acme/api".to_owned()]),
            ("outra".to_owned(), vec!["acme/web".to_owned()]),
            ("vazia".to_owned(), Vec::new()),
        ];
        let found = find(&gh, &places, "@file ana").unwrap();
        assert_eq!(found.len(), 1);
        let calls = calls(&gh);
        assert_eq!(calls.matches("[graphql]").count(), 2, "{calls}");
        // As plain text (`-f`): `gh` never opens a file for it.
        assert!(calls.contains("[-f]\n[q=@file ana]\n"), "{calls}");
        assert!(calls.contains("[-f]\n[o0=acme]\n[-f]\n[n0=api]\n"));
        assert!(!calls.contains("mutation"));
        assert_eq!(find(&gh, &[], "ana"), Ok(Vec::new()));
        assert!(find(&fake_gh("oops"), &places, "ana").is_err());
    }

    #[test]
    fn a_robots_words_are_read_as_the_account_and_never_written() {
        let url = "https://github.com/acme/api/pull/7";
        let gh = fake_gh(
            r####"{"data":{"resource":{"comments":{"nodes":[{"body":"### Fila\n\nQuebra.","createdAt":"2026-12-16T10:00:00Z","author":{"__typename":"Bot","login":"cursor"}}]},"reviewThreads":{"nodes":[]}}}}"####,
        );
        let read = comments(&gh, "voce", url, "cursor").unwrap();
        assert_eq!(read[0].title.as_deref(), Some("Fila"));
        let calls = calls(&gh);
        assert!(
            calls.contains(&format!("[u={url}]\ntoken=gho_fake123\n")),
            "{calls}"
        );
        assert!(!calls.contains("mutation"));
        assert!(comments(&fake_gh("{}"), "voce", url, "cursor").is_err());
    }
}
