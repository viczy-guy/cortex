# ADR 0006 — Ferlo starts agents, and only when you press Enter in the island

**Status:** accepted · 2026-11-29 (the maintainer: "sim, pode seguir com o plano");
amended 2026-11-30 for the modes, models and effort (#219; the maintainer:
"pode deixar todas as opções, o usuário que escolhe") and for conversations
(#225: the box goes on with the last one, "continuar a última"); amended
2026-12-05 for #263 (decisions 49–51): each message from the box starts a
new conversation, one the island started goes on in the reply under its
history, and the Conversations tab and renaming are gone; amended 2026-12-16
for #305: the analysis of a pull request, switched on once, runs by itself
(14)

## Context

Up to 0.10, Ferlo only watches: an agent is started in a terminal or an editor,
and Ferlo shows what it does and carries your answers to its questions. From
0.11.0 (#86) you can ask from the island itself: a box opens with a click on
the mascot, you pick the agent, the model and the folder, write what you want,
and press Enter.

That is a new kind of power. A program that can start an agent can make it edit
files and run commands. The rules below are written before any code, so that
every part built afterwards can be checked against them.

Checked on 29/11, in throwaway folders:

- **Claude Code** (2.1.332): started with `claude -p`, the agent sends a
  `PermissionRequest` hook event before a command that needs permission. With
  no hook answering, the command is refused; with the hook answering "allow",
  it runs. The normal permission mode is called `manual` in this version's
  flags (it reports itself as `default`). On the maintainer's Mac `claude` was
  on no `PATH`, only inside the editor's extension
  (`~/.cursor/extensions/anthropic.claude-code-*/…/claude`).
- **Codex** (0.169.0): `codex exec` runs with no screen, reads what it is
  asked on standard input and prints its steps as JSON lines. In its
  `workspace-write` sandbox a command reached no network, but it could write
  outside the folder, in `/tmp`: Codex's own sandbox lets it write in the
  folder and in the system's temporary folders. It never asks in this mode.
- **Plan mode with no screen** (Claude Code 2.1.326, 30/11, #219): in
  `claude -p --permission-mode plan` there is no `ExitPlanMode` tool (nor
  `AskUserQuestion`): Claude Code writes its plan in `~/.claude/plans/`, as in
  a terminal, and ends the run with it as its answer. Its menu of models and
  its settings in effect come back on its control channel (`initialize`,
  `get_settings` with `--input-format stream-json`) with no session and no
  model call; `ultracode` is a session setting it takes through `--settings`.
  The Codex's "approve for me" is `approval_policy="on-request"` with
  `approvals_reviewer="auto_review"`, settings `codex exec resume` takes too.
- **A read-only reviewer**: `claude -p` given only `Read`, `Grep` and `Glob`,
  no hooks and no MCP servers, asked to read a file outside its folder and to
  edit one: the read was refused (it shows in `permission_denials`) and it had
  no way to edit; its review came back as asked.

## Decision

What the box looks like and does (its icons, the notices, the Requests tab,
the reviewer's settings) is in `docs/SPEC.md`, "Asking from the island",
which this record binds.

1. **Only a gesture of yours in the island starts an agent.** Your Enter (or
   the send button) in the box; your click on "Explain" under an Atlantis plan
   (#162); and the reviewer, only if you switched it on, after a request you
   started (12). A request waiting its turn starts when its turn comes: your
   Enter asked for it. Nothing that arrives can start an agent or write what
   it is asked: not a hook event, not GitHub, not Atlantis, not another agent,
   not a notice, a link or a file. There is no timer and no run of its own,
   with one exception you switch on: the analysis of a pull request (14),
   which is no agent at work, but one answer with no tools.
2. **Claude Code and the Codex, through your own CLIs and your own accounts.**
   Ferlo runs `claude -p` or `codex exec` as you would in a terminal: no API
   key, no token kept by Ferlo, your settings, your subscription.
3. **Claude Code: the permission mode you pick in the box, never one that
   skips the cards** (#219). Ferlo passes it explicitly, whatever your
   settings' default: **Manual** (`--permission-mode manual`, the normal mode
   and the default), **Edit automatically** (`acceptEdits`), **Plan** (`plan`)
   or **Auto** (`auto`: Claude Code's own check approves what it judges safe,
   the rest asks). What still needs a permission in each is a card, as in 4.
   Never `bypassPermissions` or `dontAsk`: they are not in Claude Code's own
   menu either. A plan done is carried out only on your click ("Run the
   plan"), which goes on with its conversation in Manual, with your Enter. It
   cannot ask questions in these modes (`AskUserQuestion` is turned off for
   the run): it writes them in its answer.
4. **Claude Code: every permission is a card, and a card nobody answers is a
   "no".** For each run, Ferlo hands Claude Code its own hooks through
   `--settings` (the installer's events; a permission with a 600 s timeout),
   calling the same relay with the run's id. The relay waits up to
   **9 minutes** for your answer; then the app answers "deny" and the island
   shows an amber notice ("the request waited for you"). The hooks you
   installed see the run's mark (`CORTEX_REQUEST`) and stay silent, so each
   event reaches Ferlo once, and a run shows on the island whether or not you
   connected Claude Code. The app honors a run's mark only for a run it
   started and that still runs (it is a same-user, best-effort mark, not an
   authentication: the socket already admits only your own user). What your
   own settings already allow is not asked, as in a terminal: your "Always"
   rules, and Claude Code's "allow" rules. Settings that turn hooks off leave
   Ferlo without cards, and Claude Code then refuses whatever needs a
   permission. The card says "asked from the island".
5. **Codex: its own sandbox, and no asking.** Ferlo runs `codex exec` in the
   folder in its sandbox, `--sandbox workspace-write` (**Edit
   automatically**, the default) or `read-only` (**Plan**), and sets the terms
   on the command line, whatever your Codex settings say:
   `approval_policy="never"` (nobody approves anything; in **Auto**, #219,
   `approval_policy="on-request"` with `approvals_reviewer="auto_review"`:
   only the Codex's own reviewer judges what goes beyond the sandbox, never
   you nor Ferlo), `sandbox_workspace_write.network_access=false`,
   `sandbox_workspace_write.writable_roots=[]` and `features.apps=false`; and
   each MCP server Codex knows there (`codex mcp list --json`, run in the
   request's folder, so its own settings' servers count too) is turned off by its
   name, since an empty table would merge with yours, not replace it (your
   servers would run outside the sandbox, with nobody to ask). A list Ferlo
   cannot read refuses the request. Codex then
   writes in the folder and in the system's temporary folders, and has no
   network; whatever needs more is refused (or, in Auto, judged by its
   reviewer), and there are no cards for a Codex request. Never its full
   access (`danger-full-access`, the bypass switch). The island follows its
   commands from the events it prints.
6. **Only in the folder you chose, once you trusted it.** The run's working
   folder is the one in the box: it must exist and be a folder, given as a
   full path. Ferlo remembers the folder as the system resolves it, and checks
   again when the request starts that it still resolves there (a link swapped
   meanwhile fails the request). A folder where you never asked from the
   island asks "Trust this folder?" first, and says what trusting means: that
   folder's own agent settings take part, as the CLIs apply them with no
   screen. For Claude Code, the folder's hooks run, and its "allow" rules apply
   only if you trusted it in Claude Code itself; for Codex, its settings never
   loosen the terms of 5.
7. **No shell in between.** Ferlo starts the CLI with its arguments as a list,
   never through a shell, and writes what you asked to its standard input,
   never on its command line. The model is the agent's default or one from
   its own menu (#219): Claude Code's, asked once per CLI found on its control
   channel (in the system's temporary folder, no session kept, no hooks, no
   MCP servers; its aliases when it cannot say), or the models Codex's own
   catalog lists, best first (`codex debug models`). A model, like an effort,
   must be a plain lower-case name, never one that could pass for a flag. The
   box remembers each agent's last model, mode and effort; Claude Code's
   Ultracode (`"ultracode": true` in the run's `--settings`) is kept nowhere,
   as Claude Code keeps it nowhere. What you write is
   capped in size. Only a real executable is started: on Windows an `.exe`,
   never a script a shell would read.
8. **Ferlo finds the CLIs, it never installs them.** It looks on the login
   shell's `PATH` (absolute entries only, so never the chosen folder), in the
   known install folders and, for Claude Code, in the editors' extension, and
   Settings shows which one it uses. With none, the box says how to install
   it.
9. **Limits.** Up to 3 requests at a time; up to 5 more wait their turn, and
   beyond that the box says it is busy. Every request has **Stop**: a waiting
   one leaves the queue; a running one's whole process group is asked to end
   and killed after 5 seconds (on Windows, its process tree), and its open card
   goes with it. Quitting Ferlo with requests running asks first, and stops
   them all, the ones being started too. One message at a time per
   conversation (#225): going on with one still answering is refused
   (`chat-busy`), so two runs never share a session.
10. **What Ferlo keeps.** The 10 newest conversations, each with its last 50
    requests, 100 in all (what you asked, the folder, the model, when, how it
    ended, the final answer, the conversation it belongs to and the name you
    gave it, #225; the island no longer renames one since #263) in a private
    file in Ferlo's data folder. A request goes on
    with a conversation only through a session this file knows, with the same
    agent, in the same folder; the name you type is one line of at most 60
    characters, drawn as text. Ferlo sends nothing anywhere: the conversation goes from the
    CLI to its maker, as from a terminal, and stays where the CLI keeps its
    sessions.
11. **"Explain" runs with no tools.** `claude -p` with `--tools ""`, no MCP
    servers (`--strict-mcp-config`), no hooks (`--settings` with
    `disableAllHooks`, which outranks your settings and the folder's; hooks
    your organization manages, if any, still run, as in every Claude Code
    session on the machine), in an empty temporary folder,
    with the plan's text on standard input, capped. No warning and no
    confirmation before it (the maintainer's call on 29/11): the click is the
    request. The answer is marked "written by Claude Code · may be wrong".
12. **The experimental reviewer only reads.** Off unless you switch it on in
    the box. When a Claude Code request that changed files ends, Ferlo runs a
    second `claude -p` in the same folder with only `Read`, `Grep` and `Glob`,
    no hooks (as in 11) and no MCP servers, and hands it what changed: the
    edits the agent made, as its output told them (no git runs there, which
    would run the repository's filters and hooks, and your own uncommitted
    changes are not mixed in). It
    cannot edit, run a command or reach the network. It reads what your Claude
    Code may read there without asking; anything else would need a
    permission, and with no hook to answer it is refused. Your instruction to
    it changes what it comments on, never what it may do. Its points come
    back as a card; "Ask to fix" puts them in the reply under the
    conversation's history (#263), and your Enter sends them. It uses your
    subscription a second time.
13. **The terminal inside Ferlo is your own shell, only on your click.** A
    click on its icon starts your login shell in a pseudo-terminal, in your
    home folder, drawn in a section of its own in the island (#305; in its box
    until then) (on Windows, PowerShell as Windows ships it, by its full path). What reaches it is what you type
    or paste into it, and the terminal's own replies to your shell's
    questions about the screen; nothing that arrives (a hook event, GitHub, an
    agent) can type in it, and it is not an agent, so it has no cards. What
    it prints goes only to the island. It ends on its "End" (a hang-up, then a
    kill if it lingers), when the shell exits, or with Ferlo. The island
    folding away (a click in another app folds it) only hides it: copying
    something from another app must not end your shell (changed on 29/11,
    while building it, from "it ends with its box"). Its two libraries were checked before they came in: `portable-pty`
    0.9.0 (from WezTerm) and `@xterm/xterm` 6.0.0 with `@xterm/addon-fit`
    0.11.0, exact versions. On Windows that library loads `conpty.dll` by its
    name: Ferlo first restricts where Windows may load libraries from, so a
    file planted in the current folder or on the `PATH` is never loaded.

14. **The analysis of a pull request runs by itself, once you switch it on,
    and with no tools** (#305; the maintainer, 15/12: on its own, off from the
    factory). A review asked of you, or a new commit on it, has Ferlo read the
    pull request through `gh` and ask `claude -p` once, exactly as in 11: no
    tools, no MCP servers, no hooks, an empty folder. Someone else wrote that
    text, and what it can do is bounded by that: at most, make the opinion
    wrong. So it never says whether to approve, no button acts on it, a text
    speaking to an AI makes the risk high in Rust, and approving stays ADR
    0007's: your click and its question. Once per commit, one at a time, at
    most 60 kept, so what it costs is bounded by what is asked of you.

## Consequences

- Each request, each "Explain" and each analysis uses your Claude
  subscription, as in a terminal. Only the analysis, switched on, runs in the
  background.
- Ferlo depends on the CLI's flags and on its hook events. They already
  changed once (the permission modes' names): when the CLI refuses a flag, the
  box shows its error, and a test in CI checks the arguments Ferlo builds.
- Security-sensitive code grows: the part that starts processes, the relay
  (the run's id and the longer wait) and the cards. Each gets `/code-review`
  and the Codex review, as every pull request does.
- A request survives a crash of Ferlo: the agent then gets no more cards
  (every permission is a "no"), so it ends doing only what needs none.
  Quitting Ferlo stops every request.
- The island takes the keyboard from the click that opens its box (or its
  terminal), once the box is drawn, and gives it back when you close it or
  click elsewhere. It never takes it by itself.
- Not decided here: the agents you create, which run isolated (A7), with their
  own record.
