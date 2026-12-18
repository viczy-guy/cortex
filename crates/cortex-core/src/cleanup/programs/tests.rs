use super::*;

const ME: u32 = 900;
const HOUR: u64 = 3600;

fn program(pid: u32, parent: u32, age_secs: u64, args: &str) -> Program {
    let path = args.split(' ').next().unwrap().to_owned();
    Program {
        pid,
        parent,
        age_secs,
        path,
        args: args.to_owned(),
        mark: None,
    }
}
fn claude(by: u32, program: Program) -> Program {
    let agent = Agent::Claude;
    Program {
        mark: Some(Mark {
            agent,
            by: (by > 0).then_some(by),
        }),
        ..program
    }
}
fn codex(program: Program) -> Program {
    let mark = Mark {
        agent: Agent::Codex,
        by: None,
    };
    Program {
        mark: Some(mark),
        ..program
    }
}
fn names(programs: &[Program]) -> Vec<String> {
    left(programs, ME).into_iter().map(|one| one.name).collect()
}

/// A terminal (20), its shell (21) and Claude Code (30) in it, for a day.
fn conversation() -> Vec<Program> {
    vec![
        program(
            20,
            1,
            99 * HOUR,
            "/Applications/iTerm.app/Contents/MacOS/iTerm2",
        ),
        program(21, 20, 24 * HOUR, "-zsh"),
        program(30, 21, 24 * HOUR, "/opt/bin/claude"),
    ]
}

#[test]
fn a_server_an_open_conversation_left_running_is_one_line_with_all_it_started() {
    let mut all = conversation();
    all.extend([
        program(40, 30, 3 * HOUR, "/bin/zsh -c npm"),
        claude(30, program(41, 40, 3 * HOUR, "npm run dev --token=abc")),
        claude(30, program(42, 41, 3 * HOUR, "node /code/api/server.js")),
        claude(30, program(43, 40, 3 * HOUR, "tee log")),
    ]);
    let left = left(&all, ME);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "npm run dev");
    assert!(left[0].open);
    // Neither the shell, the conversation nor your terminal.
    assert_eq!(left[0].all, [41, 42, 43]);
}

#[test]
fn what_an_open_conversation_is_still_doing_is_not_left() {
    let mut all = conversation();
    all.push(claude(30, program(41, 30, AT_WORK_SECS - 1, "cargo build")));
    assert!(names(&all).is_empty());
}

#[test]
fn the_servers_of_an_open_conversation_s_tools_are_never_shown_until_it_ends() {
    let mut all = conversation();
    let server = claude(0, program(41, 30, 24 * HOUR, "uv tool mcp-server"));
    all.push(server.clone());
    assert!(names(&all).is_empty());

    // The conversation gone, they are nobody's.
    let orphan = Program {
        parent: 1,
        ..server
    };
    let left = left(&[orphan], ME);
    assert_eq!(left.len(), 1);
    assert!(!left[0].open);
}

#[test]
fn what_runs_on_after_its_conversation_ended_says_so() {
    let vite = claude(30, program(41, 1, 20 * HOUR, "node /code/web/vite.js"));
    assert!(!left(std::slice::from_ref(&vite), ME)[0].open);
    // Its number is another program's now, started after it.
    let other = program(30, 1, HOUR, "/usr/bin/other");
    assert!(!left(&[vite.clone(), other], ME)[0].open);
    // Put aside (nohup), its conversation still there.
    let mut all = conversation();
    all.push(vite);
    assert!(left(&all, ME)[0].open);
    // Just left: it may be ending.
    assert!(names(&[claude(30, program(41, 1, ENDING_SECS - 1, "npm test"))]).is_empty());
}

#[test]
fn codex_s_commands_are_found_too() {
    let mut all = conversation();
    all.extend([
        program(50, 21, 9 * HOUR, "/opt/bin/codex"),
        program(51, 50, 2 * HOUR, "/bin/bash -lc bun"),
        codex(program(52, 51, 2 * HOUR, "bun run dev")),
    ]);
    let left = left(&all, ME);
    assert_eq!((left.len(), left[0].agent), (1, Agent::Codex));
    assert!(left[0].open);
    assert!(!super::left(&[codex(program(52, 1, 2 * HOUR, "bun run dev"))], ME)[0].open);
}

#[test]
fn your_own_programs_are_never_an_agent_s() {
    let mut all = conversation();
    all.push(program(60, 21, 9 * HOUR, "npm run dev"));
    assert!(names(&all).is_empty());
}

#[test]
fn what_one_command_started_together_waits_for_its_newest() {
    let mut all = conversation();
    all.extend([
        program(40, 30, 3 * HOUR, "/bin/zsh -c npm"),
        claude(30, program(41, 40, 3 * HOUR, "npm run dev")),
        claude(30, program(42, 40, 60, "cargo build")),
    ]);
    assert!(names(&all).is_empty());
}

