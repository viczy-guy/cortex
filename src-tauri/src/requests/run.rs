//! A request's run: its turn in the queue, its process, what it prints, its
//! end, and the island told along the way.

use super::*;

/// Start what waits, while fewer than [`MAX_RUNNING`] run. A request is
/// counted as running from the moment it leaves the queue.
pub(super) fn pump(app: &AppHandle) {
    loop {
        let job = {
            let state = app.state::<RequestsState>();
            let mut inner = state.lock();
            if inner.closing || inner.running.len() >= MAX_RUNNING {
                return;
            }
            let Some(job) = inner.queue.pop_front() else {
                return;
            };
            inner.running.insert(
                job.id.clone(),
                Running {
                    pid: None,
                    stopped: false,
                },
            );
            job
        };
        spawn(app, job);
    }
}

fn spawn(app: &AppHandle, job: Job) {
    let state = app.state::<RequestsState>();
    let (path, stopped) = {
        let inner = state.lock();
        let stopped = inner.closing || inner.running.get(&job.id).is_none_or(|r| r.stopped);
        (inner.found.get(&job.agent).cloned().flatten(), stopped)
    };
    let started = match path {
        // Stopped, or Ferlo quitting, before it started: it never does.
        _ if stopped => Err(String::new()),
        None => Err(MISSING_AGENT.to_owned()),
        // The folder you trusted, still: not another one a link now points at.
        Some(_) if folder_of(&job.folder).as_deref() != Ok(job.folder.as_str()) => {
            Err(FOLDER_CHANGED.to_owned())
        }
        Some(path) => start_process(&path, &job),
    };
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            let mut inner = state.lock();
            let stopped = inner.running.remove(&job.id).is_some_and(|r| r.stopped);
            if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
                let never_started = error.is_empty();
                if !stopped && !never_started {
                    record.error = Some(error);
                }
                record.finish(now_ms(), stopped || never_started, "");
            }
            persist(&inner.saved);
            drop(inner);
            emit_view(app);
            emit_done(app, &job.id);
            return;
        }
    };
    app.state::<AppState>().open_request(&job.id);
    {
        let mut inner = state.lock();
        let closing = inner.closing;
        let stopped = match inner.running.get_mut(&job.id) {
            Some(running) => {
                running.pid = Some(child.id());
                running.stopped || closing
            }
            None => true,
        };
        if stopped {
            // Stopped while it started: it ends now, and is told as stopped.
            kill_tree(child.id(), true);
        } else if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            record.state = RunState::Running;
            if let Some(session) = &job.resume {
                record.session = Some(session.clone());
            }
        }
    }
    emit_view(app);
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            let prompt = job.prompt.clone();
            // Its own thread: a CLI busy printing must not stall this write.
            std::thread::spawn(move || {
                let _ = stdin.write_all(prompt.as_bytes());
            });
        }
        let errors = stderr.map(|pipe| std::thread::spawn(move || tail(pipe)));
        let reader = stdout.map(|pipe| {
            let app = app.clone();
            let job = job.clone();
            std::thread::spawn(move || follow(&app, &job, pipe))
        });
        let _ = child.wait();
        let said = errors
            .and_then(|t| join_within(t, DRAIN))
            .unwrap_or_default();
        if let Some(reader) = reader {
            join_within(reader, DRAIN);
        }
        finish(&app, &job, &said);
    });
}

/// Every output line, through the agent's reader, into the record.
fn follow(app: &AppHandle, job: &Job, pipe: impl Read) {
    let mut reader = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return,
            // Too long to be an event: the rest of it is skipped unread.
            Ok(_) if line.len() > MAX_LINE => {
                if line.last() != Some(&b'\n') && !skip_line(&mut reader) {
                    return;
                }
            }
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let updates = match job.agent {
                    Agent::ClaudeCode => core::read_claude(text.trim()),
                    Agent::Codex => core::read_codex(text.trim()),
                };
                if !updates.is_empty() {
                    on_updates(app, job, &updates);
                }
            }
        }
    }
}

/// Consume up to the next line break, keeping nothing. `false` at the end.
pub(super) fn skip_line(reader: &mut impl BufRead) -> bool {
    loop {
        let (found, used) = match reader.fill_buf() {
            Ok([]) | Err(_) => return false,
            Ok(buf) => match buf.iter().position(|b| *b == b'\n') {
                Some(at) => (true, at + 1),
                None => (false, buf.len()),
            },
        };
        reader.consume(used);
        if found {
            return true;
        }
    }
}

