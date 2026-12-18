# Roadmap

What is planned beyond the current version. The order of the phases is the
plan; the order inside a phase is not a commitment. Each phase is a
[milestone](https://github.com/viczy-guy/cortex/milestones), and the full
picture, with drawings, is in [docs/visao](visao/README.md) (in Portuguese).

## App track

- [x] **A0 · v0.2.0 — Consolidation.** Hook endpoint with limits; every release
      installs the Windows and Linux packages on clean CI runners.
- [x] **A1 · v0.2.1 — Maintenance.** Spec in step with the app, two copies
      running at once, an easy way to quit a stuck app, current GitHub Actions.
- [x] **A2 · v0.3.0 — New island.** The shape of the MacBook camera cutout,
      reacting to the mouse; choice of screen and five positions; up to four
      agents side by side; mascot and border take the state color (green done,
      amber needs you, red danger) until you act; a mascot of your choice; one
      sound per kind of notice; an opening screen; optional launch at login.
- [x] **A2b · v0.4.0 — Notices.** One color and one short phrase per thing
      that happened: blue when someone asks for your review; green when an
      agent is done or a pull request of yours is ready; amber when an agent
      needs you; red when a pull request of yours or an action you started
      failed, or an Atlantis plan destroys something. The phrase shows for a
      few seconds; hovering lists what stands. (The updating, done and error
      screens planned for A3 shipped in 0.3.2.)
- [x] **A2c · v0.5.0 — Lively mascot.** The mascot follows your mouse,
      blinks, naps when nothing happens and reacts to a click and to the
      island's color; four new mascots (skull, ninja, bunny mochi, samurai
      mochi). On by default, with a switch in Settings.
- [x] **A2d · v0.6.0 — Settings portal and first launch.** Settings becomes
      a portal: a sidebar with one page per subject, an Overview of
      everything, and the place where creating agents will go. The first
      launch lets the welcome screen play out, then opens Settings to connect
      Claude Code and GitHub. Pull requests are checked every 15 seconds;
      updates every minute while Cortex is being tested.
- [x] **A2e · v0.7.0 — While you were away.** Nothing rings while nobody is
      looking (app closed, screen locked, ten minutes idle); coming back turns
      the island pink with a summary of what happened, with See all and
      Dismiss.
- [x] **A2f · v0.8.0 — Atlantis plans.** The island follows an Atlantis plan
      to its apply: what it adds, changes, replaces and destroys, in one
      sentence and a list, with alerts for data, production and drift; several
      pull requests at once.
- [x] **A2g · v0.9.0 — English and Portuguese.** Every text in the app in
      both languages, chosen in Settings and following the system by default.