#[test]
fn ferlo_an_app_and_what_others_share_are_never_stopped() {
    let app = "/Applications/Editor.app/Contents/MacOS/Editor";
    for args in [app, "tmux new", "/usr/bin/ssh-agent -l"] {
        assert!(
            names(&[claude(0, program(41, 1, HOUR, args))]).is_empty(),
            "{args}"
        );
    }
    let ferlo = claude(30, program(41, 1, HOUR, "/code/target/debug/cortex-app"));
    let under = claude(30, program(ME, 41, HOUR, "cortex-app"));
    assert!(names(&[ferlo, under]).is_empty());
    let top = claude(30, program(41, 1, HOUR, "npm run dev"));
    let shared = claude(30, program(42, 41, HOUR, "/opt/bin/tmux"));
    assert!(names(&[top, shared]).is_empty());
}

#[test]
fn a_loop_of_parents_ends() {
    let a = claude(0, program(41, 42, HOUR, "a"));
    let b = claude(0, program(42, 41, HOUR, "b"));
    let _ = left(&[a, b], ME);
}

#[test]
fn a_name_never_shows_what_may_be_a_secret() {
    for (args, path, want) in [
        ("npm run dev", "npm", "npm run dev"),
        ("node /a/node_modules/.bin/vite --port 1420", "node", "vite"),
        (
            "/opt/homebrew/bin/python3.12 -m http.server 80",
            "/opt/homebrew/bin/python3.12",
            "http.server",
        ),
        ("Python -u /a/manage.py runserver", "/x/Python", "manage"),
        ("/a b/My Tool serve", "/a b/My Tool", "My Tool"),
        ("psql postgres://me:s3cret@db/x", "psql", "psql"),
        ("curl -H Authorization:Bearer", "curl", "curl"),
        ("server s3cr3tT0ken", "server", "server"),
        ("server hunterhunter", "server", "server"),
        ("bun run dev", "bun", "bun run dev"),
        (
            "node /a/My Big Code/web/node_modules/.bin/vite --port 1",
            "node",
            "vite",
        ),
        ("node /a/server aGVs/bG8gd29y", "node", "server"),
        ("node /a/server hunter.js", "node", "server"),
        ("bash /a/watch.sh", "/bin/bash", "watch"),
        ("sh -c hunter", "/bin/sh", "sh"),
        ("node run'x' dev", "node", "node"),
        ("node -e require('x').listen('s3cret')", "node", "node"),
        ("", "/usr/bin/thing", "thing"),
    ] {
        assert_eq!(name(args, path), want, "{args}");
    }
}

#[test]
fn only_the_environment_is_read_for_the_mark() {
    let list =
        "   41     1 02-03:04:05 /usr/bin/node\n   42     1    05:06 grep\n   43 1 00:01 gone\n";
    let args = "   41 node server.js\n   42 grep CLAUDECODE=1 notes\n";
    let env = "   41 node server.js HOME=/me CLAUDECODE=1 CLAUDE_PID=30 X=1\n   42 grep CLAUDECODE=1 notes HOME=/me\n   43 gone CLAUDECODE=1\n";
    let read = read(list, args, env);
    assert_eq!(read.len(), 3);
    assert_eq!(read[0].age_secs, 2 * 86_400 + 3 * 3600 + 4 * 60 + 5);
    assert_eq!(
        read[0].mark,
        Some(Mark {
            agent: Agent::Claude,
            by: Some(30)
        })
    );
    assert_eq!(read[1].age_secs, 306);
    // In what it was asked, not in its environment; and one whose arguments are not known.
    assert_eq!((read[1].mark, read[2].mark), (None, None));
}

#[test]
fn where_it_works_is_read_for_each() {
    let folders = folders("p41\nfcwd\nn/code/my api\np42\nfcwd\nnunknown\n");
    assert_eq!(folders[&41], "/code/my api");
    assert_eq!(folders.len(), 1);
}

#[test]
fn an_app_s_memory_is_all_of_it_and_ferlo_and_the_finder_stay() {
    let browser = "/Applications/Big Browser.app/Contents";
    let mut all = vec![
        program(10, 1, HOUR, "x"),
        program(11, 10, HOUR, "x"),
        program(12, 1, HOUR, "x"),
        program(ME, 1, HOUR, "x"),
        program(13, 1, HOUR, "x"),
        program(9, 1, HOUR, "x"),
    ];
    all[0].path = format!("{browser}/MacOS/Big Browser");
    all[1].path = format!("{browser}/Frameworks/Helper.app/Contents/MacOS/Helper");
    // Opened from where it was downloaded.
    all[2].path = "/Users/me/Downloads/Tool.app/Contents/MacOS/Tool".into();
    all[3].path = "/Applications/Ferlo.app/Contents/MacOS/cortex-app".into();
    all[4].path = "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder".into();
    // A helper beside the app, started before it.
    all[5].path = format!("{browser}/MacOS/Helper");
    let memory = HashMap::from([(10, 100), (11, 50), (12, 95), (ME, 90), (13, 9)]);
    let apps = apps(&all, &memory, ME);
    let seen: Vec<_> = apps
        .iter()
        .map(|a| (a.pid, a.name.as_str(), a.bytes, a.stays))
        .collect();
    assert_eq!(
        seen,
        [
            (9, "Big Browser", 150, None),
            (12, "Tool", 95, None),
            (ME, "Ferlo", 90, Some(Stays::Ferlo)),
            (13, "Finder", 9, Some(Stays::Mac)),
        ]
    );
    assert_eq!(apps[0].mains, [9, 10]);
}
