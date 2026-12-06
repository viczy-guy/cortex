<div align="center">

# Ferlo

**A small island at the top of your screen that keeps an eye on your AI coding
agents and your pull requests — on macOS, Windows and Linux.**

Watch Claude Code at work, approve its permissions and answer its questions
from the island, start Claude Code or the Codex there, and follow GitHub and
Atlantis, without leaving what you are doing.

<img src="docs/releases/v0.12.0-island.png" width="520" alt="Ferlo's island open on Notices: tabs Notices, Agents, PRs and Atlantis with their counts; a pull request whose build failed, with its checks; Claude Code waiting; a review request">

</div>

---

> **Status: early development, used every day on macOS.**
> **[Download the latest release](https://github.com/viczy-guy/cortex/releases/latest)**:
> tested by hand on macOS; the Windows and Linux installers are checked by CI
> but not yet tried on real machines. Follow the [roadmap](docs/ROADMAP.md).

## What it does

- **Notices, in line.** Each says who, what happened and where: an agent
  finished, needs you or failed; a review request; a failed check; an Atlantis
  plan. A number on the mascot counts what you have not seen.
- **Approvals in words.** "Claude Code wants to run a command", in which
  folder, and what runs: Allow, Deny or Always, from the island.
- **Every conversation.** The Claude Code and Codex conversations on this
  computer, with their history; continue one in the island's terminal, or
  start a new one from the island.
- **GitHub from the island.** Review requests and change requests within
  seconds, mentions, comments and assignments usually within a minute;
  approve, request changes or reply as your account, through `gh`.
- **Atlantis.** Where a pull request's plan stands and what it changes, by
  project; Run plan, and Apply… after reading the exact comment it posts.
- **Yours.** Twenty-one mascots with volume that follow the mouse and react to
  a click, sounds you pick, English and Portuguese, a Settings window that
  follows the system, dark or light.

## Why

AI coding agents work for minutes at a time and then wait for you: a permission
to run a command, a question with options, a finished task. Ferlo keeps that
conversation at the top of your screen in a small, quiet island — so you never
babysit a terminal again, and never miss the moment you are needed.

Inspired by the excellent [coucou](https://github.com/Louis-CFM/coucou) (MIT),
rebuilt from scratch as a single cross-platform codebase with its own identity.

## Principles

- **Never block the agent.** If Ferlo is not running, the hook exits instantly.
- **Private by design.** No telemetry, no account, no server. Secrets live in the
  OS vault (Keychain / Credential Manager / Secret Service). The app only talks
  to services you configure.
- **Light or it doesn't ship.** 0% CPU while hidden, low memory, tiny binary.
  Tauri 2 (Rust core + system WebView), not Electron.
- **Minimal dependencies, audited in CI.** A known vulnerability fails the build.

## Architecture

```
Claude Code ──hooks──▶ cortex-hook (tiny Rust relay)
                           │ newline-delimited JSON
                           ▼
            Unix socket / named pipe (your user only)
                           │
                 ┌─────────▼─────────┐
                 │  Ferlo (Tauri 2)  │
                 │  cortex-core:     │
                 │  sessions, diffs, │
                 │  approval queue   │
                 └─────────┬─────────┘
                           ▼
                 Island UI (transparent,
                 always-on-top, never steals focus)
```

| Crate | Role |
|---|---|
| `crates/cortex-core` | Domain logic: events, session state machine, approvals, diff stats. Pure Rust, no Tauri, fully unit-tested. |
| `crates/cortex-hook` | The relay agents call on every hook event. Single static binary, exits instantly when the app is absent. |
| `src-tauri` (`cortex-app`) | The Tauri shell: socket server, state, windows, OS integration. |
| `src/` | The island UI: strict TypeScript, no business logic, minimal npm deps. |

Any agent can talk to Ferlo: send newline-terminated JSON with a `cortex_agent`
field to the socket. See [docs/PROTOCOL.md](docs/PROTOCOL.md).

The code keeps the project's first name, Cortex: the crates, the relay
(`cortex-hook`), the repository and the `CORTEX_*` variables.

## Build from source

Requirements: [Rust](https://rustup.rs) stable, Node 22.18+.

```bash
git clone https://github.com/viczy-guy/cortex.git
cd cortex
npm ci
npm run tauri dev
```

Linux also needs the WebKitGTK development packages — see
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

**Try it without touching your agent.** With the app running:

```bash
scripts/demo.sh            # simulates a session, then a permission request
scripts/demo.sh question   # … then a question
```

**Connect Claude Code.** On a new install, the island's **First steps** show
**Review the change ›** (later, Settings → Agents): the exact change to
`~/.claude/settings.json`, a dated backup saved first, and nothing written until
you confirm. Removing the hooks works the same way, from Settings (the gear in
the island).

## Install

Installers are attached to each [release](https://github.com/viczy-guy/cortex/releases),
next to `SHA256SUMS.txt` — check the download against it:

```bash
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
```

| Platform | File |
|---|---|
| macOS (Apple Silicon / Intel) | `Ferlo_<version>_aarch64.dmg` / `_x64.dmg` |
| Windows | `Ferlo_<version>_x64-setup.exe` or `.msi` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

**macOS: the first launch needs your approval.** Ferlo is not yet signed with
an Apple Developer ID (see [ADR 0004](docs/adr/0004-updates.md)), so macOS
blocks it once. After copying it to Applications, either open it, then go to
System Settings → Privacy & Security → **Open Anyway**, or run:

```bash
xattr -dr com.apple.quarantine /Applications/Ferlo.app
```

Windows shows a similar SmartScreen notice (**More info → Run anyway**).

**Build the installers yourself:** `npm run bundle` (output in
`target/release/bundle/`). The relay is built and embedded automatically.
For a test build, `VITE_CORTEX_COMMIT=$(git rev-parse --short HEAD) npm run bundle`
shows the commit in Settings → About.

## License

- **Code:** [MIT](LICENSE).
- **Name, icon, mascots, animations and sounds:** all rights reserved — see
  [LICENSE-ASSETS.md](LICENSE-ASSETS.md). Forks are welcome under their own name.
