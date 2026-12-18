# Changelog

All notable changes to Cortex are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com) and the project
follows [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- **The new island.** Closed, it says only what waits for you, one thing at
  a time, with one number. The pointer over it peeks at the first two; a
  click opens it, wider, with a sidebar: Home, Agents, PRs, Atlantis, the
  Terminal and Settings. The line beside the sidebar makes it wider, or only icons
  (#305).
- **Home:** what waits for you, each line one click from its exact place,
  and × to mark it done, with Undo; then what happened today and yesterday,
  kept on this computer only: a title, a time and where it leads. With the
  keyboard, J and K walk the lines and E marks one done (#305).
- **Tasks and reminders:** write one your way ("meeting with Ana tomorrow at
  2pm, important", "every Monday at 10am review the board") and Ferlo reads
  the day, the hour, the urgency and the repeat, with no AI. See them as a
  list or as an agenda; a click opens one, with a description, steps and what
  it is tied to: a pull request, a plan, a conversation. At its time the
  island grows into a reminder, with Open, Put off and Done: a normal one
  shows for a moment, an important one stays, an urgent one rings again until
  you answer. They are in `Tarefas.md`, on this computer only (#307).
- **JiraBot:** ask about your Jira cards and your Confluence pages in the
  island, with your own account, through the Atlassian connector of your
  Claude account. It reads freely. To comment, move, edit or create a card,
  it first shows you exactly what would go, on one card with No, Edit and
  Allow; until then nothing is changed. It deletes nothing. Copy any message,
  and rewrite one of yours to ask again in its place. Its face is beside the
  Terminal in Agents, too (#309). While it works, its face is on the closed
  island, reading, with what it does now; when it is done it comes out with a
  balloon of its own and a sound no other notice has (#313).
- **Music:** the Spotify on your Mac, on the island. What plays is at the
  sidebar's foot, with pause and next; Music has the cover, the place in the
  song, the volume, shuffle, what played lately, and repeat: off, the list, or
  only this song. Three bars move on the closed island while it plays. Pressing
  play opens Spotify with no window, and it can close by itself after ten
  minutes paused, to give its memory back. The Mac asks you once (#314).
  Signed in to Spotify once, in Settings, there is what comes next too: a list
  that rolls, with each song's cover, from what played to the end of the
  playlist, and a click goes to any of them. It asks for Premium and a free
  app of your own on Spotify's site; Ferlo can only read what plays, what
  comes next and your lists, and the key stays in the Mac's Keychain (#315).
  Play and pause change on the click, and the songs a click skips over stay
  in the list, fainter, instead of leaving it. A song picked in Ferlo no
  longer leaves Spotify's window open when it had none in sight (#316).
- **Smooth:** on the Mac the island moves at the screen's own rate (up to 240
  frames a second, not 60). An agent's step no longer redraws the whole
  island: elsewhere nothing moves, and in Agents only its row's words change.
  Agents keep their places (whoever waits for you on top, then the newest
  conversation), and spinners go on turning instead of starting over (#316).
- **Cleanup:** what takes your disk and your memory, in the sidebar. Build
  folders, `node_modules` of idle projects and caches go to the Trash once
  you confirm the list; what cannot be undone (Docker's unused images,
  emptying the Trash) is never marked for you and is asked twice. What an
  agent left running can be stopped, and any open app quit, never by force.
  Nothing goes by itself (#310). Disk and Memory are two buttons, each with
  its own below, and Ferlo can warn you: memory at its limit, disk almost
  full, something an agent left running. Each has its switch (#312).
- **Settings inside the island:** every setting in its own section, with how
  things are on top and a search that leads to the very setting. They are the
  same pages as before, now by subject: Personalization, General, Tasks and
  agenda, Agents, Reviewer, GitHub, Cleanup, Music and Suggestions; "Open in a
  window" is still there. What leaves you less protected (disconnecting
  Claude Code, quitting) is asked by the system itself, in its own window.
  Cleanup's has two new lists: the folders where it looks for projects, and
  the ones it never enters (#311).
- **The analysis of a pull request:** when someone asks for your review,
  Claude Code can read it first and say the risk, why, and what to look at,
  with file and line. Off until you turn it on (PRs offers it once, or
  Settings → Reviewer): it uses your Claude Code account, once per commit. It
  has no tools, warns in red about a text trying to influence it, and never
  says whether to approve: that stays your click (#266, #305).
- **PRs open in place:** a click on a pull request's row shows its checks,
  what was said on it, Reply…, Approve… and Request changes…, without
  leaving the island (#305).
- **A pull request at a glance:** who asks by their photo, its robots beside
  the title, its state in color, and a purple ✓ with the hour on the ones
  that merged. Today's stay in the list; the ones before, behind a click (#305).
- **Who notifies you:** for each person and robot, choose Notify, List only
  or Hide, in PRs → Who notifies you (with a search) or in "⋯" on their pull
  request. New people notify; new robots, such as the ones that update
  dependencies, only stand in the list. A mention always reaches you (#308).
- **The robots on a pull request:** the checks, Cursor, a code analysis and
  Atlantis, each with its own image in a ring that says how it is: running,
  failed, a comment still open, done. Open the pull request to see what each
  one says, with Cursor's comment and the line of code it is about, without
  going to GitHub (#308).

- **When Ferlo stops by itself**, it keeps when, which version and where in
  its code, only on this computer and without the error's words. At the next
  launch Home says so, and a click writes it in a suggestion for you to read
  and send (#305).

### Changed

- The island's cards are nearly black with a thin line around them, and the
  Atlantis timeline is larger, in Atlantis's light blue while it runs (#305).
- Atlantis on a pull request is one of its robots now, instead of a line of
  text: a click says what the plan creates, changes and destroys, with Run
  plan and Apply…, which still asks first (#308).
- The island's Terminal has its own place in the sidebar, as tall as the
  island, with a green dot while it runs (#305).
- Lighter: the Terminal's code is read only when you open it, the open island
  is drawn again only when what it shows changed, and the mascot's eyes rest
  while nobody is there (#305).
- On a permission, **Always** moved into "⋯ Always…", which says exactly what
  it would allow before you allow it; Allow is now "Allow once" (#305).
- Opening a review request, a failure or changes asked on GitHub no longer
  clears it: it waits until it is over, or until you mark it done. What you
  marked done stays done after a restart (#305).
- Settings → Island no longer orders the tabs: the sidebar has one order
  (#305).

### Fixed

- An agent that waits for you is no longer forgotten after 30 minutes, and one
  that finished no longer tells it twice: the reminder Claude Code sends a
  minute later, like a sign-in done or a usage limit lifted, is not "waiting
  for you" (#305).
- A click on the island (Allow, a pull request) is no longer lost when an
  agent takes a step while you press (#305).
- On macOS, an island left blank after the computer slept comes back by itself
  (#305).
- A command that prints without end in the island's Terminal no longer fills
  the memory: it waits for the screen, as in any terminal (#305).
- Looking for Claude Code and Codex gives up after 5 seconds when your shell
  hangs at login, and tries again later instead of saying "not found" until a
  restart (#305).
- The same agent finishing again within 10 minutes rings as usual, not with
  the quiet "tic" (#305).

## [0.12.1] - 2026-12-14

### Fixed

- On Windows, the island in a bottom corner no longer jumps out of its
  place: opening, it grows from its corner instead of showing a piece in the
  middle of the screen and appearing all at once; held by its grip, it grows
  with the pointer instead of jumping between heights on every move (#301).

## [0.12.0] - 2026-12-06

### Added

- **Every conversation, in the Agents tab:** "Now · All". All lists every
  Claude Code and Codex conversation on this computer (from VS Code, the
  app, the terminal or the island), by day, with its folder, where it
  began, how many messages, its helpers and the pull request it opened; the
  one at work now is ringed. Search the titles, folders and first messages,
  and filter by agent and by where it began. Ferlo reads them on this
  computer only while the list or a history is shown, and changes them only
  when you delete one, which goes to the Trash (#262).
- **A conversation's history:** a click in All opens it: what you wrote and
  its answers, each command or file on a line (✓ or ✗, lines added and
  removed), the helpers it called, what you allowed on Ferlo's card, the
  pull request it opened and its errors, the last 30 messages first.
  **Continue** goes on with it in the island's terminal, in its folder;
  also Open the folder and Copy the command (#262).
- **Reply to a conversation the island started, under its history:** a
  field with the box's model, mode and reviewer, in the conversation's own
  folder; above it, why the last message failed and what the reviewer
  found (Ask to fix fills the field); Stop while it runs, Run the plan
  after a plan. "+ New in this folder", under every history, opens the box
  with that conversation's agent and folder. The notice that a request
  ended opens its conversation's history; one that failed before it started
  puts your message back in the box, with why (#263).
- **Hide or delete a conversation:** "…" on a row in All hides it from Ferlo
  (its files stay as they are) or deletes it: once it is stopped, after a
  question, its file goes to the Trash, with 5 s to undo first; never
  deleted for good: one the Recycle Bin would not take on Windows (a drive
  without one, a file too big for it, a bin set to delete at once) stays
  where it is. Select hides or deletes several at once; "Show hidden" brings
  the hidden ones back into the list (#262).
- **The mascot has volume:** its face slides toward the mouse over a
  thicker body, and it floats a point with the mouse near. Clicks make it
  happy, dizzy (blue, spiral eyes) or, going on, angry (red, steam), then
  it sulks for a moment; asleep, a click startles it. On a notice it looks
  at the phrase, hops once only for what went well and never for an error
  (#254).
- **Settings → Island → Mascot size:** small (as before), medium or large.
- **Send a suggestion** from Settings → About, or from the menu-bar item:
  an idea or a problem becomes an issue in Ferlo's repository, sent with
  your GitHub account; without one, through the browser or copied (#250).
- **A conversation's helpers:** when Claude Code calls a helper (one of its
  own, like Explore, or one of your agents), the Agents tab lists it under
  the conversation, with what it was asked, what it runs now and for how
  long; on the closed island, its sticker (your mascot, small, in a color
  per name) sticks to Claude Code's icon. An approval or a question a
  helper asks says which helper. A conversation that stops with helpers still at work says
  "waiting on 2 helpers", and is done when they are (#257).
- **Pick how Ferlo sounds:** in Settings → Notices & sounds, three
  families: A · Glass and B · Wood, one timbre for every color and the
  melody saying what happened, and C · Today, once, the factory one: the
  sounds Ferlo had, played once, and a new one for Atlantis's turquoise.
  Each sound plays once, under a second. A
  volume for Ferlo's sounds; "Play a sound for: Everything · What needs me ·
  Nothing"; and quiet hours, from 7 pm to 9 am, when notices show without a
  sound. One more joining a group plays a quiet "tic", and the mascot's
  reactions to a click have sounds of their own (#259).
- **More from GitHub:** mentions, comments on your pull requests and
  assignments, from GitHub's notifications, usually within a minute; a change
  request on your pull request, amber, within seconds; and a pull request
  you approved getting merged, amber when its Atlantis plan was never
  applied. The box shows who and their words; each can be turned off in
  Settings → GitHub → Also notify. Ferlo only reads: it marks nothing as
  read (#260).
- **Who did it, with their photo:** whoever asks for your review, approved,
  asked for changes, commented, mentioned you or merged shows with their
  GitHub photo, in the folded island and in the boxes; without one, their
  initial. A folded approval now names who gave it: "ana approved your PR
  #252". Ferlo downloads each small photo once and keeps it (#90).
- **Approve from the island:** a review request's box has **Approve…** and
  **Request changes…**. Each asks first, naming the pull request, its
  repository and your account, and says when the checks are still running or
  failing, or when its Atlantis plan destroys something. Requesting changes
  takes your words in the box; they stay if the island closes or the send
  fails. The review goes as your account through `gh` and says it came from
  Ferlo. In a deck of review requests, a line now opens its box in place
  (#91).
- **Reply from the island:** a comment's or a mention's box has **Reply…**,
  which opens a field in the box itself, as your account. ⌘↩ (Ctrl+↩) or
  **Send** sends: for 5 seconds the box says "Sent ✓ · Undo", and only then
  the reply goes, beside the comment, in its line's conversation or in the
  pull request's or issue's. The words stay if the island closes or the send
  fails (#261).
- **Atlantis in a pull request's box:** under its checks, a line says where
  its plan stands ("Atlantis: plan ✓ PROD · +2 to add · ~1 to change · −0
  to destroy", what goes in red; "planning…", "plan ✗ · See the error",
  "applied · 2 added, 1 changed"), in the review request's box and on each
  row of the PRs tab. **More** opens the **Summary**, **Explain** and **Full
  plan**. The Summary lists what changes by project and by action ("Create
  (2): …", "Destroy (1): …" in red), in the box of an Atlantis notice too,
  which now has **Open PR** and **More**. One of your pull requests
  approved, green and applied (or without Atlantis) says "✓ Ready to merge ·
  Open on GitHub": the merge stays on GitHub (#163).
- **Run plan and Apply… from the island:** a pull request's Atlantis line,
  an Atlantis notice's box and its card on the Atlantis tab have **Run plan**
  and **Apply…**, which comment `atlantis plan` or `atlantis apply` on the
  pull request as your account. Apply… (on a plan Atlantis's own account
  posted) asks first, in the box: the comment, where and as whom, the plan's
  numbers and environment, and what it destroys, by name, in red; another
  plan since closes the question, and GitHub is read again before the
  comment goes. With several projects, each one in the Summary
  has **apply only this one**. Until Atlantis answers, the line says
  "Applying… · commented `atlantis apply` on the PR as @you", and after 3
  minutes that it has not answered; when Atlantis refuses the apply (no
  approval, not mergeable, a lock), the box says why. The merge and the
  unlock stay on GitHub (#163).

### Changed

- **A new opening, an assembly in 3D:** in the dark your mascot's eyes come
  up and grow; the tools Ferlo follows (GitHub, CI/CD, the deploy,
  Atlantis, the checks and the agents, drawn by us) come in turning around
  them, whirl into the middle as the deploy's rocket hits it, and become
  your mascot with its volume, any of the 21, with "Ferlo" under it. Same
  Aurora sound, the chord when it comes; it looks at the mouse and reacts
  to a click. The window follows the system, dark or light; a new install
  sees only **Time to work!**. On the way out it hops, the scene shrinks
  toward the island, and the island's mascot arrives with a heart. The
  mascots behind it went, and so did the setting to swap them there: the
  mascot is changed in Settings → Personalization (#264).
- **First steps, on a new install:** after the opening, the island opens
  once on Notices with one box: your mascot (**Change**), Claude Code
  (**Review the change ›**, the installer's diff in place), whether to
  check for updates (**No** / **Yes**) and GitHub (**Sign in ›**), with how
  many are done. **Later** closes it, and what is left stays on Settings →
  Overview, which now asks about updates too. It takes the place of the
  "Connect Claude Code" button, the updates card and Settings opening by
  itself; the island no longer stays open while Claude Code is not
  connected (#264).
- **A ready update is a small "↑ 0.12.1"** at the end of the island's tabs,
  instead of "Update and restart" in its bar; not a notice, so no sound and
  no number. While a conversation started from the island runs, updating
  asks first, from the island or from Settings: "Updating now stops 2
  island conversations", with the list, **Update now** or **When they
  finish**, which updates by itself once the last one ends (its × gives
  up). The ones in VS Code and in the terminal go on (#265).
- **A new conversation starts at the top of Agents:** the box no longer
  covers the island. Closed, it is one line atop Now and All
  ("+ New conversation", or your draft); open, Claude Code, the Codex and
  the Terminal by name, and the folder, the model and the mode by name,
  with your conversations under it. A click on the mascot opens it there
  (with the Fan, when nothing waits on you, its icons come out first);
  Close or Esc keeps what you wrote; after Enter, the new conversation is
  outlined in the list. Each message from the box starts a new
  conversation; one waiting its turn shows at the top of the list, with
  Stop, until it starts. The Conversations tab is gone: a conversation the
  island started goes on under its history in All; renaming one went with
  the tab (#263).
- **GitHub is checked every 5 seconds** while somebody uses the computer,
  every minute when nobody does (it was every 15 seconds). A check costs one
  point of the 5,000 GitHub gives an hour, and an unchanged notifications
  list costs none (#260).
- **A new Settings window:** a sidebar with your mascot, a search and the
  pages in groups; switches, and choices with previews (where the island
  sits, the mascots, how the island shows who works); an Overview with the
  steps left and a tile per subject; **Saved** after each change; and a
  light look when the system is light (#244).
- **The open island's tabs stay put:** Notices and Agents always, PRs with
  GitHub, Atlantis once it runs on a pull request, each with its count in
  the color of its most urgent; an empty one is dimmed and shows the mascot
  asleep. It opens on what needs you, a click keeps it open, and ← → go
  through the tabs. Drag a tab to move it, on the island or in Settings →
  Island. **Agents** takes the place of the view a click opened; **PRs**
  that of Reviews, with your own pull requests under the ones waiting for
  your review (#255).
- **A box for each kind of notice:** the same top line on every one (who and
  what happened, then where and how long ago when known) and a body that
  says what it is: what you asked and what changed ("4 min · 3 files · +40
  −12"), the question an agent waits on, the step it failed at, a review
  request as a ticket with its checks and size, your approved pull request
  with who approved it, the checks of a failed one by name, a plan's three
  numbers and its environments. Several review requests stack as a deck. An
  error shows no mascot, only its color, a "!" and what happened. The open
  island uses the type and spacing of the new Settings (#255).
- **The approval card says who asks for what, in words:** "Claude Code wants
  to run a command", in which folder, and what runs. Allow is the one filled
  button, with Deny beside it and Always far to the left. A card names a risk
  only when it is a fact: a file outside the project folder, a command
  outside the sandbox. Its buttons light up once a click counts; after a
  click on the card, ↵ allows and esc denies; "Rule saved" after an Always
  (#256).
- **Notices arrive in line:** each says who, what happened, where and what
  a click does ("Claude Code finished · api-exemplo · See ›"). A new one
  waits its turn instead of replacing the one showing: 2.5 seconds each
  while others wait, red and amber first, "4 new notices" for three or more.
  Notices alike that come before you look join into one that grows ("3 pull
  requests wait for your review · #1258, #1257 and #1248"), with one sound;
  more joining it make at most a quiet tic;
  Settings → Notices & sounds turns that off. A number in the mascot's
  corner counts what you have not seen, in the color of the most urgent:
  green, blue and turquoise leave the island's edge once their phrase ends,
  amber and red stay until you act (#258).
- **Updating is a short drive at night:** your mascot drives the new
  version home, its parcel on the roof; installed, the car speeds off and
  Ferlo opens again. If it fails, the car stops with its hazard lights on:
  go on with the version you have, try again, see the details, or **Report
  the problem**, which opens a suggestion with what happened already
  written in (#265).
- **After an update, the car arrives at dawn:** on the same road, your
  mascot brings the new version in, the parcel opens and **NEW** pops out;
  the bubble says which version came ("0.12.0 is here!"). **Not now** and
  the car drives off as the island arrives (#265).
- **What's new follows the system, dark or light,** with your mascot smiling
  by the title, and a card can end in **See where it is ›**, which opens the
  Settings page or the island's tab where that novelty lives (#265).
- **The lively mascot naps even under a notice left standing:** after 10
  minutes without the mouse, an agent at work or anything new; a new notice
  or card wakes it. Awake, its blinks and glances use a little CPU all the
  time (#145).

### Fixed

- **Always** is no longer offered for commands whose program says nothing
  about what runs: interpreters and package runners (`python -c`, `node -e`,
  `bun`, `ruby -e`, `osascript -e`, `npx`, `bunx`…), more launchers and shells (`noglob`,
  `caffeinate`, `arch`, `pwsh`, `wsl`, …) and any command that asks to run
  outside Claude Code's sandbox. Rules saved for them stop applying (#245).
- An agent no longer waits almost two minutes for an answer Ferlo was never
  going to give (an event without a session), and a session stops showing
  "needs you" only once its last card is answered (#245).
- On Windows, the request box no longer loses the keyboard while you type
  when the island redraws (#281).
- A double click on an approval card no longer answers the next one too, or
  makes an Always rule from it: a new card takes no click in its first
  400 ms, and the second half of a double click is dropped (#242).

## [0.11.6] - 2026-12-02

### Added

- **Atlantis:** once an apply ends, its card shows what it did in three
  numbers (added, changed, destroyed), added up from every "Apply
  complete!" line Terraform writes in the apply's comments, its parts (`-p`)
  included; when the comments read miss a project, the plan's numbers,
  marked "By the plan". The "Applied" notice says the three too (#248).

### Fixed

- The island no longer leaves its bottom edge drawn for a moment as it
  folds: on macOS one or more lines stayed behind until the end of the
  animation (#251).

## [0.11.5] - 2026-12-01

### Fixed
- Ferlo no longer closes when a Codex command ends in its shell's `-c '`.
- An Atlantis plan whose output holds a code fence (in a heredoc, indented
  four spaces or more, or with a tab) no longer hides the destroys and alerts
  after it.
- A change in Settings no longer saves the defaults over a preferences file
  Ferlo could not read: a file it cannot understand is kept beside it as
  `prefs.json.bad-…` and the change starts from the defaults; a read error
  refuses the change and says so.
- The update check gives up after a minute: a hung request stopped every
  later check until Ferlo was opened again.
- The box gives the focus back to its field when a click on one of its
  buttons left it nowhere, so Esc and typing work again at once.
- **Ask to fix** and **Run the plan** keep what you had written for the same
  conversation, below the new text, when both fit in the box.
- Selecting text in a conversation no longer drags the island.
- Settings: an error from a change of the island or of Personalization shows
  in the block where the change was made, not above the mascots; Claude
  Code's status is read again when the window comes forward after a failure;
  Skills and plugins says when it could not read.
- The reviewer's settings are saved in order (a quick second change is no
  longer undone by the first), and its instruction when you leave the field.
- Screen readers: the island's settings and pull-request buttons have names,
  and the reviewer's choices say whether they are picked.
- Windows: stopping a request no longer sends a second kill to a process id
  that may belong to another program by then.

## [0.11.4] - 2026-11-30

### Added
- **Conversations in the box** (#225): the box goes on with the agent's last
  conversation (**+ New conversation**, or another folder, starts one), and
  **Go on here** picks up an older one; the Requests tab is now
  **Conversations**, one row per conversation with its messages inside (yours
  in bubbles, each answer under it) and **Rename**. Notices
  say the conversation's name.
- **Who is working, on the closed island** (#226): the icon of each agent at
  work comes out from behind the mascot, a ring of its color turning round
  it, and the icon itself tells when it finished, needs you or failed; the
  reviewer's ring turns in its color, then shows what it found. In Settings →
  Personalization → Agents at work: Icon in a ring, Mascot at work, Light
  round the edge or Only the notices.
- **Skills and plugins**, a page of Settings (#227): Claude Code's plugins,
  skills and subagents, and the Codex's skills and plugins, with what each
  is for and a search. Only shown: Ferlo installs, removes and changes nothing.

## [0.11.3] - 2026-11-30

### Added
- **Mode, model and effort in the box, as in Claude Code's own menus**
  (#219). The mode, on the right under the field: Claude Code in **Manual**
  (as before), **Edit automatically**, **Plan** or **Auto**; the Codex in
  **Edit automatically** (as before), **Plan** or **Auto**. A Claude Code plan
  done gets **Run the plan**: the box opens in Manual with "Go ahead and carry
  out the plan." in it, for your Enter. The model menu is the agent's own
  list, with each model's version and what it is for; under it, the effort
  as dots and, when your Claude Code offers it, **Ultracode**. Each agent's
  last model, mode and effort are remembered; Ultracode is not.
- **A grip to make the open island larger** (#221): the two strokes in its
  corner; drag them and the island grows wider and taller, with more room
  for answers, the terminal and cards. The size is kept; a double click puts
  it back as it came.

## [0.11.2] - 2026-11-30

### Added
- **Three ways to show the box** (#86), in Settings → Personalization →
  Calling the agents: **Row** (the icons over the field, as before), **One
  field** (only the field; its icon, or Tab, shows who can answer) and **Fan**
  (the icons come out of the closed island in an arc, a column at the sides;
  one opens the field).

### Changed
- The box looks as it was planned: who answers are round icons, the one
  answering now with a ring of its color; what you write goes in one field of
  that color with its icon; under it, the folder, the model, the reviewer and
  how it runs.
- New icons: Claude Code is a little creature of squares, orange like its own;
  the Codex is three linked rings, recalling ChatGPT's knot.
- The mini reviewer, switched on in the box, says what it looks at (or that it
  is as it came), or, when it cannot run, what it misses; **Adjust…** opens its
  settings.

## [0.11.1] - 2026-11-30

### Fixed
- macOS: with the dark icon style, the Dock showed Ferlo's icon without the
  mascot's eyes. The system darkens whatever has the icon background's color,
  and the eyes had it; on macOS they are now a shade deeper.

## [0.11.0] - 2026-11-30

### Added
- **Ask from the island** (#86, ADR 0006): a click on the mascot opens a box.
  Pick who answers, Claude Code or the Codex, the folder and the model, write
  what you need and press Enter. The request runs with your own CLI and your
  own account, in the folder you chose; Ferlo asks once whether you trust a
  new folder. Claude Code asks for each permission with a card marked "asked
  from the island", which waits up to 9 minutes and, unanswered, counts as a
  no. The Codex runs in its own sandbox: no network, writing only in the
  folder and the system's temporary folders, none of your MCP servers, and it
  never asks. A green notice brings the first line of the answer; the new
  **Requests** tab shows the last ten (Ferlo keeps 50), with the whole answer,
  **Stop** and **Reply** (the same conversation). Up to three run at once.
- **The mini reviewer** (experimental, off by default): switched on in the box,
  it reads what a Claude Code request changed, once it ends, and lists what it
  found; **Ask to fix** puts its points in the box for your Enter. It only
  reads: no edits, no commands, no network. Its name, color, what it looks at,
  how strict it is, its model and one rule of yours are in Settings → Agents,
  which also shows where Ferlo found Claude Code and the Codex.
- **A terminal in the island** (#86): the terminal icon in the box opens your
  own shell (your login shell, in your home folder; PowerShell on Windows),
  drawn inside the island; ⤢ makes it taller. It keeps running while the
  island folds; **End** closes it.
- **Explain an Atlantis plan** (#162): a click on **Explain** in a plan's card
  asks Claude Code what the plan changes, what is risky and whether it can be
  undone, in plain words. It reads only the plan as Ferlo shows it, with no
  tools; the answer is marked as written by Claude Code, which may be wrong.

## [0.10.1] - 2026-11-29

### Changed
- **The installed app is called Ferlo too** (#85): the installers and their
  files (`Ferlo_<version>_…`), the Start menu and the installed apps on
  Windows, the application menu and the package on Linux, `Ferlo.app` on
  macOS. An update from Cortex leaves one app, with your preferences, your
  rules and your hooks as they were. On Windows, pin it to the taskbar again
  if you had it there. On macOS the updated app renames its own folder from
  `Cortex.app` to `Ferlo.app` the first time it starts, where it is allowed
  to and no `Ferlo.app` is already there; if you kept it in the Dock and the
  icon stops working, drag `Ferlo.app` there again. On Linux
  the `.deb` and the `.rpm` replace the `cortex` package.

## [0.10.0] - 2026-11-29

### Added
- **Personalization** (#194), a new page in Settings. The mascot moved here
  from Island, with the Sticker and the Bolt in front. Pick the **main
  color** (the mascot at rest, the highlights and the opening), the
  **Sticker's body** and the **bandana**, from ready-made colors or your
  system's color picker; the island stays black and each notice keeps its
  color, and eyes that would vanish into the body get a black or a white one.
  Turn the opening's animation, its sound and its mascot swap on or off.
- **A new opening** (#192). Opening Ferlo by hand plays a short journey:
  the Earth, a flight along a road, a cloud, a flying saucer, and your
  mascot landing with the others behind it, to the sound "Aurora". It asks
  "What are we doing today?" and waits for **Time to work!** or **What's
  new?**, a minute at most; a click skips the animation, and a click on
  another mascot makes it yours. After an update, a parcel drops instead,
  the mascot springs out of it, and What's new opens only if you ask.
- **Nine new mascots** (#193): the Sticker, the Sticker with a bandana, the
  Bolt, the Ferret, Pixel, the Neon sign, the Cursor, the F lying down and
  the Firefly. The ones with a body keep its colors, and the island's color
  goes to the eyes, or to the firefly's light. The Sticker is the mascot of a
  new install; whoever already uses Ferlo keeps the mascot they have.

### Changed
- **The app is now called Ferlo** (#85). Every text the app draws says so:
  Settings, the menu-bar item, the opening, the notices, what an agent reads
  when you deny it. The installed app keeps its old name for now, so your
  system still shows Cortex in a few places (the Dock and the app menu on
  macOS, the Start menu and the startup apps on Windows, the installer), and
  its data folder and hooks are untouched: updates and approvals go on
  exactly as before.
- **A new app icon** (#196): the Sticker, dark with a white outline and
  turquoise eyes, on turquoise. It is the same whatever mascot you pick.
- **An icon in place of each agent's initials** (#195), across the island:
  a burst of rays for Claude Code, a six-petalled flower for Codex, a
  four-pointed spark for Gemini, a cell for any other agent, each on the agent's color. They are
  Ferlo's own drawings, made to recall each maker's mark. The agent's name
  shows on hover and is read by a screen reader.

### Fixed
- A downloaded update no longer waits in memory for your click (up to 82 MB
  on Linux): it waits in a private file in Ferlo's data folder, and its
  signature is checked again before it installs. A package changed or gone
  since the download is downloaded again, and the download stops past
  256 MB. (#72)

## [0.9.3] - 2026-11-27

### Changed
- **At the left and right edges the island opens as on top** (#189): the
  standing pill grows along the edge, with the mascot, the counts, the
  agents and the gear one under the other, and the list or the card comes
  out beside it, in one piece. The update and Connect buttons go on top of
  the list.

## [0.9.2] - 2026-11-27

### Added
- **What's new.** After an update, "Update complete" grows into the
  version's news: a card with a picture and a sentence for each, the fixes
  folded, and the versions you skipped below it. It stays until **Let's get
  to work** or the X, and never takes the keyboard; a version with fixes only
  offers them under a small **What changed**. Settings → About → **What's
  new** opens the same list, in the app's language. (#180)

### Changed
- **A new review request always speaks** (#179). It rings blue once and says
  so, even when the island is amber or red; the color stays the most urgent
  one's. Requests that come together get one phrase and one sound ("3 new
  reviews · #1258, #1257 and #1248", or "ana asked for 3 reviews"), after a
  more urgent phrase and once a card in view is answered, and the pull
  request count hops.
  - **The Reviews tab.** Beside Notices and Atlantis, every pull request
    waiting for your review, of every account: the new ones on top, marked
    NEW, then the one waiting the longest, with how long. A click opens it on
    GitHub. Opening the list over the phrase shows this tab.
  - **Each notice ringed in its color** in the list.
- **The island stands at the left and right edges** (#183). Folded, it is a
  standing pill: the mascot on top, the counts under it. A phrase, and the
  pink summary, come in a balloon beside it, in the notice's color; open, the
  panel grows from the edge as before. The bottom corners stay as they were.
- **Drag the island along its edge** (#184): sideways on top, up and down at
  the left and right. The drag starts once the pointer moves 6 points pressed,
  so a click stays a click, and the island stays folded while it moves. Near
  the middle it snaps back; only there it wraps the camera. Cortex remembers
  where it went; another position starts in the middle, and Settings →
  Island → Position has **Center**.

### Fixed
- Three texts in Settings read more clearly. In Portuguese, "Abrir ao ligar"
  becomes "Abrir ao iniciar a sessão" and the updates note says the option must
  be on; in both languages, the pink summary says that of what came while
  Cortex was closed, only GitHub's notices are shown.

## [0.9.1] - 2026-11-26

### Changed
- **Atlantis, live.** While Atlantis runs on your pull requests, or on those
  that ask for your review, the island shows Atlantis's sign beside the pull
  request count: a round icon, a ring turning around it, and how many run.
  - **The Atlantis tab.** A click on the sign, or on an Atlantis notice,
    opens the Atlantis tab, and the island stays open until you click
    outside it.
  - **One card per pull request.** Each card shows the accounts it touches
    (production in red) and the five steps, Prepare → Plan → Approval →
    Apply → Merge, with the current one turning and its time.
  - **What runs now.** An open card says what runs now, with its live log,
    or what it waits for. It also shows the plan's summary, and each project
    with its log.
  - **A turquoise of its own.** A plan of yours ready, or applied, now turns
    the island Atlantis's turquoise, a sixth color in Settings → Notices &
    sounds. It plays the green's sound until its own is picked.
  - **No more gray rows.** Runs still going no longer show as gray rows at
    the end of the list. (#173)

### Fixed
- The island no longer stutters while it opens or folds, as right after a
  click on a notice: a redraw on the way (every agent event is one) stopped
  it for a frame or more, and now it keeps moving. (#171)

## [0.9.0] - 2026-11-25

### Added
- **English and Portuguese.** Cortex speaks Portuguese when your system does,
  and English otherwise; Settings → General → Language picks one for good.
  Every window changes at once, the menu-bar item too, and the Windows
  setup (`.exe`) follows the system's language. (#154)

## [0.8.0] - 2026-11-25

### Added
- **Atlantis plans on the island.** For your pull requests and the ones that
  ask for your review, the island follows each Atlantis plan to its apply:
  red when a plan destroys or replaces something (in place of "A PR has
  critical changes"), fails, or its apply fails; green when your plan only
  adds or changes, and when it is applied. Opening a line in the list shows
  the summary: the counts (`+` add, `~` change, `±` replace, `−` destroy), one
  sentence, alerts for data at risk, production and drift, and the changes
  grouped by project and type, with links to the pull request and the full
  plan. Several pull requests at once each get a line, the most urgent open;
  plans still running, or waiting on another pull request's lock, show in
  gray without a sound. Production is a `production`, `prod`, `prd`,
  `infraestructure` or `network` folder right before the region. (#161)

## [0.7.0] - 2026-11-25

### Added
- **While you were away.** Nothing rings or speaks while nobody is looking:
  the screen locked, ten minutes without the mouse or the keyboard, or the
  computer asleep. Coming back, if something came meanwhile, the island turns
  light pink with a summary (one count per color) and plays a soft sound
  once; it stays until **See all** (the list of notices) or **Dismiss**. A
  card waiting for an answer comes first. Opening Cortex does the same for
  the GitHub notices that came while it was closed. (#157)

## [0.6.0] - 2026-11-24

### Changed
- **Settings is a portal.** A sidebar with one page per subject: Overview,
  Agents, Island, Notices & sounds, GitHub, General and About. The Overview
  shows the state of everything at a glance, and a click opens its page.
  Agents already shows where creating your own agents will go. Nothing a
  setting does has changed, only where it lives. (#151)
- **The first launch plays out.** The island appears only once the welcome
  screen ends (at once if an agent is waiting for an answer), and a new
  install then opens Settings with **Get started**: connect Claude Code and,
  if you want, GitHub. (#152)
- **Quicker GitHub notices.** Pull requests are checked about every 15
  seconds instead of every minute, so an approval or a review request shows
  almost at once. Once a minute while GitHub keeps failing, and on macOS
  while the screen is locked. Failed actions still follow GitHub's own pace,
  about a minute. (#159)
- **Updates are checked every minute** while Cortex is being tested, instead
  of every 6 hours; it goes back to 6 hours afterwards. (#158)

## [0.5.0] - 2026-11-24

### Added
- **A lively mascot.** Its eyes (and eyebrows) follow your mouse, it blinks,
  looks around and naps after 10 minutes with nothing going on; a click
  squashes it with a smile, three quick ones make it dizzy; when the island's
  color rises it smiles for green and shakes for red. On by default; Settings → Island turns
  it off, and Reduce motion keeps it from jumping. It costs next to nothing
  (about 0.2% of one core while you move the mouse) and on macOS it stops
  while the screen is locked. (#145)
- Four new mascots in Settings → Island: Skull, Ninja, Bunny mochi and Samurai
  mochi. (#144)
- **Clear all** on top of the list of notices, when two or more are standing:
  one click clears them all. (#150)

### Changed
- The glasses and mustache mascot has eyes behind the glasses and eyebrows. (#144)

## [0.4.3] - 2026-11-23

### Changed
- "Your PR #128 (Short title) was approved!" is blue, like a review request,
  and rings the blue sound; it was green. (#141)

## [0.4.2] - 2026-11-23

### Changed
- Cortex checks GitHub about once a minute instead of every 3 minutes, so a
  review request, an approval or a failure reaches the island sooner. The
  notices of failed actions are read no more often than GitHub asks. (#138)

## [0.4.1] - 2026-11-23

### Changed
- When someone approves a pull request of yours (not a draft), the island
  says so in green: "Your PR #128 (Short title) was approved!", at its next
  GitHub check (every 3 minutes), even while the checks still run. It takes
  the place of "Your PR is ready"; if the checks then fail, "A PR failed!"
  stands beside it. (#135)

## [0.4.0] - 2026-11-23

### Added
- Notices from GitHub, with GitHub on in Settings: the island turns blue when
  someone asks for your review, green when a pull request of yours is ready
  (approved, checks passing), red when one of yours fails its checks, when an
  action you started fails, or when an Atlantis plan on a pull request
  destroys something. (#131)
- Each notice says what happened in a short phrase ("A PR needs your
  review", "An action failed!", "An agent finished"…) for 5 seconds, with
  where it happened, then the island folds back in its color. Hovering lists
  every notice standing; a click on one clears it, and a GitHub one also
  opens on GitHub.
  Blue has its own sound, softer than the others. (#131)

### Changed
- In the session cards, the "working" dot is gray, as on the island: blue now
  means a review was requested. (#131)

## [0.3.2] - 2026-11-23

### Added
- Updating shows a screen: "Updating…" with the versions, then "Update
  complete, let's get to work?" when the new version opens. If the install
  fails, the screen says so and offers **Try again** or **Continue without
  updating**. Before, the island just vanished and came back. (#127)

### Changed
- The island keeps its color when you hover it. Green, red and an agent's
  own "waiting for you" go back to gray when the agent moves on or when you
  click: the island clears them all, a session's card clears that session.
  (#126)

## [0.3.1] - 2026-11-23

### Changed
- The island opens and folds smoothly, growing from the edge it hangs on,
  instead of jumping to its new size. (#118)
- The opening screen takes about 6 seconds instead of 2. (#117)

### Fixed
- macOS: the island could stay invisible after an update, when the system
  part that draws it stopped answering. Cortex now notices and restarts
  itself once. (#115)
- macOS: opening Cortex while it runs (Finder, Launchpad, Spotlight) opens
  Settings; before, nothing seemed to happen. (#115)
- The app icon and the macOS menu-bar icon are the mascot's eyes, the icon
  the maintainer chose; 0.3.0 shipped the dot with rings by mistake. (#116)
- The three sounds are again the ones chosen on the vision page: plucked
  notes at their own volumes, instead of flat, organ-like tones. (#117)

### Security
- `cookie` 0.18.3, for RUSTSEC-2026-0594 (repeated nonces in private cookies
  after a fork). It comes in through Tauri; Cortex does not use private
  cookies.

## [0.3.0] - 2026-11-23

### Added
- Cortex opens when you log in. **It is on from the first launch of this
  version**; turn it off in Settings → Startup. (#81)
- A new island: a black notch at the top of the screen, the shape of the
  MacBook camera cutout, with a mascot. The mascot and the border take one
  color per meaning: amber while an agent waits for you, green when one
  finished, red when one failed. On a MacBook with a camera cutout, the
  top-center island places its mascot and controls on either side. (#77)
- Up to four agents side by side, each with its own tag and state dot, the
  one that needs you first; cards come one at a time with the next in view.
  (#78)
- A mascot of your choice, from a gallery of eight in Settings → Island, or
  none. (#27)
- An opening screen when you open Cortex: a growing dot, "Welcome", then
  your mascot. About two seconds; a click skips it. (#80)
- Choose the island's screen and one of five positions (top center, either
  side, either bottom corner) in Settings → Island. (#43)
- A sound for each kind of notice: an agent done, an agent waiting for you,
  an agent failed. On by default; mute and samples in Settings → Island. (#79)

### Changed
- A new app icon: a dot with two rings, the dot that opens the island.
  (#101)

## [0.2.1] - 2026-11-23

### Added
- macOS: a menu-bar item with Settings… and Quit Cortex. It quits the app
  even when the island stops responding. (#76)

### Fixed
- Opening a second copy of Cortex (say, from a mounted `.dmg` while the
  installed one runs) no longer leaves the first one deaf to its agents. The
  new copy sees the running one and quits. (#73)

### Security
- `url` updated to 2.5.9, which fixes a crash on deeply nested `blob:` URLs
  (RUSTSEC-2026-0592). Cortex does not parse URLs it receives from agents,
  so this was not reachable through a hook.

## [0.2.0] - 2026-11-21

### Fixed
- Settings says so when removing an Always rule could not be saved, instead
  of showing it as removed until the next launch.
- A hook of yours whose command only mentions `cortex-hook` is no longer
  taken for Cortex's own when hooks are installed or removed.
- An event just under the size limit no longer leaves the agent waiting for
  a card that never appears: it goes straight to the terminal.

### Security
- The hook endpoint reads lines with a size limit, caps connections, sessions
  and waiting cards, and assigns request ids itself. On Windows only the
  pipe's owner can open it.
- The relay gives up after one total deadline on every platform.
- An update download that stalls is abandoned after 15 minutes.

### Changed
- With sessions on the board Cortex no longer wakes up every 2 seconds: it
  sleeps until the next session or card is due.

## [0.1.1] - 2026-11-21

### Added
- Settings → About: "What's new" opens the release notes of the installed
  version, and a local test build shows the commit it was built from.

## [0.1.0] - 2026-11-20

### Added
- Signed, opt-in updates: Cortex asks once whether to check for updates,
  downloads a new release in the background, verifies its signature and
  installs it only when you click "Update and restart" (Linux: AppImage).
- GitHub account groups and per-account visibility, browser sign-in from
  Settings, and GitHub CLI installation through Homebrew or winget.
- A click in another app folds the island, even over a waiting card; the
  handle turns amber until the card is answered, and hovering brings it back.
- Opt-in GitHub pill and card for open PRs, requested reviews and CI status,
  read through the signed-in `gh` CLI every 3 minutes; no token stored.
- Project foundation: Cargo workspace (`cortex-core`, `cortex-hook`, `cortex-app`),
  Tauri 2 application shell, CI on the three platforms.
- The island: live Claude Code sessions, approvals (Allow / Deny / Always),
  `AskUserQuestion` answers, and a hook installer that shows the exact diff and
  keeps a dated backup.
- Settings window: connect or disconnect Claude Code, review and remove Always
  rules, quit.
- Always rules persist across restarts and are re-validated when loaded.
- Edit and Write approval cards show the exact diff (up to 300 lines) before
  you allow them; redraws keep your scroll position.
- The island stays folded into a small handle until a card needs you; hovering
  it shows the live sessions.
- Installers (`npm run bundle`) with the relay embedded; a release workflow
  that builds them from a tag and drafts a release with SHA-256 checksums.

### Fixed
- Account names in the GitHub card were black on the dark island and hard
  to read; text without its own color now uses the island's text color.
- The folded island no longer repaints on every agent event, which with the
  screen locked kept WebKit busy at a fraction of a percent of CPU.
- A question longer than 300 characters, or two questions with the same text,
  could send the answer back under the wrong key or leave the card stuck;
  such requests now go to the terminal, and questions up to 1000 characters
  are shown whole.
- Installing or removing the hooks through a `settings.json` that is a link
  (dotfiles) writes the linked file and keeps the link, and the temporary file
  is private from the start.
- A question card no longer vanishes before you can answer it: the island
  waits up to 110 s (was 50 s). Settings flags hooks installed by an older
  version and offers "Update hooks…".

### Security
- An Always rule for a shell command covers one program and never a command
  line that chains, pipes, redirects or substitutes, nor a command runner
  under any path or case (`/bin/bash`, `BASH`); such commands always ask. A
  card that shows no target (an MCP tool, say) offers no Always.
- The island's web view can no longer move or resize windows.
- Each window can call only the app commands it uses: the island cannot quit,
  uninstall hooks or change rules, and Settings cannot answer approval cards.