/// The thread's result if it ends within `wait`; else it is left behind.
pub(crate) fn join_within<T>(handle: JoinHandle<T>, wait: Duration) -> Option<T> {
    let started = Instant::now();
    while !handle.is_finished() {
        if started.elapsed() >= wait {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    handle.join().ok()
}

fn start_process(path: &Path, job: &Job) -> Result<std::process::Child, String> {
    let start = match &job.resume {
        Some(session) => Start::Resume(session),
        None => Start::New(&job.id),
    };
    let args = match job.agent {
        Agent::ClaudeCode => {
            let relay = crate::hooks::hook_binary_path()?;
            if !relay.is_file() {
                return Err(MISSING_RELAY.into());
            }
            let settings = cortex_core::hooks::request_settings(
                &relay.to_string_lossy(),
                &job.id,
                job.ultracode,
            )
            .to_string();
            core::claude_args(&job.model, job.mode, &job.effort, start, &settings)
        }
        Agent::Codex => {
            // Listed where it will run: a server the folder's own settings
            // add must be turned off too.
            let mcp = run_quiet(
                path,
                &["mcp", "list", "--json"],
                Path::new(&job.folder),
                None,
                Duration::from_secs(10),
            )
            .and_then(|list| core::codex_mcp_servers(&list))
            .ok_or(CODEX_MCP)?;
            core::codex_args(&job.model, job.mode, &job.effort, &job.folder, start, &mcp)
        }
    };
    let mut command = Command::new(path);
    command
        .args(args)
        .current_dir(&job.folder)
        .env(core::ENV_VAR, &job.id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.env("PATH", agent_path());
    // Dev aid: the agent's own home (its sign-in) while Ferlo runs from a
    // throwaway one.
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    #[cfg(unix)]
    {
        // Its own process group: Stop ends the agent and what it started.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    crate::github::no_console(&mut command);
    command.spawn().map_err(|e| e.to_string())
}

/// What one line of output said: into the record, and for Codex onto the
/// island as session events. A request already over takes nothing more.
fn on_updates(app: &AppHandle, job: &Job, updates: &[Update]) {
    let state = app.state::<RequestsState>();
    let (emit, island) = {
        let mut inner = state.lock();
        let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) else {
            return;
        };
        if record.state.is_over() {
            return;
        }
        let mut events = Vec::new();
        for update in updates {
            record.apply(update);
            if job.agent == Agent::Codex {
                events.extend(core::codex_events(
                    &job.id,
                    &job.folder,
                    &job.prompt,
                    record.session.as_deref(),
                    update,
                ));
            }
        }
        // Under the same lock as the record: a late line never brings a
        // session back after its request ended. AppState never waits on this
        // lock, so the order is safe.
        let board = app.state::<AppState>();
        for event in &events {
            board.apply_event(event);
        }
        let telling = updates.iter().any(|u| {
            matches!(
                u,
                Update::Result { .. } | Update::Error(_) | Update::Session(_)
            )
        });
        (
            telling || inner.last_emit.is_none_or(|at| at.elapsed() >= EMIT_EVERY),
            !events.is_empty(),
        )
    };
    if island {
        crate::server::emit_state(app);
    }
    if emit {
        emit_view(app);
    }
}

fn finish(app: &AppHandle, job: &Job, said: &str) {
    let state = app.state::<RequestsState>();
    let (session, review) = {
        let mut inner = state.lock();
        let stopped = inner.running.remove(&job.id).is_some_and(|r| r.stopped);
        let closing = inner.closing;
        let (session, review) = match inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            Some(record) => {
                record.finish(now_ms(), stopped, said);
                let review = !closing && record.wants_review();
                if review {
                    record.review = Some(Review {
                        state: ReviewState::Running,
                        points: Vec::new(),
                        error: None,
                        dismissed: false,
                    });
                }
                let review = review.then(|| record.clone());
                // Kept for the reviewer only: memory, not the log.
                record.changes = String::new();
                (record.session.clone(), review)
            }
            None => (None, None),
        };
        persist(&inner.saved);
        (session, review)
    };
    if let Some(record) = review {
        start_review(app, record);
    }
    let board = app.state::<AppState>();
    board.close_request(&job.id);
    if let Some(event) = session.and_then(|s| core::session_end(job.agent, &s)) {
        board.apply_event(&event);
        crate::server::emit_state(app);
    }
    emit_view(app);
    emit_done(app, &job.id);
    pump(app);
}

pub(super) fn emit_done(app: &AppHandle, id: &str) {
    let record = app
        .state::<RequestsState>()
        .lock()
        .saved
        .log
        .iter()
        .find(|r| r.id == id)
        .cloned();
    if let Some(record) = record {
        let _ = app.emit(DONE_EVENT, record);
    }
}

/// The last [`STDERR_KEEP`] bytes a CLI wrote on its error output.
pub(super) fn tail(mut pipe: impl Read) -> String {
    let mut kept: VecDeque<u8> = VecDeque::new();
    let mut chunk = [0u8; 4096];
    while let Ok(read) = pipe.read(&mut chunk) {
        if read == 0 {
            break;
        }
        kept.extend(&chunk[..read]);
        let over = kept.len().saturating_sub(STDERR_KEEP);
        kept.drain(..over);
    }
    String::from_utf8_lossy(kept.make_contiguous()).into_owned()
}
