//! The running programs and the memory of a Mac, asked to its own tools, and
//! what is done with them: asked to end or to quit, never forced.

use super::output;
use cortex_core::cleanup::memory::{by_program, memory, Memory};
use cortex_core::cleanup::programs::{app_of, read, App, Program};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// Each of the Mac's own tools answers within this.
const WAIT: Duration = Duration::from_secs(20);
/// How long one asked to end, or to quit, is waited for.
const ENDING: Duration = Duration::from_secs(5);
/// Emptying a large Trash.
const EMPTYING: Duration = Duration::from_secs(15 * 60);

fn say(program: &str, args: &[&str]) -> Option<String> {
    let (ok, text) = output(Path::new(program), args, WAIT)?;
    ok.then_some(text)
}

/// Whether a program runs from `folder`, now; yes when it cannot be known.
pub fn runs_from(folder: &Path) -> bool {
    let programs = programs();
    let Some(inside) = folder.to_str().map(|folder| format!("{folder}/")) else {
        return true;
    };
    // Started by a path from where it was ("target/debug/app", as `cargo run` does).
    let loose = |p: &&Program| !p.path.starts_with('/') && p.path.contains('/');
    let pids: Vec<u32> = programs.iter().filter(loose).map(|p| p.pid).collect();
    let at = folders(&pids);
    let from_there = |p: &Program| {
        // Where it was is not known: it may be in there.
        at.get(&p.pid).is_none_or(|at| {
            let whole = Path::new(at).join(&p.path);
            // Its file replaced or gone since: by its name.
            let real = whole.canonicalize().unwrap_or(whole);
            real.starts_with(folder)
        })
    };
    programs.is_empty()
        || programs.iter().any(|p| {
            p.path.starts_with(&inside) || p.args.contains(&inside) || loose(&p) && from_there(p)
        })
}

/// None when the Mac did not say.
pub fn programs() -> Vec<Program> {
    let ps = |args: &[&str]| say("/bin/ps", args);
    let all = || {
        // The arguments first: what changed between the two has no mark.
        let args = ps(&["-xww", "-o", "pid=,command="])?;
        let with_env = ps(&["-xwwE", "-o", "pid=,command="])?;
        let list = ps(&["-xww", "-o", "pid=,ppid=,etime=,comm="])?;
        Some(read(&list, &args, &with_env))
    };
    all().unwrap_or_default()
}

pub fn memory_now() -> Option<Memory> {
    let sizes = ["-n", "hw.memsize", "kern.memorystatus_vm_pressure_level"];
    memory(
        &say("/usr/sbin/sysctl", &sizes)?,
        &say("/usr/bin/vm_stat", &[])?,
    )
}

pub fn memory_by_program() -> HashMap<u32, u64> {
    by_program(&say("/usr/bin/top", &["-l", "1", "-stats", "pid,mem"]).unwrap_or_default())
}

pub fn folders(pids: &[u32]) -> HashMap<u32, String> {
    if pids.is_empty() {
        return HashMap::new();
    }
    let pids = joined(pids, ",");
    let args = ["-a", "-d", "cwd", "-p", &pids, "-Fpn"];
    // It answers for the ones it can, and says no when one is gone.
    let text = output(Path::new("/usr/sbin/lsof"), &args, WAIT);
    cortex_core::cleanup::programs::folders(&text.map(|(_, text)| text).unwrap_or_default())
}

fn joined(pids: &[u32], with: &str) -> String {
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    pids.join(with)
}

/// Ask them to end; whether all did.
pub fn end(pids: &[u32]) -> bool {
    let mut args = vec!["-TERM".to_owned()];
    args.extend(pids.iter().filter(|pid| **pid > 1).map(u32::to_string));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let _ = output(Path::new("/bin/kill"), &args, WAIT);
    gone(pids)
}

fn gone(pids: &[u32]) -> bool {
    let start = Instant::now();
    let pids = joined(pids, ",");
    loop {
        // It says no when none is left; with no answer, they may all be there.
        let left = output(Path::new("/bin/ps"), &["-o", "pid=", "-p", &pids], WAIT);
        if left.is_some_and(|(_, text)| text.trim().is_empty()) {
            return true;
        }
        if start.elapsed() >= ENDING {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The ones the Mac itself counts as open apps, by the name it shows them by.
/// One with no icon in the Dock only from an "Applications" folder: elsewhere
/// they are the Mac's own pieces.
pub fn opened(apps: Vec<App>) -> Vec<App> {
    use tauri_nspanel::objc2::rc::autoreleasepool;
    use tauri_nspanel::objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication};
    autoreleasepool(|_| {
        let named = |mut app: App| {
            let yours = app_of(&format!("{}/", app.bundle)).is_some();
            let (pid, open) = app.mains.iter().find_map(|&pid| {
                let number = i32::try_from(pid).ok()?;
                let open = NSRunningApplication::runningApplicationWithProcessIdentifier(number)?;
                let policy = open.activationPolicy();
                let shown = policy == NSApplicationActivationPolicy::Regular
                    || yours && policy == NSApplicationActivationPolicy::Accessory;
                shown.then_some((pid, open))
            })?;
            app.pid = pid;
            if let Some(name) = open.localizedName() {
                app.name = name.to_string();
            }
            Some(app)
        };
        apps.into_iter().filter_map(named).collect()
    })
}

/// What your disk has free as the Finder says it: what the Mac clears by
/// itself when the space is needed counts too.
pub fn free(home: &Path) -> Option<u64> {
    use tauri_nspanel::objc2::rc::autoreleasepool;
    use tauri_nspanel::objc2_foundation::{
        NSArray, NSNumber, NSString, NSURLVolumeAvailableCapacityForImportantUsageKey, NSURL,
    };
    let home = home.to_str()?;
    autoreleasepool(|_| {
        // SAFETY: a constant of Foundation's, there since macOS 10.13.
        let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
        let url = NSURL::fileURLWithPath(&NSString::from_str(home));
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[key]))
            .ok()?;
        let free = values.objectForKey(key)?.downcast::<NSNumber>().ok()?;
        u64::try_from(free.longLongValue()).ok().filter(|n| *n > 0)
    })
}

