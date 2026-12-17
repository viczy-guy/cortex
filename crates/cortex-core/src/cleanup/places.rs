//! The folders you chose for Cleanup (#311): where it looks for projects, and
//! the ones nothing is taken from. Each as it is under your home.

use super::skipped_at_home;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

/// Folders in each list, at most.
pub const MAX_PLACES: usize = 50;
/// The file they are kept in is no bigger than this.
pub const MAX_BYTES: u64 = 256 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Look,
    Never,
}

/// Why a folder was not added: a code, for the page to word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a folder under your home, or your home itself.
    Outside,
    /// An app's or the system's: what is in it is of no project of yours.
    System,
    TooMany,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    /// Where projects are looked for; none: your whole home.
    look: Vec<String>,
    /// Not entered, and nothing in them moved.
    never: Vec<String>,
}

/// A folder under your home: no `..`, no root, not your home itself.
fn under_home(folder: &str) -> bool {
    let mut parts = Path::new(folder).components().peekable();
    parts.peek().is_some() && parts.all(|part| matches!(part, Component::Normal(_)))
}

/// The system's folders and the hidden ones, where the apps keep theirs (an
/// editor's extensions have a `node_modules` each), are never looked into.
fn of_projects(folder: &str) -> bool {
    let mut parts = Path::new(folder).components();
    let hidden = |part: Component| part.as_os_str().to_string_lossy().starts_with('.');
    let first = parts.clone().next();
    let system =
        first.is_some_and(|part| skipped_at_home(&part.as_os_str().to_string_lossy(), false));
    !system && !parts.any(hidden)
}

impl Places {
    /// None when it is not what `to_json` wrote: a folder you said never to
    /// enter is not to be lost in silence.
    pub fn from_json(text: &str) -> Option<Self> {
        let places: Self = serde_json::from_str(text).ok()?;
        let fine = |list: &[String]| list.len() <= MAX_PLACES && list.iter().all(|f| under_home(f));
        let look = fine(&places.look) && places.look.iter().all(|f| of_projects(f));
        (look && fine(&places.never)).then_some(places)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn list(&self, list: List) -> &[String] {
        match list {
            List::Look => &self.look,
            List::Never => &self.never,
        }
    }

    fn list_mut(&mut self, list: List) -> &mut Vec<String> {
        match list {
            List::Look => &mut self.look,
            List::Never => &mut self.never,
        }
    }

    /// One already in a folder of the list adds nothing; one that holds some of them takes their place.
    pub fn add(&mut self, list: List, folder: &str) -> Result<(), Refused> {
        if !under_home(folder) {
            return Err(Refused::Outside);
        }
        if list == List::Look && !of_projects(folder) {
            return Err(Refused::System);
        }
        let folders = self.list_mut(list);
        let new = Path::new(folder);
        if folders.iter().any(|one| new.starts_with(one)) {
            return Ok(());
        }
        let kept = folders
            .iter()
            .filter(|one| !Path::new(one).starts_with(new));
        let mut next: Vec<String> = kept.cloned().collect();
        if next.len() >= MAX_PLACES {
            return Err(Refused::TooMany);
        }
        next.push(folder.to_owned());
        next.sort();
        *folders = next;
        Ok(())
    }

    /// Whether it was there.
    pub fn drop(&mut self, list: List, folder: &str) -> bool {
        let folders = self.list_mut(list);
        let before = folders.len();
        folders.retain(|one| one != folder);
        folders.len() < before
    }

    /// With the name each folder never entered has by now (`real`), besides the
    /// one it was picked by: renamed in another case or spelling of its
    /// accents, or become a link, it is still the one you meant.
    pub fn as_now(mut self, real: impl Fn(&str) -> Option<String>) -> Self {
        let now: Vec<_> = self.never.iter().filter_map(|one| real(one)).collect();
        self.never.extend(now);
        self
    }

    /// Whether the folder `inside` your home may be looked into.
    pub fn enters(&self, inside: &Path) -> bool {
        !self.never.iter().any(|never| inside.starts_with(never))
    }

    /// Whether it may be moved: neither in a folder never entered, nor holding one.
    pub fn takes(&self, inside: &Path) -> bool {
        self.enters(inside)
            && !self
                .never
                .iter()
                .any(|never| Path::new(never).starts_with(inside))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(look: &[&str], never: &[&str]) -> Places {
        let mut places = Places::default();
        for folder in look {
            places.add(List::Look, folder).unwrap();
        }
        for folder in never {
            places.add(List::Never, folder).unwrap();
        }
        places
    }

    #[test]
    fn nothing_in_a_folder_never_entered_is_taken_nor_what_holds_it() {
        let places = places(&[], &["code/secret", "work/app/target/keep"]);
        assert!(!places.enters(Path::new("code/secret")));
        assert!(!places.takes(Path::new("code/secret/app/target")));
        assert!(
            places.takes(Path::new("code/secrets/target")),
            "another one"
        );
        assert!(places.enters(Path::new("work/app/target")));
        assert!(!places.takes(Path::new("work/app/target")), "it holds one");
    }

    #[test]
    fn a_folder_never_entered_is_so_by_the_name_it_has_now_too() {
        let places = places(&[], &["Work/Client", "gone"])
            .as_now(|one| (one == "Work/Client").then(|| "Work/client".to_owned()));
        for folder in ["Work/Client/app", "Work/client/app", "gone/app"] {
            assert!(!places.takes(Path::new(folder)), "{folder}");
        }
        assert!(places.takes(Path::new("Work/other")));
    }

    #[test]
    fn a_folder_in_one_already_there_adds_nothing_and_a_wider_one_replaces() {
        let mut places = places(&["code/a", "code/b", "work"], &[]);
        places.add(List::Look, "work/site").unwrap();
        places.add(List::Look, "code").unwrap();
        assert_eq!(places.list(List::Look), ["code", "work"]);
        assert!(places.drop(List::Look, "code") && !places.drop(List::Look, "code"));
        assert!(places.list(List::Never).is_empty());
    }

    #[test]
    fn only_folders_under_your_home_are_kept() {
        let mut places = Places::default();
        for folder in ["", ".", "..", "../x", "a/../../x", "/etc"] {
            assert_eq!(
                places.add(List::Never, folder),
                Err(Refused::Outside),
                "{folder}"
            );
        }
        for i in 0..MAX_PLACES {
            places.add(List::Never, &format!("f{i}")).unwrap();
        }
        assert_eq!(places.add(List::Never, "more"), Err(Refused::TooMany));
    }

    #[test]
    fn an_app_s_own_folder_is_never_looked_into() {
        let mut places = Places::default();
        for folder in [".vscode", "code/.cache/x", "Library", "Library/Caches/app"] {
            assert_eq!(
                places.add(List::Look, folder),
                Err(Refused::System),
                "{folder}"
            );
            assert_eq!(places.add(List::Never, folder), Ok(()), "{folder}");
        }
        assert_eq!(places.add(List::Look, "Documents/code"), Ok(()));
        assert_eq!(
            Places::from_json(r#"{"look":[".vscode"],"never":[]}"#),
            None
        );
    }

    #[test]
    fn a_file_that_is_not_ferlo_s_own_is_refused_whole() {
        let kept = places(&["code"], &["code/secret"]);
        assert_eq!(Places::from_json(&kept.to_json()), Some(kept));
        for text in [
            "",
            "[]",
            "{}",
            r#"{"look":[],"never":["/etc"]}"#,
            r#"{"look":[],"never":"x"}"#,
        ] {
            assert_eq!(Places::from_json(text), None, "{text}");
        }
    }
}
