# ADR 0006 — Ferlo starts agents, and only when you press Enter in the island

**Status:** proposed · 2026-11-29

## Context

Up to 0.10, Ferlo only watches: an agent is started in a terminal or an editor,
and Ferlo shows what it does and carries your answers to its questions. From
0.11.0 (#86) you can ask from the island itself: a box opens with a click on
the mascot, you pick the agent, the model and the folder, write what you want,
and press Enter.

That is a new kind of power. A program that can start an agent can make it edit
files and run commands. The rules below are written before any code, so that
every part built afterwards can be checked against them.

Checked on 29/11 with the user's Claude Code (2.1.332), in a throwaway folder:
started with `claude -p`, the agent sends a `PermissionRequest` hook event
before a command that needs permission. With no hook answering, the command is
refused; with the hook answering "allow", it runs. The normal permission mode
is called `manual` in this version's flags (it reports itself as `default`).
On the maintainer's Mac `claude` is not on any `PATH`: it lives inside the
editor extension (`~/.cursor/extensions/anthropic.claude-code-*/…/claude`).

## Decision

1. **Only your Enter in the island's box starts an agent.** Nothing that
   arrives can start one or write what it is asked: not a hook event, not
   GitHub, not Atlantis, not another agent, not a notice, a link or a file.
   There is no timer and no automatic run. "Explain" on an Atlantis plan (#162)
   is the same: it runs on your click, and only then.
2. **Claude Code only, in 0.11.0, through your own CLI and your own account.**
   Ferlo runs `claude -p` as you would in a terminal: no API key, no token kept
   by Ferlo, your settings, your `CLAUDE.md`, your subscription. The Codex
   comes later (A5), under these same rules.
3. **Always the normal permission mode.** Ferlo passes it explicitly
   (`--permission-mode manual` in 2.1.x), whatever your settings' default.
   Never `bypassPermissions`, `acceptEdits`, `auto` or `dontAsk`, and no
   setting in Ferlo to choose one.
4. **Every permission is a card, and a card nobody answers is a "no".** For each
   run, Ferlo gives Claude Code its own `PermissionRequest` hook through
   `--settings` (with a 600 s timeout), which calls the same relay with the
   run's id. The relay waits up to **9 minutes** for your answer; then it
   answers "deny" and the island shows an amber notice ("the request waited for
   you"). The hooks you installed see the run's mark and stay silent, so there
   is one card per request. Your "Always" rules apply, as today. The card says
   "asked from the island".
5. **Only in the folder you chose.** The run's working folder is the one in the
   box: it must exist and be a folder, given as a full path. A folder where you
   never asked from the island before asks "Trust this folder?" first.
6. **No shell in between.** Ferlo starts the CLI with its arguments as a list,
   never through a shell, and writes what you asked to its standard input,
   never on its command line. The model is one of a fixed list (default, Fable,
   Opus, Sonnet, Haiku), passed as the CLI's alias. What you write is capped in
   size.
7. **Ferlo finds `claude`, it never installs it.** It looks on the login
   shell's `PATH`, in the known install folders and in the editors' Claude Code
   extension, and Settings shows which one it uses. With none, the box says how
   to install it.
8. **Limits.** Up to 3 requests at a time; a fourth waits. Every running
   request has **Stop**. Quitting Ferlo with requests running asks first, and
   stops them.
9. **What Ferlo keeps.** The last 50 requests (what you asked, the folder, the
   model, when, how it ended, the final answer) in a private file in Ferlo's
   data folder. Ferlo sends nothing anywhere: the conversation goes from the
   CLI to Anthropic, as from a terminal, and stays where Claude Code keeps its
   sessions.
10. **"Explain" runs with no tools.** `claude -p` with `--tools ""`, no MCP
    servers (`--strict-mcp-config`), no hooks, in an empty temporary folder,
    with the plan's text on standard input, capped. No warning and no
    confirmation before it (the maintainer's call on 29/11): the click is the
    request. The answer is marked "written by Claude Code · may be wrong".

## Consequences

- Each request and each "Explain" uses your Claude subscription, as in a
  terminal. Nothing runs in the background.
- Ferlo depends on the CLI's flags and on its hook events. They already
  changed once (the permission modes' names): when the CLI refuses a flag, the
  box shows its error, and a test in CI checks the arguments Ferlo builds.
- Security-sensitive code grows: the part that starts processes, the relay
  (the run's id and the longer wait) and the cards. Each gets `/code-review`
  and the Codex review, as every pull request does.
- Not decided here, each with its own record when it is built: the terminal
  inside Ferlo (two new dependencies, the keyboard), the mini reviewer, the
  agents you create, which run isolated (A7).