/// Quit the app at `bundle` as its own menu does: it may ask you to save first.
pub fn quit(pid: u32, bundle: &str) -> bool {
    use tauri_nspanel::objc2::rc::autoreleasepool;
    use tauri_nspanel::objc2_app_kit::NSRunningApplication;
    let Ok(number) = i32::try_from(pid) else {
        return false;
    };
    let asked = autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(number)
            .filter(|app| {
                // The very one asked: another may have its number by now.
                let path = app.bundleURL().and_then(|url| url.path());
                path.is_some_and(|path| path.to_string() == bundle)
            })
            .is_some_and(|app| app.terminate())
    });
    asked && gone(&[pid])
}

/// What the Trash takes; none when the Mac does not let Ferlo look in it.
pub fn trash_bytes(home: &Path) -> Option<u64> {
    let trash = home.join(".Trash");
    std::fs::read_dir(&trash).ok()?;
    Some(super::disk::measure(&trash).bytes)
}

/// Through the Finder, as its own "Empty Trash": only it may (the Mac asks
/// you once whether Ferlo can ask it). An empty one, which the Finder would
/// answer with an error, is done. It ends only once the Trash is empty: what
/// goes there next is not to be lost with it.
pub fn empty_trash() -> bool {
    let wait = EMPTYING.as_secs();
    let script = [
        "-e",
        &format!("with timeout of {wait} seconds"),
        "-e",
        "tell application \"Finder\"",
        "-e",
        "if (count of items of trash) > 0 then empty trash",
        "-e",
        "repeat 240 times",
        "-e",
        "if (count of items of trash) = 0 then return",
        "-e",
        "delay 0.5",
        "-e",
        "end repeat",
        "-e",
        "error \"not empty\"",
        "-e",
        "end tell",
        "-e",
        "end timeout",
    ];
    output(Path::new("/usr/bin/osascript"), &script, EMPTYING).is_some_and(|(ok, _)| ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_core::cleanup::programs::left;
    use std::process::{Command, Stdio};

    /// Run apart by the test below: Apple's own programs hide their marks.
    #[test]
    #[ignore = "a program for the test below"]
    fn only_sleeps() {
        std::thread::sleep(Duration::from_secs(600));
    }

    #[test]
    fn what_an_agent_s_command_started_is_found_and_ends_when_asked() {
        // Marked as Claude Code marks them, by one that is not there any more.
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "cleanup::mac::tests::only_sleeps"])
            .env("CLAUDECODE", "1")
            .env("CLAUDE_PID", "1999999")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(400));
        let all = programs();
        let mut mine = all.into_iter().find(|p| p.pid == pid).unwrap();
        assert!(mine.mark.is_some_and(|mark| mark.by == Some(1_999_999)));
        assert!(
            left(std::slice::from_ref(&mine), 0).is_empty(),
            "just started"
        );
        mine.age_secs = 3600;
        let found = left(&[mine], 0);
        assert_eq!((found[0].pid, found[0].open), (pid, false));

        let waited = std::thread::spawn(move || child.wait());
        assert!(end(&found[0].all));
        assert!(!waited.join().unwrap().unwrap().success());
    }

    #[test]
    fn a_program_started_by_a_path_from_where_it_was_is_found_accents_and_all() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let root = root.join(format!("ferlo-código-{}", std::process::id()));
        let target = root.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), target.join("app")).unwrap();
        assert!(!runs_from(&target));
        for program in ["target/app".into(), target.join("app")] {
            let mut child = Command::new(program)
                .args(["--ignored", "--exact", "cleanup::mac::tests::only_sleeps"])
                .current_dir(&root)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            std::thread::sleep(Duration::from_millis(400));
            let found = runs_from(&target);
            child.kill().unwrap();
            child.wait().unwrap();
            assert!(found);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_mac_says_its_memory() {
        let memory = memory_now().unwrap();
        assert!(memory.used > 0 && memory.used <= memory.total);
        assert!(memory_by_program().len() > 10);
        assert!(free(Path::new("/")).is_some());
        let me = std::process::id();
        let here = std::env::current_dir().unwrap();
        assert_eq!(folders(&[me])[&me], here.to_string_lossy());
    }
}
