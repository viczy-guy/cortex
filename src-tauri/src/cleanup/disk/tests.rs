use super::*;
use std::cell::RefCell;
use std::fs;

const DAY_MS: u64 = 86_400_000;

/// A home of its own, gone at the end.
struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("ferlo-clean-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Self(home)
    }
    fn file(&self, at: &str) -> PathBuf {
        let path = self.0.join(at);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![7; 9_000]).unwrap();
        path
    }
    fn rust(&self, project: &str) -> PathBuf {
        self.file(&format!("{project}/Cargo.toml"));
        let tag = self.file(&format!("{project}/target/CACHEDIR.TAG"));
        fs::write(tag, CACHE_TAG).unwrap();
        self.file(&format!("{project}/target/debug/app"));
        self.0.join(project).join("target")
    }
    fn node(&self, project: &str) -> PathBuf {
        self.file(&format!("{project}/package.json"));
        self.file(&format!("{project}/node_modules/left/index.js"));
        self.0.join(project).join("node_modules")
    }
    fn found(&self) -> Vec<PathBuf> {
        self.found_in(&Places::default())
    }
    fn found_in(&self, places: &Places) -> Vec<PathBuf> {
        let found = find(&self.0, places).into_iter();
        let mut found: Vec<_> = found.map(|(_, path)| path).collect();
        found.sort();
        found
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now() -> u64 {
    crate::state::now_ms()
}
/// A trash of its own, beside the home; what went to it is noted.
fn to_trash(went: &RefCell<Vec<PathBuf>>) -> impl Fn(&Path) -> Result<(), String> + '_ {
    |path| {
        went.borrow_mut().push(path.to_owned());
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
}

#[test]
fn only_what_a_project_can_make_again_is_found() {
    let home = Home::new("find");
    let target = home.rust("code/app");
    let modules = home.node("code/deep/er/web");
    let worktree = home.node("code/app/.claude/worktrees/a");
    // No project beside them, or Cargo did not make it.
    home.file("code/other/target/notes.txt");
    home.file("code/java/Cargo.toml");
    home.file("code/java/target/App.class");
    home.file("code/tagged/Cargo.toml");
    home.file("code/tagged/target/CACHEDIR.TAG");
    home.file("code/loose/node_modules/x.js");
    // Where it does not look: a vault, the system's, hidden ones and the home itself.
    home.file("notes/.obsidian/app.json");
    home.node("notes/site");
    home.node("Library/app");
    home.node(".hidden/app");
    home.file("package.json");
    home.file("node_modules/x.js");
    if cfg!(target_os = "macos") {
        home.node("Documents/web");
    }
    let mut want = vec![target, modules, worktree];
    want.sort();
    assert_eq!(home.found(), want);
}

#[test]
fn it_looks_only_where_you_said_and_takes_nothing_from_where_you_said_never() {
    let home = Home::new("places");
    let app = home.rust("code/app");
    let web = home.node("code/web");
    home.node("code/secret/web");
    home.node("other/web");
    home.file(".npm/_cacache/index/a");
    let mut places = Places::default();
    places.add(List::Look, "code").unwrap();
    places.add(List::Never, "code/secret").unwrap();
    let caches = home.0.join(".npm/_cacache");
    assert_eq!(home.found_in(&places), [caches, app, web.clone()]);
    // The known caches too, and what holds a folder never entered.
    places.add(List::Never, ".npm").unwrap();
    places.add(List::Never, "code/app/target/debug").unwrap();
    assert_eq!(home.found_in(&places), [web]);
}

/// The places as Cleanup reads them: with the names the folders have now.
fn now_named(home: &Home, places: &Places) -> Places {
    let name = |one: &str| real(&home.0, &home.0.join(one));
    places.clone().as_now(name)
}

#[test]
fn a_folder_never_entered_is_so_when_renamed_in_another_case() {
    let home = Home::new("case");
    home.node("Work/Client");
    // Only where both names are the same folder.
    if !home.0.join("work/client").exists() {
        return;
    }
    let mut places = Places::default();
    places.add(List::Never, "Work/Client").unwrap();
    fs::rename(home.0.join("Work/Client"), home.0.join("Work/client")).unwrap();
    assert!(home.found_in(&now_named(&home, &places)).is_empty());
}

#[cfg(unix)]
#[test]
fn a_folder_to_look_into_become_a_link_is_not_followed() {
    let home = Home::new("look-link");
    home.node("private/site");
    let mut places = Places::default();
    places.add(List::Look, "code").unwrap();
    std::os::unix::fs::symlink(home.0.join("private"), home.0.join("code")).unwrap();
    assert!(home.found_in(&places).is_empty());
    let went = RefCell::new(Vec::new());
    let path = home.0.join("private/site/node_modules");
    places.add(List::Never, "private").unwrap();
    let later = now() + 400 * DAY_MS;
    let trash = to_trash(&went);
    let outcome = clean(&home.0, &places, Kind::Node, &path, later, |_| false, trash);
    assert_eq!(outcome, Outcome::Failed);
    assert!(went.borrow().is_empty() && path.exists());
}

#[test]
fn a_project_s_last_use_is_read_without_entering_what_you_said_never_to() {
    let home = Home::new("used");
    home.file("repo/.git/HEAD");
    home.file("repo/private/notes.txt");
    let project = home.node("repo/app").parent().unwrap().to_owned();
    let later = fs::File::open(home.0.join("repo/private/notes.txt")).unwrap();
    later
        .set_modified(UNIX_EPOCH + std::time::Duration::from_millis(now() + DAY_MS))
        .unwrap();
    let used =
        |places: &Places| worked_on(&home.0, places, &project, now(), &mut HashMap::new()).unwrap();
    assert!(used(&Places::default()) > now());
    let mut places = Places::default();
    places.add(List::Never, "repo/private").unwrap();
    assert!(used(&places) <= now());
}

#[test]
fn a_folder_in_a_vault_is_not_looked_into_even_when_you_point_at_it() {
    let home = Home::new("vault");
    home.file("notes/.obsidian/app.json");
    home.node("notes/plugins/site");
    let mut places = Places::default();
    places.add(List::Look, "notes/plugins").unwrap();
    assert!(home.found_in(&places).is_empty());
    assert!(in_vault(&home.0, &home.0.join("notes/plugins")));
    assert!(!in_vault(&home.0, &home.0.join("code")));
}

#[test]
fn the_caches_are_the_known_ones_and_the_apps_own() {
    let home = Home::new("caches");
    home.file(".npm/_cacache/index/a");
    home.file(".npm/_npx/server/a");
    home.file("Library/Developer/Xcode/DerivedData/App/a");
    home.file("Library/Developer/Xcode/Archives/App/a");
    home.file("Library/Caches/Homebrew/a");
    home.file("Library/Caches/com.example.notes/a");
    home.file("Library/Caches/com.apple.Safari/a");
    home.file("Library/Caches/JetBrains/history/a");
    let at = |path: &str| home.0.join(path);
    let mut want = vec![
        at(".npm/_cacache"),
        at("Library/Caches/Homebrew"),
        at("Library/Caches/com.example.notes"),
        at("Library/Developer/Xcode/DerivedData"),
    ];
    want.sort();
    assert_eq!(home.found(), want);
    assert_eq!(name(&home.0, Kind::Downloaded, &at(".npm/_cacache")), "npm");
    let app = at("Library/Caches/com.example.notes");
    assert_eq!(name(&home.0, Kind::Apps, &app), "com.example.notes");
}

#[cfg(unix)]
#[test]
fn a_link_is_never_followed_nor_moved() {
    use std::os::unix::fs::symlink;
    let home = Home::new("links");
    let target = home.rust("code/app");
    let away = home.file("precious/photo.jpg");
    let precious = away.parent().unwrap();
    symlink(precious, target.join("link")).unwrap();
    let before = measure(&target).bytes;
    fs::remove_file(target.join("link")).unwrap();
    assert!(measure(&target).bytes <= before && before < 3 * 12_288);

    // Shown as a folder, then changed for a link: nothing moves.
    let went = RefCell::new(Vec::new());
    let later = now() + DAY_MS;
    fs::remove_dir_all(&target).unwrap();
    symlink(precious, &target).unwrap();
    let outcome = clean(
        &home.0,
        &Places::default(),
        Kind::Rust,
        &target,
        later,
        |_| false,
        to_trash(&went),
    );
    assert_eq!(outcome, Outcome::Failed);
    // The same with a folder on the way to it.
    let real = home.rust("real/app");
    symlink(home.0.join("real"), home.0.join("way")).unwrap();
    let through = home.0.join("way/app/target");
    let outcome = clean(
        &home.0,
        &Places::default(),
        Kind::Rust,
        &through,
        later,
        |_| false,
        to_trash(&went),
    );
    assert_eq!(outcome, Outcome::Failed);
    assert!(went.borrow().is_empty() && away.is_file() && real.is_dir());
}

#[test]
fn what_is_in_use_stays_and_the_rest_goes() {
    let home = Home::new("clean");
    let target = home.rust("code/app");
    let went = RefCell::new(Vec::new());
    let kind = Kind::Rust;
    let outcome = |now, runs| {
        clean(
            &home.0,
            &Places::default(),
            kind,
            &target,
            now,
            |_| runs,
            to_trash(&went),
        )
    };
    assert_eq!(outcome(now(), false), Outcome::Busy, "just built");
    assert_eq!(outcome(now() + DAY_MS, true), Outcome::Busy, "it runs");
    assert!(target.is_dir());
    assert_eq!(outcome(now() + DAY_MS, false), Outcome::Moved);
    assert_eq!(outcome(now() + DAY_MS, false), Outcome::Gone);
    assert_eq!(went.borrow().as_slice(), std::slice::from_ref(&target));
    assert!(target.with_file_name("Cargo.toml").is_file());
}

#[test]
fn a_trash_that_says_yes_and_leaves_it_there_is_a_failure() {
    let home = Home::new("stays");
    let target = home.rust("code/app");
    let later = now() + DAY_MS;
    let outcome = clean(
        &home.0,
        &Places::default(),
        Kind::Rust,
        &target,
        later,
        |_| false,
        |_| Ok(()),
    );
    assert_eq!(outcome, Outcome::Failed);
}

#[test]
fn nothing_outside_the_home_or_of_another_kind_is_moved() {
    let home = Home::new("outside");
    let other = Home::new("outside-other");
    let target = other.rust("app");
    let notes = home.file("notes/a.md");
    let later = now() + DAY_MS;
    let went = RefCell::new(Vec::new());
    for (kind, path) in [
        (Kind::Rust, target.as_path()),
        (Kind::Rust, notes.parent().unwrap()),
        (Kind::Apps, notes.parent().unwrap()),
        (Kind::Xcode, home.0.as_path()),
        (Kind::Rust, &home.0.join("notes/../notes")),
    ] {
        let outcome = clean(
            &home.0,
            &Places::default(),
            kind,
            path,
            later,
            |_| false,
            to_trash(&went),
        );
        assert_eq!(outcome, Outcome::Failed, "{}", path.display());
    }
    assert!(went.borrow().is_empty());
}

#[test]
fn a_project_is_in_use_while_any_of_its_repository_is() {
    let home = Home::new("worked");
    home.file("code/mono/.git/HEAD");
    home.node("code/mono/packages/old");
    home.file("code/mono/packages/new/index.js");
    let known = &mut HashMap::new();
    let project = home.0.join("code/mono/packages/old");
    let used = worked_on(&home.0, &Places::default(), &project, now(), known).unwrap();
    assert!(now() - used < 60_000);
    assert!(known.contains_key(&home.0.join("code/mono")));
    // What was installed is not work.
    let alone = home.0.join("code/alone");
    fs::create_dir_all(alone.join("node_modules/a")).unwrap();
    fs::write(alone.join("node_modules/a/i.js"), "x").unwrap();
    assert_eq!(
        worked_on(&home.0, &Places::default(), &alone, now(), known),
        None
    );
}

#[test]
fn modules_just_installed_in_an_idle_project_are_in_use() {
    let home = Home::new("installed");
    let modules = home.node("code/old");
    let at = |path: &Path, ms: u64| {
        let when = UNIX_EPOCH + std::time::Duration::from_millis(ms);
        fs::File::open(path).unwrap().set_modified(when).unwrap();
    };
    let project = modules.parent().unwrap();
    at(&project.join("package.json"), now() - 90 * DAY_MS);
    let went = RefCell::new(Vec::new());
    let outcome = |now| {
        clean(
            &home.0,
            &Places::default(),
            Kind::Node,
            &modules,
            now,
            |_| false,
            to_trash(&went),
        )
    };
    assert_eq!(outcome(now()), Outcome::Busy);
    assert_eq!(outcome(now() + DAY_MS), Outcome::Busy, "not idle yet");
    assert_eq!(outcome(now() + 61 * DAY_MS), Outcome::Moved);
}

#[cfg(unix)]
#[test]
fn what_could_not_all_be_read_is_taken_as_in_use() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new("closed");
    let target = home.rust("code/app");
    let inside = target.join("debug");
    let mode = |mode| fs::set_permissions(&inside, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    // The system's own account reads all.
    let closed = fs::read_dir(&inside).is_err();
    let measured = measure(&target).newest_ms;
    mode(0o755);
    assert!(!closed || measured.is_none());
    assert!(measure(&target).newest_ms.is_some());
}

#[test]
fn old_downloads_are_counted_not_touched() {
    let home = Home::new("downloads");
    home.file("Downloads/a.zip");
    home.file("Downloads/b/c.bin");
    home.file("Downloads/.hidden");
    let folder = home.0.join("Downloads");
    assert_eq!(older(&folder, now() - DAY_MS, |_| true).unwrap(), (0, 0));
    let (count, size) = older(&folder, now() + DAY_MS, |_| true).unwrap();
    assert_eq!(count, 2);
    assert!(size >= 18_000);
    assert!(older(&home.0.join("none"), now(), |_| true).is_err());
}
