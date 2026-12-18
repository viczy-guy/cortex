# Cortex — guide for AI coding agents

Cortex is a Tauri 2 desktop app (macOS, Windows, Linux): a small island at the
top of the screen that shows AI coding agent sessions and lets the user approve
permissions and answer questions. Read `docs/SPEC.md` before changing behavior.

## Where things are

- `crates/cortex-core/` — domain logic (events, sessions, approvals, diffs, hook
  merge). Pure Rust: no I/O, no Tauri. Everything here is unit-tested.
- `crates/cortex-hook/` — the relay agents call on every hook event.
- `src-tauri/` — the Tauri shell (`cortex-app`): socket server, state, file I/O,
  OS integration, commands.
- `src/` — the island UI (strict TypeScript, no framework). `src/shared/ipc.ts`
  is the only place the UI calls Rust. Settings' pages (`src/settings/parts.ts`)
  are the same in its window and in the island: their CSS holds under `.kit` only.
- `docs/` — `SPEC.md` (how it behaves), `PROTOCOL.md` (for other agents to
  talk to Ferlo), `adr/` (decisions); `docs/visao/` is the product vision and
  phases, in Portuguese; `ROADMAP.md`, what is planned.

## Rules

- **Business logic lives in `cortex-core`**, never in the UI or in `src-tauri`
  glue. If it can be a pure function, it is one, with tests.
- **No new dependencies** (Rust or npm) without being asked. Prefer 50 lines of
  code over a crate. Never add git dependencies.
- **The hook never blocks the agent**: any failure in `cortex-hook` means exit 0
  with no output.
- **Every text the user sees is in English and Portuguese** (#154): add its
  key to both tables (`src/shared/i18n/en.ts`, `pt.ts`) and draw it with `t()`;
  `npm run check` fails when a table misses a key. Atlantis resource names
  are in `KINDS` (`src/island/atlantis/plans.ts`), both languages too. Rust draws only
  the menu-bar item, the Settings title, a suggestion's kind in its issue
  title, a review's last line and the questions the system asks
  (`src-tauri/src/language.rs`); a
  fixed message it sends to the UI gets its Portuguese in `FROM_RUST` or
  `FROM_RUST_PATTERNS` (`src/shared/i18n/index.ts`), shown through `fromRust()`.
- **Hook payloads are untrusted**: validate in Rust; the UI sets dynamic data
  with `textContent` only (use `el()` from `src/shared/dom.ts`), never innerHTML
  (ESLint rejects it).
- **Never write to the user's files** (e.g. `~/.claude/settings.json`) outside
  the reviewed installer flow in `src-tauri/src/hooks.rs`. The two other
  changes move to the system's Trash, once the user confirmed: a stopped
  conversation (`src-tauri/src/transcripts/tidy.rs`, #262), and what can be
  made again, in Cleanup (`src-tauri/src/cleanup.rs`, #310).
- **What leaves the user less protected is asked by the system**
  (`src-tauri/src/question.rs`, #311), never only by a page.
- Platform code is `cfg`-gated and must compile on macOS, Linux and Windows.
- Don't restyle or restructure what you were not asked to touch. Keep diffs small.
- Comments state constraints the code can't show — not what the next line does.

## How to work

- Read the code you are about to change, and its tests, before editing. Match
  the style already in the file.
- Smallest diff that does the job. Findings outside the task go in your final
  summary, not in the diff.
- Verify, don't assume. If a check cannot run in your sandbox (the
  `cortex-hook` socket test needs to bind a socket), say so explicitly — never
  report it as passed.
- If the task is ambiguous or looks wrong on anything touching security or
  user files, stop and say so in the summary instead of guessing.

## Patterns in this codebase

- **Time is an argument.** Core functions take `now_ms: u64`; nothing in
  `cortex-core` reads a clock. That is what makes the tests deterministic.
- **Untrusted input.** Parse leniently on unknown fields, strictly on the ones
  we use; cap every size (see the `MAX_*` constants); invalid input is dropped
  or `None`, never a panic.
- **Errors.** Small enums with a manual `Display` in core; `Result<T, String>`
  at the Tauri command boundary. No `unwrap`/`expect` outside tests, except on
  invariants (a poisoned mutex).
- **File writes.** A private helper takes the path explicitly and writes via
  temp file + rename; the public function only resolves the real path. Tests
  run against a temp directory, never the real home.
- **UI.** State comes from Rust snapshots; TypeScript holds view state only.
  DOM is built with `el()` / `button()`; colors and sizes come from
  `src/theme/tokens.css`, never hardcoded.
- **Tests** ship with the change and are named as sentences
  (`a_moved_binary_updates_entries_in_place`).
- **Two places know which events block:** `HookEvent::is_blocking` in
  `cortex-core` and `blocking_kind` in `cortex-hook`. Change both together.

## Layout

Common practice for Rust workspaces and Tauri 2 apps: the target, reached
module by module through #232. A module not converted yet stays as it is:
never reorganize files as part of an unrelated change; a conversion is a
pull request of its own, code moved only.

- **Cargo:** one flat workspace, crates side by side in `crates/`; the app
  stays in `src-tauri/`, where Tauri expects it. Versions and shared
  dependencies live in the root `Cargo.toml`.
- **A Rust module that outgrows one subject becomes a folder:** `requests.rs`
  stays its root (what the rest of the crate uses, re-exported) and
  `requests/cli.rs`, `requests/log.rs`… hold the parts. The 2018-edition
  layout: no `mod.rs`. Split by subject, never by kind; past about 800 lines
  of code, a file is due for it.
- **The Tauri app:** `src-tauri/src/lib.rs` builds and runs the app (plugins,
  commands, windows), `main.rs` only calls it, as in Tauri 2's template. Each
  subject's commands live in its module, thin over `cortex-core`.
- **UI:** a folder per window (`src/island`, `src/settings`, `src/splash`);
  inside, a folder per feature with its code and its CSS side by side;
  what windows share in `src/shared`. Three levels deep at most.
- **Tests** sit with the code: in Rust, a `#[cfg(test)] mod tests` at the
  end of the file, or a `tests.rs` beside it once the file is a folder.

## Before you finish

All of these must pass; warnings are errors:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run check
```

Do not commit, push, or change git configuration — leave the changes in the
working tree and end with a short summary of what you changed and why.