- [x] **A3 · v0.10.0 — Ferlo.** The new name in every text the app draws
      (the installed app's own name moves later, with its migration, #85), a
      new icon, nine mascots, Personalization (colors, the opening), a new
      opening with sound, and an icon in place of each agent's initials.
      (Installing with no click was dropped by the maintainer: the button is
      enough. A test channel moved to Ideas.)
- [x] **A4 · v0.11.0 — Ask from the island.** A box in the island (a click on
      the mascot): Claude Code or Codex, the model and the folder, through the
      CLIs you already have and your own accounts. Claude Code's permissions
      are cards (one nobody answers in 9 minutes is a no); Codex runs in its
      own sandbox. A Requests tab, your own shell in the island, Claude Code
      explaining an Atlantis plan on a click (#162), and an experimental mini
      reviewer that only reads (ADR 0006).
- [x] **A4b · v0.12.0 — A new Ferlo.** The open island with tabs that stay
      put (Notices, Agents, PRs, Atlantis), a box for each kind of notice,
      notices that arrive in line and a number on the mascot; an approval
      card in words; every Claude Code and Codex conversation with its
      history, and a new one started at the top of Agents; a conversation's
      helpers; GitHub's notices sooner, with who did it; approve,
      request changes and reply from the island; Atlantis's plan in a pull
      request's box, Run plan and Apply…; the mascot with volume and its
      reactions; sounds to pick; a new Settings with a light look; a 3D
      opening, first steps, and updating as a drive at night (the v0.12.0
      milestone).
- [ ] **A4c · v0.13.0 — The new island.** One island in place of today's:
      closed, only what waits for you, with a peek; open, a sidebar with Home,
      Agents, PRs (and the analysis of a pull request, off until you turn it
      on), Atlantis and the Terminal; notices that stay until they are over
      (#305).
- [ ] **A5 — More agents,** after the new island. Codex CLI and Gemini CLI started anywhere
      (their own hooks, not only from the island's box); showing when one
      agent calls another (#87); Always rules per agent and per folder; a red
      card with no Always for destructive actions.
- [x] **A6 — Act on pull requests,** shipped in v0.12.0: approve or request
      changes and reply from the island, with your own GitHub account, and
      comment an Atlantis plan, or an apply after confirming the exact command
      (#91, #261, #163). The agent's analysis in the card went to Ideas.
- [ ] **A7 · v0.14.0 — Your agents.** A recipe per agent: model, folder,
      instructions, tools and knowledge sources.
- [ ] **A8 · v1.0 — Connected app.** An optional account; notices and approvals
      for agents that run on a server; Windows and Linux installers tried on
      real machines; the update check back to every 6 hours (#158).

## Platform track

A separate product for teams, planned for after the app track: agents in
folders with their tools and knowledge, users and devices, indicators, and
approvals that reach the coordinator's island. Phases P0 to P5 are described in
[docs/visao](visao/README.md#fases). Nothing is built yet, and no code is
written before its spec is approved.

## Ideas

No phase, no commitment.

- **Email in the island** — read, filter and act on mail without leaving your flow
- **Network sentinel** — notify when the connection degrades, goes offline or recovers
- **Resource sentinel** — alerts on abnormal RAM and disk usage
- **GitHub without `gh`** — Cortex's own "Sign in with GitHub" (OAuth device
  flow, token in the OS keychain) for people who do not want the GitHub CLI
- Chat with AI providers (API key or through the CLI subscription you already pay)
- More service pills: Vercel, n8n, …
- **A test channel** — a version reaches whoever asked to test it before it
  reaches everyone (#84)
- Diff of the edits already applied, per file, in the session detail
- **The agent's analysis in a pull request's card** — what changes and its
  risks, read by an agent before you review (#266)

## Shipped

- [x] Decision: Tauri 2, single codebase for macOS, Windows and Linux
- [x] macOS island spike (ADR 0001): transparent always-on-top panel, 0% idle
      CPU, ~61 MB, and a click never steals focus
- [x] Live Claude Code sessions in the island (states, ticker, diff stats)
- [x] Approvals (Allow / Deny / Always) bound to the exact pending request
- [x] AskUserQuestion answers from the island
- [x] Safe hook installer (dated backup, merge, diff, explicit confirm)
- [x] Always rules: persisted, re-validated on load, never matching a compound
      shell command; reviewed and removed in Settings
- [x] Settings window: connect / disconnect Claude Code, Always rules, quit
- [x] Edit / Write approval cards show the exact diff before you allow it
- [x] The island stays folded into a handle until a card needs the user; hover shows the sessions
- [x] Packaging: `npm run bundle` embeds the relay; a tag builds dmg / msi /
      exe / AppImage / deb / rpm and drafts a release with checksums
      (every release installs the Windows and Linux packages on clean CI
      runners and starts the app before the draft is created)
- [x] First release, v0.1.0 (tested by hand on macOS)
- [x] Signed auto-updates, opt-in (ADR 0004)
- [x] GitHub integration (PRs, requested reviews, CI status), read through `gh` — first service pill
- [x] Clicking anywhere outside the island folds it, even with a card waiting;
      the folded island shows that something waits, and hover brings it back
- [x] GitHub, several accounts: every account signed in to `gh`, each in its
      own group; "Sign in to GitHub" (gh's browser login — no token to create
      or paste) and "Install GitHub CLI" when `gh` is missing (ADR 0005)

## Non-goals

- The app needs no server and no account, and sends no telemetry. Connecting to
  a team platform is optional, arrives in phase A8 and needs a new decision
  record in place of ADR 0002.
- No Electron. The resource budget is part of the product.
