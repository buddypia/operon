# Operon

**A local-first macOS cockpit for AI coding agents.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-black.svg)](#requirements)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)

English · [한국어](README.ko.md) · [日本語](README.ja.md) · Manual: [EN](docs/MANUAL.md) · [KO](docs/MANUAL.ko.md) · [JA](docs/MANUAL.ja.md)

---

Operon is a native macOS desktop app, written in Rust, that gives you one
place to run and supervise AI coding agents — Codex CLI, Claude Code,
Antigravity CLI (`agy`), OpenCode (`opencode`), Grok Build (`grok`), or any custom agent — across all of your projects.
Every agent runs inside its own detached `tmux` session, so the work outlives
the app, stays attachable from a real terminal, and remains fully under your
control.

Everything runs locally. Operon has no telemetry, no accounts, and no cloud
service. The interface speaks English, Japanese, and Korean.

![Operon home: sessions waiting on you, running, and idle across every project](docs/images/01-home.png)

## Screenshots

The screenshots below show the Japanese interface; switch the language in
Settings. The projects, sessions, and agent output in them are a demo.

| | |
| --- | --- |
| ![A Claude Code session waiting on a permission prompt, with the session sidebar and the side panel](docs/images/02-needs-you.png) | ![A Claude Code session in its own git worktree: the live terminal beside the file tree](docs/images/03-session-claude.png) |
| **Needs you** — a waiting permission prompt is detected and the session is counted under 要対応. | **Live session** — the real tmux terminal, with the files, the conversation, and the changes beside it. |
| ![Two agents of one project side by side in split tab groups](docs/images/07-split.png) | ![Working-tree diff with word-level highlights and per-hunk stage and discard](docs/images/04-diff.png) |
| **Side by side** — drag a tab to an edge to watch two agents at once. | **Diff review** — every hunk can be staged or discarded on its own. |
| ![The new-session sheet: agent, parallel run, account, request, and where to work](docs/images/06-new-session.png) | ![Search & actions palette with every action and its key](docs/images/05-palette.png) |
| **New session** (`⌘N`) — templates, GitHub issues, and `@` context for the request. | **Search & actions** (`⌘K`) — every action, session, project, and open file's symbols. |

## Features

### Agent sessions

- Home dashboard with project and session activity at a glance — one line per
  recent session, and a start button for each project — plus `⌘K` to
  find a session by any part of its title, request, agent, branch, or project —
  and a project by its name or path. Arrow keys move the selection, `Enter`
  opens it, and the actions it has always offered are still first.
- One "+" and one search, both in the toolbar: **新しいセッション** (`⌘N`)
  starts a session from any page, and **検索・操作** (`⌘K`) is the only search.
  The sidebar's **履歴** opens local transcript search and the session grid.
- The **セッション** page lists each project's live sessions in the order you
  act on them — waiting on you first, then running, then idle — each with its
  agent's mark and state; finished ones stay in **履歴** unless unread. There,
  sessions that wait for you are pinned above the projects, longest wait first,
  each with how long it has waited and what its agent last said; a row whose
  terminal is running has a one-line reply — type, press Enter, and the words
  reach that agent without opening it; `⌘K` → アイドル中のエージェントへ送信…
  types one line into the idle agents of the project you tick (none is
  ticked until you choose; すべて選択 ticks them all). An agent that
  has been working for a minute or more says for how long — 実行中 · 12分 — in
  its pane's heading and when you hover its state. `⌘J` opens the
  next one and puts the keyboard in its terminal, and the toolbar's **要対応 N**
  does the same while one waits; the Dock icon wears the same number. `⌘K` also finds a session by what its agent
  last said, and among equal matches a waiting session comes first. The side
  panel (files, conversation, changes) opens on the right of the terminal;
  `⌥⌘B` folds it and opens it.
- Below them, the session list is arranged by hand: drag a project by its
  name to move its card, or a session's row to move it among its own
  project's sessions. On the session page the left column lists exactly each
  project's open tabs, in the tabs' order: a row and its tab move together and
  close together; an unpinned session that is stopped or finishes a script run
  closes its tab and moves to **履歴**, while an unrecovered crash stays open so
  its output can be read.
  Right-click a row or a tab to pin it: a pinned session stays first in both
  and cannot be closed until it is unpinned. Each project starts folded to
  its name and its counts; clicking a count opens that status's first session,
  and each further click the next one. The mark beside the name opens its sessions, and
  a filter lists the sessions that match either way. The order, the pins,
  and the projects you opened are kept
  in `session-order.json`, in the same folder as the local index; projects
  added later appear at the top, and newly created sessions appear at the end
  (the rightmost tab).
- Quitting and reopening Operon puts the workspace back: every project's
  session tabs, splits, and front tab, kept in `workspace-layout.json` beside
  the local index, with a tab you closed left closed (file tabs are not
  reopened). A session that was running when Operon quit and whose terminal
  is gone at the next start — the Mac restarted, the tmux server died — or one
  that is force-killed or crashes while Operon is running starts again in its
  own tab by itself (one that crashes again right away is retried after 15, 30, 60, 120 and 240 seconds, then left stopped with a notice): a CLI
  reopens its saved conversation (recovering its local conversation history
  when no ID had been saved yet), a terminal opens a shell in its folder, a
  CLI tab whose conversation cannot be restored stays stopped with its CLI and
  conversation kept for 「再試行」, and an open tab with no CLI behind it reopens
  in place as a shell in its folder (including tabs left lost or failed from a
  previous run). When
  an interactive CLI exits cleanly (status 0), the pane opens a login shell in
  the same folder with the prior scrollback kept above the prompt instead of
  freezing on `Pane is dead`. A terminal you type `claude`, `codex`, or `agy`
  into becomes a session of that CLI from its first report, and shows and
  reopens as one.
- **新しいセッション** opens a sheet over the page you are on: the agent, the
  request, and where to work, with everything else folded under 詳しい設定.
  The launch button sits at its bottom right, and `⌘↩` presses it. A project's
  **概要** tab summarises it — sessions, uncommitted changes, worktrees — and
  finding and restoring past CLI conversations lives in **履歴**.
- The keyboard is a file. Every shortcut the window answers to — the palette,
  a new session, the three pages, settings, the folder picker,
  find-in-terminal, the next waiting session, the side panel — has an id and
  a chord in `keybindings.json`, in the same folder as the local index, and
  `⌘K` lists each action with the key it currently has. `キー割り当てファイルを開く`
  in that list writes the file from the current keys the first time and reveals
  it; it never overwrites one that is already there. A chord is `Mod+Shift+K`
  with `Mod` meaning ⌘, and `null` means no key at all. A file that gives one
  chord to two actions is refused whole and says which two — half a keymap is
  worse than none, because nothing tells you which half took.

- Add projects with the standard Finder folder picker (`⌘O`) or by dragging
  folders in from Finder; scan a workspace and import all of its Git
  repositories at once. A project is any local working directory — Git-only
  views simply stay available when it happens to be a checkout.
- Drop files or images on a running session's terminal to paste their paths
  as a bracketed paste, the way Terminal.app does, so Claude Code, Codex and
  Antigravity CLI attach them. With no terminal in front, a dropped folder
  still adds a project.
- Launch Codex, Claude Code, Antigravity CLI (`agy`), or a custom agent in an
  isolated tmux session, or start an empty tmux session for manual work.
- Configure each launch's model, permission/sandbox mode, and reasoning
  effort. The exact command line each CLI actually accepts is combined,
  shown before anything starts, and invalid combinations are refused up front
  instead of failing inside a freshly opened terminal.
- Queue sessions behind an earlier session when work must happen in order;
  cancel queued work or explicitly start it after a prerequisite failed.
- Retry a failed managed session after safely checking and cleaning up its
  old terminal — without ever deleting the record.

### Supervision

- The session workspace keeps project selection, live-session counts, per-project launch controls and drag ordering on the left. Each project keeps its own open session/file tabs, focused tab and split layout when you switch projects; finished sessions open explicitly from History. Drag a tab to another group or an edge to work side by side or above and below, up to four panes; drag a divider to resize. Each session tab and left-column row leads with its CLI's mark, its state a small badge on the corner holding the state's mark (a running terminal shows none); the **+** right after the last tab offers a terminal, Claude Code, Codex CLI or Antigravity and starts the one you pick in that pane's folder (an agent starts with the options pinned for that CLI, or else the ones it last launched with; options that need the danger acknowledgement open the launch sheet instead). Closing a session tab (✕ or `⌘W`) leaves its agent running.
- Inspect and message a live agent session without leaving the app.
- A turn that finishes, or stops to ask, while you are reading another session
  leaves that session marked in the list until you open it, and the banner at
  the top of the home screen lists the sessions that want you, or says none do — the ones waiting
  for an answer, the ones that exited abnormally without an automatic restore,
  the ones stopped on a prerequisite that failed, and the ones
  you have not read, counted once each. It opens the session list already
  narrowed to exactly those. Mark a session unread again from its row menu to
  come back to it. Marks are for the session you are in and do not survive a
  restart.
- Narrow the sessions to what you can act on. Three tiles in the **セッション**
  sidebar's header — **要対応**, **実行中**, **アイドル** — each
  carry a live count, and a segment below them narrows by CLI (Codex, Claude
  Code, Antigravity, others). Turning one on leaves only those sessions,
  dropping the projects that have none; several can be on at once, the column
  says how many it shows with a **クリア** beside it, and the same three filter
  the list in **履歴**. Nothing is selected when the app starts, so a filter
  never survives a restart to hide a session without explaining itself.
- Where an agent CLI supports it, Operon registers a small status hook in that
  CLI's own settings file, so working, waiting, and finished come from the CLI
  itself rather than from reading its screen — within about a second, naming the
  tool it is running, and without a resume or a `/clear` being mistaken for a
  finished turn. Registration is one switch in Settings, it preserves every
  entry the file already held, and turning it off removes exactly what it added.
- Operon reads each managed terminal's own screen to tell a session that is
  still working from one that is blocked on a question, and shows that state
  beside every session, with a count of those waiting for an answer.
- Scroll back through thousands of lines of terminal output in-app and copy
  the whole buffer without its colour codes in one click; open the underlying
  tmux session or the project folder with one click.
- Rename any session in place by double-clicking its title; restored,
  resumed, and plain terminals carry a badge saying where they came from.
- Optionally receive a native macOS notification when an agent finishes a
  turn, stops on a prompt that needs an answer, or exits.
- Recover running tmux sessions if the local index is ever lost.
- Persist session metadata locally and search sessions across projects.

- **Agents that direct agents.** An agent in one of Operon's sessions can see
  and steer the others of its project with Operon's own executable, whose path
  every managed session has in `$OPERON_EXECUTABLE`:
  `"$OPERON_EXECUTABLE" agents list` names each session and its state
  (`working`, `waiting`, `idle`, …), `read <ID>` prints the last lines of its
  screen, `send <ID> <text>` types one line and Enter into it, and
  `wait <ID>` returns when it has finished its turn or stops on a prompt. A
  send reaches only a session of the same project whose agent has finished
  its turn or not yet had its first request — the screen is checked again just before typing — and never
  carries a line break or a control character; what was sent is in the
  target's terminal for you to see. The states come from what the window
  already shows, written to `agents.json` beside the local index while Operon
  runs; with Operon closed the command says so. These limits are guardrails,
  not a security boundary: allowing an agent to run `agents send` lets it
  prompt the project's other agents with their permissions.

### Git, diffs, and files

- Inspect working-tree changes, commit history, repository files, skills, and
  instruction files per project; list open GitHub pull requests with review
  and CI-check summaries through `gh`.
- Every diff is drawn the way an editor draws one: split back into files that
  fold shut, numbered against both sides of the change, and coloured by what
  each line did. Where an agent rewrote a line in place, the words that
  actually changed are marked inside the row, so a one-argument edit in an
  eighty-column line is found by looking rather than by reading. Untracked
  files, renames, and repositories without a first commit are included.
- A file's diff in the editor reads side by side — the older text on the left,
  the newer on the right — or interleaved, and the choice is remembered. F7 and
  ⇧F7 step between changes. A picker compares the file with any revision in its
  history, and the 注釈 (annotate) view shows each line's commit, author, and
  date; from a line, open what that commit changed or compare it with the
  working copy.
- Create and select isolated Git worktrees for parallel sessions; remove only
  clean, inactive worktrees after an in-app confirmation. A new worktree starts
  from the project's mainline — what `origin/HEAD` names, else `origin/main`,
  `origin/master`, `main`, `master` — rather than from whatever the project
  folder happens to have checked out, and the confirmation says which one it
  used. Asking for a name that is taken gives you the next number instead of a
  refusal, so running the same task a second time in parallel is the same
  keystrokes as running it once.
- A repository can say once how a fresh checkout of it is prepared, by
  checking in `.operon/setup.sh`. After a worktree is made, Operon shows you the
  first lines of that script and asks; saying yes runs it in a session of its
  own, which you can watch, scroll, and stop like any other. Tick the box and
  the same contents run without asking next time — edit one character and it
  asks again, because what you approved was the script and not its file name.
- Notes on a diff, handed back in one message. Click a changed line while you
  are reading and write what is wrong with it; the note sits under the line, and
  it is still there after you quit. One action turns every note in the project
  into a single message naming each file and line, and sends it to the agent
  running there — refusing while that agent is mid-turn, because that is how a
  prompt gets cut in half. A note whose line has changed since you wrote it says
  so rather than being moved to a line that might not be the right one.
- Finish the work without leaving the screen you read it on. Tick the files
  that belong in the change — an agent that touched something nobody asked for
  can be left out — write the message or have a local agent CLI draft it from
  the staged patch, and push. The draft lands in the field for you to edit; it
  never becomes a commit by itself. Push refuses when the remote has moved on,
  and there is no force push in Operon in any spelling: a test forbids the
  strings from appearing in the source at all.
- Three worktrees mean three dev servers on ports handed out in start order.
  Each session's header names what its own folder is listening on — `:5173
  vite`, `:3001 node` — read from `lsof` and joined by the owning process's
  working directory to the deepest folder that contains it: a session's
  worktree, any git worktree of the project (with or without a session), or
  the project root. The menu behind it lists this folder's servers and, under
  a separate heading, the rest of the project's, each named by its folder;
  when only the rest of the project is serving, the header says how many,
  muted. Each row opens the URL, copies it, or stops the server: Operon shows
  the process, PID and folder, asks first, checks the PID still holds that
  port under that name, sends SIGTERM, and says whether it stopped. A project
  serving nothing says nothing. Under each row, and again in the stop
  confirmation, Operon shows which session started the server, when it started
  and how long ago, its command line, and whether its parent has exited. The
  session is read from the `OPERON_SESSION` variable the server inherited from
  its session's terminal — `/bin/ps` reads it once per scan for every listed
  PID, with a 4 MiB ceiling, and keeps nothing else of the environment — so it
  survives the parent exiting; a process that did not inherit it (an MCP server
  an agent launched, anything started outside Operon) says "Started by
  unknown". A server whose session has stopped or been removed is marked "Left
  running?" and counted in the header. The command line is redacted before it is kept (`NAME=value` and
  `--flag value` where the name holds KEY, TOKEN, SECRET, PASSWORD, AUTH,
  CREDENTIAL or COOKIE, the word after `Bearer`/`Basic` or after such a header
  name, URL user information and such query values, common token prefixes) and
  cut at 1000 characters. It is a pattern list, not a guarantee: a short flag
  glued to its value (`-pSECRET`), a value after a flag whose name does not say
  what it is (`-p secret`), and a quoted value with spaces in it are shown.
  Nothing is recorded across scans.
- `⌘F` searches a session's scrollback. Every occurrence is washed where it
  sits — columns counted in terminal cells, so the mark lands on the text even
  on a Japanese line — and Enter steps through them while the pane scrolls to
  keep up. Nothing you type while searching reaches the agent, and a query being
  composed in an IME does not search until it is committed.
- How much of the Claude window is spent, in the toolbar, without Operon making
  a request of its own. Claude Code hands its own status-line command a
  `rate_limits` object on every turn, piggybacked on a response it already made;
  Operon installs a reader in that slot — never over one you already use, and
  never back into one you have emptied — and the number arrives over the same
  local socket the status hooks use. Past 80% the number turns amber; older than
  half an hour it goes faint and says its age.
- Ticking files and committing rewrites the git index: it is emptied and then
  refilled with exactly what was ticked, so a file staged by hand and then
  unticked cannot ride along. Drafting a message does the same, before the CLI
  ever runs. One selection it will not touch is a hunk selection — if `git add -p`
  in a terminal pane left part of a file staged and part not, both actions refuse
  by name rather than flattening it, because that selection lives only in the
  index and nothing could bring it back.
- **Land a worktree.** One action merges a finished worktree's branch into the
  mainline locally with `git merge --no-ff`, from the worktree tab or a session's
  terminal menu. It refuses while either tree has uncommitted changes, while a
  session is running or queued in that worktree or the main checkout, or when
  the branch has nothing to merge; a conflict rolls the merge back and names
  the files. Afterwards the worktree and the merged branch are removed
  (`git branch -d`) unless you untick that.
- **Run scripts (`.operon/run.sh`).** A repository that checks in a run script
  for its dev server or build gets a 実行スクリプト item in the terminal menu.
  Each run shows the script first and asks; the file is read again on approval
  and must still match what you saw, and that approved copy runs in a terminal
  of its own, which the same item then stops.
- **Pull requests and issues through `gh`.** **PR を作成…** beside push, or in a
  worktree session's terminal menu, opens a title, a description, and a draft
  switch, and runs `gh pr create`; the branch is pushed with **push**, never
  behind your back. In the new-session sheet, **GitHub Issue から取得…** lists
  open issues, and choosing one fills the request and the session name.
- **Checkpoints.** In a worktree session, every request you send records a
  snapshot of the worktree under `refs/operon/checkpoints/` without touching
  the index (with the status hooks on), and the terminal menu takes one by hand.
  The same menu lists the latest five: copy the diff since one, or roll the
  files back to it. A rollback restores tracked files at once and leaves files
  created since then in place.
- **External editors.** Open a worktree, the project folder, or the file in the
  built-in editor in VS Code, Cursor, Zed, Windsurf, Antigravity, Void, or
  Finder, picked from a menu each time.
- **Stage or discard one hunk.** Every hunk header in a diff carries
  **ステージ** and **破棄**, acting on that hunk of the project's checkout and
  nothing else in the file. 破棄 does not ask first.
- **`@` context and parallel runs.** Typing `@` in the request offers `@diff`,
  `@knowledge:<title>`, and project files (once the ファイル tab has scanned),
  inserted as text for the agent to read; Operon does not expand them. Tick
  複数エージェントで並走 to give the same request to two or three agents, each
  in a worktree and branch of its own, and compare what they did.
- **Code and errors to the agent.** **エージェントに送る** in the editor sends an
  excerpt of the open file to the newest agent running in the project, or puts
  it in a new session's request when none is. 直近のエラーをエージェントに送る in a
  terminal's menu finds the last error or stack trace in that pane's recent
  output and types it into the same pane. `⌘K` also lists the selected
  project's files and the symbols (`fn`, `struct`, `enum`, `trait`,
  `interface`, `class`, `type`) of files open in the editor, and opens them at
  that line.
- **Prompt templates.** **テンプレートを挿入** in the new-session sheet adds a
  built-in request — review this diff, fix the CI error, resolve merge
  conflicts, add tests — or one of the repository's own `.operon/prompts/*.md`.
- The path in a stack trace is the way to the file. Hover it in the terminal
  and it underlines; click and the editor opens at that line. Addresses a dev
  server prints open in the browser the same way. Only paths that resolve to a
  file inside the session's own folder are offered, so nothing underlined is
  unfollowable and a trace naming somewhere else cannot become a way of reading
  it — including in a worktree session, where the file is opened against that
  worktree and the tab says which branch it came from, so two copies of the
  same path are never mistaken for one. While the pane has focus a plain click
  still just goes to the pane — hold
  ⌥ to open — because an agent being talked to should not lose the keyboard to
  whatever scrolled under the pointer.
- Built-in editor: a folding project tree with a Git badge beside every file
  an agent touched, tabs, line numbers, syntax highlighting for common source,
  script, markup, data, and configuration formats, and `⌘S` to save. Markdown
  renders as Markdown — the format agents write their plans and reviews in —
  with checklists drawn as checkboxes and fenced code coloured by the language
  it names, and each file offers a one-click diff against the last commit.
- Save over an agent's work, never: a file that changed on disk after it was
  opened refuses the save and says so, rather than silently winning the race.
- Notice an agent's work, always: the open file is compared against the disk
  every two seconds. With nothing typed, the agent's write simply becomes what
  you are reading and the app says it reloaded; with unsaved edits, a bar offers
  the reload and the diff rather than choosing for you.

### Cross-CLI session handoff

- Resume a discovered or managed Codex, Claude Code, or Antigravity session in
  a managed tmux terminal using the provider's own resume identity, preserving
  the complete conversation history.
- Two subscriptions for the same CLI, without logging out of either. An account
  is the folder Codex or Claude Code keeps its login in; register it once, pick
  it beside the agent when starting a session, and that session runs as it. The
  managed hooks go into every registered folder as well as the machine's own, so
  a session under a second login still reports what it is doing, still marks a
  finished turn unread, and still shows its usage. Nothing inside the folder is
  ever read, and nothing about it leaves the machine.
- The permission mode, the reasoning effort, and the switches each CLI accepts
  are chosen on the launch screen, from that CLI's own list — Operon never
  writes a flag of its own. Two switches the CLI refuses together cannot both be
  on, and one it refuses beside a mode is not offered while a mode is set. A
  switch the CLI's own table names as running without asking is marked, and
  cannot be launched until the warning beside it has been agreed to in writing —
  including when it is typed by hand into a custom command, which is judged by
  reading the command rather than the picker. An argument no table names but
  whose own name marks it a permission escape asks too, so a flag a CLI ships
  tomorrow is gated today; a flag a table has judged keeps the table's answer,
  in both directions.
- A resume reopens the agent that was having the conversation, not a default
  one: the model, the mode, and the switches the terminal was launched with
  travel with it, minus the ones that contradict a resume. The verb's hover text
  names what is coming, and takes the danger mark when one of them is a choice
  that needed acknowledging the first time.
- Hand off any conversation from Claude Code, Codex CLI, or Antigravity into
  any of the three — either of the other two, or a fresh session in the same CLI
  without disturbing the first.
- Handoffs extract the initial request and recent User / Assistant turns by rule
  from the transcript files the CLIs already saved locally, without mutating the
  destination CLI's internal store. The source bytes stay in a local verbatim
  archive alongside `handoff-bundle.md` and `manifest.json`, and the destination
  CLI starts a fresh native session with that compact Handoff bundle.
- The bundle also carries the source's last 3 tool results — a test run, a
  build log — each shortened by rule to at most 1,000 characters: repeated
  lines become one line with a count, and the first and last lines survive
  with the lines between them that report an error or a failure. What is
  left out is counted or marked, and the whole output stays in the snapshot. A tool
  result never reaches the destination as something the user or the
  assistant said, and neither does reasoning.
- Each destination can start on a model and reasoning effort of its own, set
  under the destination picker in the history tab and remembered per CLI; the
  session menu names them beside each destination. Left empty, the CLI's own
  default applies.
- Handing the same conversation off again while it has not changed — after
  picking the wrong destination, say — reuses the earlier snapshot and its note
  instead of copying the transcript again. A conversation that has moved on is
  snapshotted afresh. A handoff archive no handoff has used for seven days is
  deleted at the next startup or handoff; archives from the earlier full-history
  restore are left alone.
- A handoff holds a modal window naming the source conversation, the destination,
  and the elapsed time — sendable to the background at any point.
- Local history search covers recent Codex and Claude JSONL transcripts
  (including generated titles) and discovers project-scoped Claude sessions
  launched outside the app — all read locally, nothing uploaded.

### Project knowledge (opt-in)

- Turn a project's Claude Code, Codex, and Antigravity conversations into short
  notes — decisions, causes and fixes, procedures, cautions, facts — each linked
  to the conversation it came from. Off until enabled per project under
  Project › ナレッジ.
- Meaning is judged on this Mac by [EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2),
  run in-process on the GPU through llama.cpp's Metal backend. The 310 MB model
  is fetched once from a pinned Hugging Face revision, checked against its
  SHA-256, and can be removed again from Settings › データと復旧.
- Exchanges are ranked locally first; only the few worth keeping go to an
  available CLI (Claude Code, Codex, or Antigravity) for a read-only, ephemeral
  summary — at most 30 calls a day, run outside the project's tree.
- Notes that recur are reinforced rather than duplicated. Notes nobody reads
  fade with a 30-day freshness clock and are removed; referenced or pinned
  notes stay.
- Each note says whether its conversation confirmed it — 検証済み when a test,
  a command's output, or the person did, 未確認 otherwise — and says how. A
  later conversation that confirms an unconfirmed note promotes it; a confirmed
  note never goes back. Search shows the same, and `--json` carries `verified`.
- When a conversation shows a note is wrong or out of date, the summarising CLI
  is shown the nearest existing notes and the note is rewritten in place with
  what is true now, keeping its references and earlier sources. Pinned notes
  are never rewritten.
- When a Claude Code or Codex session starts in a project with knowledge on,
  that CLI is given the titles of up to 10 notes (pinned, verified, and
  recently used first) and the command to search them, never their bodies.
- Search by meaning in the ナレッジ tab, in local history search (whole
  conversations of opted-in projects), and from agents:
  `/Applications/Operon.app/Contents/MacOS/Operon knowledge search "query" --json`
  inside a project returns that project's notes and counts the reference.
- 表示: マップ lays the notes out in 2D by meaning: near meanings are joined
  by thin lines, related notes are outlined as a group named after its most
  central note, a point's size is how often it was referenced and its strength
  its freshness. Drag to pan, scroll or pinch to zoom; choosing a group or a
  point opens it beside the map. The layout is computed in the background and
  remembered, so notes stay where you last saw them as new ones arrive.

### A UI that keeps its promises

- Three themes ship — ダーク (default), ライト, and ハイコントラスト（ダーク） —
  switched live from Settings, including terminals that are already open.
  Every colour comes from a semantic role, each theme mixes those roles for
  its own surfaces, and automated tests hold every ink/surface pair to the
  WCAG 2.1 AA ratio for its size. The terminal's sixteen ANSI colours follow
  the theme too. [`DESIGN.md`](DESIGN.md) is the source of truth.
- Repeated actions use one shared icon vocabulary drawn from
  [Phosphor Icons](https://phosphoricons.com) (MIT), bundled as a font so the
  whole app draws its marks at one stroke weight; tests verify every glyph
  exists in the font rather than quietly becoming a blank box.
- The in-app interface is available in Japanese, English, and Korean (detected on
  first launch, changeable in Settings); strings not yet translated fall back
  to Japanese.

### Safety rails

- Only one Operon process may use the local session index at a time; a
  second launch warns and exits instead of risking last-writer-wins data loss.
- The metadata store carries a schema version. Updates go through a temporary
  file, flush, atomic rename, and directory flush; unsupported newer stores
  are preserved untouched instead of overwritten, and legacy indexes are
  imported atomically on first launch as a rollback snapshot.
- Stopping a running session writes a durable cancellation record before tmux
  is touched, so an interrupted stop stays retryable and reconciles correctly
  after restart.
- Agent commands are resolved on `PATH`, never probed. A command that fails
  on its first line stays readable: panes are retained, so exit status — not
  disappearance — is what counts as failure, and a session removed from
  outside the app is recorded as 結果不明 rather than 失敗.
- Scans are bounded and honest about it: the editor tree caps itself (and
  skips `.git`, `node_modules`, `target`, `.next`), files beyond 128 KiB open
  read-only up to 8 MiB, diff capture shares a fixed budget with explicit truncation
  notices, annotate reads at most 4 MiB of blame (past it the view says the
  file is too large), the revision picker lists the newest 200 commits, the folder picker reads
  at most 5,000 directory entries of one folder (and says when it stopped there),
  transcript search caps candidates, bytes, and lines, and the handoff
  archive sweep looks at 4,096 entries and 256 KiB of each manifest per pass. Use an
  external editor for a complete view of very large repositories.

### Mobile remote access (opt-in)

Monitor running sessions, read terminal snapshots, answer approval prompts, or
switch to full remote input from a mobile PWA via an outbound-only TLS (`443`)
relay — no open inbound ports or UDP hole-punching required:

- **Default off**: Operon opens zero remote connections until explicitly enabled
  in **設定 → リモート接続**.
- **End-to-end encrypted (`v1`)**: Mutual P-256 ECDSA + ECDH authentication,
  HKDF-SHA256 directional keys, and AES-256-GCM frames with monotonic sequence
  numbers (`docs/REMOTE_PROTOCOL.md`). Single-use 300 s QR pairing passes secrets
  exclusively in the URL fragment (`#pair=`), never query strings.
- **Permission modes & Kill Switch**: Start in **読み取り専用** (`ReadOnly`),
  unlock prompt/reply actions with **承認・チャット** (`ChatAndApprove`), or
  authorize raw terminal keys in **フル操作** (`FullControl`). Cut all mobile
  connections immediately with the Emergency Stop toggle or revoke individual
  devices cleanly (`4001`).
- **Self-hostable Cloudflare Workers + Durable Objects relay (`relay/`)**:
  Deploy your own zero-knowledge relay and PWA with `cd relay && npm install &&
  npx cf login && npm run deploy` (`relay/README.md`).

## Requirements

| Requirement | Notes |
| --- | --- |
| macOS | Apple Silicon or Intel |
| Rust toolchain | Install via [rustup](https://rustup.rs/) if `cargo` is unavailable |
| tmux | Required to launch sessions |
| At least one agent CLI | `codex`, `claude`, or `agy` on `PATH`; custom agents welcome |
| gh (optional) | For the GitHub pull-request view |

When launched from Finder, the app also checks common Homebrew and local-bin
locations so those tools remain discoverable.

## Getting started

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

The first-run screen shows whether tmux and your agent CLIs are ready and
links to setup help when something is missing. Quit any installed build before
running from source (and vice versa) — the single-instance lock protects your
session index.

### Package a macOS .app

```sh
bash scripts/package-macos.sh
```

The script builds the locked dependency set for your Mac's architecture,
stages and verifies the new bundle, then replaces `dist/<App>.app` using
macOS's atomic bundle swap; normal failures restore the previous bundle, and
the last known-good build is kept alongside for manual rollback. The bundle
is ad-hoc signed for local development — public distribution to other Macs
requires an Apple Developer ID certificate and notarization, and Gatekeeper
may require an explicit local approval meanwhile.

### Switch between canary (battle-test) and stable builds

To verify new changes in `dist/Operon.app` while keeping a proven daily-driver
bundle at `/Applications/Operon Stable.app`, use `scripts/operon-channel.sh`:

```sh
bash scripts/operon-channel.sh status           # show HEAD, running process, and canary/stable commits
bash scripts/operon-channel.sh canary --build   # package dist/Operon.app and switch to canary
bash scripts/operon-channel.sh stable           # quit canary and switch back to /Applications/Operon Stable.app
bash scripts/operon-channel.sh stable --promote # atomically promote verified canary to /Applications/Operon Stable.app
bash scripts/operon-channel.sh stable --rollback # restore the previous stable bundle
```

Because agent sessions run in `tmux`, quitting and switching between `canary`
and `stable` leaves live sessions running and reattaches them on launch.

### Run a development build beside the stable app

`canary` and `stable` are one app in two places — same bundle ID, same data,
same `tmux` server — so only one of them runs at a time. The development
install is a separate app that stays open beside it:

| | Stable | Development |
| --- | --- | --- |
| Bundle | `Operon.app` (`local.operon`) | `Operon Dev.app` (`local.operon.dev`) |
| Data | `~/Library/Application Support/com.local.operon/` | `~/Library/Application Support/com.local.operon-dev/` |
| `tmux` server | the default one | `tmux -L operon-dev` |

```sh
bash scripts/operon-channel.sh dev --build   # package dist/Operon Dev.app and open it beside the stable app
bash scripts/package-macos.sh --dev          # build the development bundle only
OPERON_CHANNEL=dev cargo run                 # unbundled, against the development data
```

The development install starts empty: its own projects, sessions, settings,
remote pairing and search model. The hook registrations in each CLI's own
settings (`~/.claude`, `~/.codex`, …) are shared files, so while a stable
install with hooks turned on exists on the Mac the development install leaves
them alone; events from a development session still reach the development
install, because the hook script reports to whichever install started the pane.

## Privacy

Operon itself uses no telemetry, account, or cloud service. Coding agents
run as separate tools and may send project content to their configured
provider; review each agent's permission and sandbox mode before launch. The
local shared-session archive contains original transcripts and may include
sensitive prompts, tool outputs, and code; Operon creates its directories `0700`
and each snapshot `0600`, so only the account that made them can read them.
A handoff archive is deleted seven days after a handoff last used it.

Project knowledge, when a project opts in, is stored in Operon's data folder —
never in the repository — under the same `0700`/`0600` modes. Its one network
access is the model download from huggingface.co; embedding runs on this Mac.
The candidate exchanges it asks a CLI to summarise go to that CLI's provider,
the same one that already had the conversation.

Mobile remote access, when enabled by the user, opens an outbound WSS (`443`)
connection only to the configured self-hosted or chosen relay URL. Host keys,
pairing offers, and paired device identities sit in `0700`/`0600` sidecar
files, and only AES-256-GCM ciphertext and SHA-256 routing hashes cross the relay.

## Contributing

Issues, pull requests, and translations are welcome — see
[CONTRIBUTING.md](CONTRIBUTING.md) ([한국어](CONTRIBUTING.ko.md),
[日本語](CONTRIBUTING.ja.md)) and the [Code of Conduct](CODE_OF_CONDUCT.md).
See [CHANGELOG.md](CHANGELOG.md) for release history.
Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md). Please keep documentation changes in sync
across [README.md](README.md), [README.ko.md](README.ko.md), and
[README.ja.md](README.ja.md).

## License

Released under the [MIT License](LICENSE).

Third-party bundled assets retain their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The agent icons in
`assets/agent-icons/` are trademarks of their owners and are **not** covered by
the MIT License.
[Phosphor Icons](https://phosphoricons.com) (MIT,
[`assets/fonts/LICENSE-PHOSPHOR.txt`](assets/fonts/LICENSE-PHOSPHOR.txt)) and
[Sarasa Gothic](https://github.com/be5invis/Sarasa-Gothic) (SIL Open Font
License 1.1,
[`assets/fonts/LICENSE-SARASA.txt`](assets/fonts/LICENSE-SARASA.txt)).
