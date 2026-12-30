English | [日本語](MANUAL.ja.md) | [한국어](MANUAL.ko.md)

# Operon User Manual

Operon is a local-first macOS app for running and supervising AI coding agents
(Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok Build, or a custom
command). Each agent runs in its own detached `tmux` session, so the work keeps going if you quit the app.

This manual covers day-to-day use. For the feature overview see
[README.md](../README.md); for contributing see [CONTRIBUTING.md](../CONTRIBUTING.md).

> **About label names.** Operon's interface is available in English, 日本語, and
> 한국어, but not every label has been translated yet. A label that is still
> untranslated appears in Japanese in every language. In this manual, a label
> shown in bold such as **New session** is what you will see in the English UI;
> an untranslated one is written as **停止** (Stop) — the Japanese text on screen
> followed by its meaning.

## Contents

1. [Installation](#1-installation)
2. [Core concepts](#2-core-concepts)
3. [Starting and managing agent sessions](#3-starting-and-managing-agent-sessions)
4. [Supervision, status, and notifications](#4-supervision-status-and-notifications)
5. [Git, diffs, files, and the editor](#5-git-diffs-files-and-the-editor)
6. [Cross-CLI handoff](#6-cross-cli-handoff)
7. [Knowledge](#7-knowledge)
8. [Keyboard shortcuts](#8-keyboard-shortcuts)
9. [Settings and language](#9-settings-and-language)
10. [Data locations and privacy](#10-data-locations-and-privacy)
11. [Troubleshooting](#11-troubleshooting)
12. [Uninstalling and removing data](#12-uninstalling-and-removing-data)

---

## 1. Installation

### Requirements

| Requirement | Notes |
| --- | --- |
| macOS 12 or later | Apple Silicon or Intel (the packaged bundle declares 12.0 as its minimum) |
| Rust toolchain | Only to build from source; install with [rustup](https://rustup.rs/) |
| `tmux` | Required to run sessions. `brew install tmux` |
| At least one agent CLI | `claude`, `codex`, `agy` (Antigravity), `opencode`, or `grok` on `PATH` — or any custom command |
| `gh` (optional) | Enables the **PR** tab, creating pull requests, and starting from an issue |

### Download the app

Download `Operon-<version>-macos-universal.zip` from
[Releases](https://github.com/buddypia/operon/releases), unzip it, and move
`Operon.app` to `/Applications`. The app is not notarized, so macOS stops the first
launch: open *System Settings → Privacy & Security* and press *Open Anyway*. Operon
does not update itself; replace the app with a newer download when you want one.

### Build and run from source

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

Quit any installed copy of Operon before running from source, and the other way
round (see [Single-instance lock](#11-troubleshooting)).

### Package a macOS app

```sh
bash scripts/package-macos.sh
```

The script first runs `cargo fmt --check` and
`cargo clippy --locked -- -D warnings`, then builds with the locked dependency
set and writes `dist/Operon.app`. With `--full` it also runs
`cargo test --locked` before building. Copy that bundle to `/Applications` yourself
if you want it there; the script never touches `/Applications`.

The bundle is **ad-hoc signed**: it runs on the Mac that built it, but it is not
signed with a Developer ID or notarized. On another Mac, open it the first time as
described in [Download the app](#download-the-app), and add `--universal` when that
Mac may have another processor. Opening without that step requires an Apple Developer
ID certificate and notarization.

### First run

With no projects added, the middle of the **Session** page shows **Start by opening a project**
and a checklist, **Before starting your first session**, with two rows: `tmux`
and a coding agent (one or more of Codex, Claude Code, Antigravity). If either is
missing, **Open the setup steps** takes you to **Settings → Agent**, where each
tool is listed with its status (the header reads `n/6` available), a
**Recheck tools** button, and a **Setup** button that opens the vendor's
instructions.

Apps launched from Finder have a short `PATH`. Like VS Code, Operon asks your
login shell (`$SHELL -i -l -c`, at most 5 seconds) for its `PATH` once at
startup, so a CLI your terminal runs by name — including ones installed through
mise, nvm, asdf, volta, pnpm or bun — is found by the same name, with no path to
set. It also adds `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`, and
`~/.cargo/bin`. A launch command written as a full path is run as written.

---

## 2. Core concepts

- **Project** — any local folder. Git features appear when it is a Git
  checkout; starting agents and browsing files work anywhere. Adding a project
  never modifies it, and removing one deletes only Operon's record — files,
  branches, and worktrees stay.
- **Session** — one agent running in one `tmux` session, named `operon-` plus
  eight characters. A session belongs to a project and may run in a **worktree**.
- **Worktree** — an extra checkout of the same repository on its own branch, so
  several sessions can work in parallel without touching each other's files.
- **Agent** — the tool a session runs: **Claude Code**, **Codex CLI**,
  **Antigravity CLI (agy)**, **OpenCode**, **Grok Build (grok)**, or a custom
  command. (Internally Antigravity is
  stored under the older id `gemini`; the app and these docs call it Antigravity.)

The window has a toolbar and three pages:

- **Home** (⌘1) — what is running now, what is waiting for you, recent
  sessions, and a start button per project.
- **Session** (⌘3) — three columns. On the left, the projects with their live
  sessions, the status tiles, and **History**. In the middle, tab groups holding
  session terminals and files; drag a tab to an edge to split, up to four
  groups. On the right, the side panel (**Files**, **Conversation**,
  **Changes**). **History** swaps the middle for past sessions and
  conversations. The **+** beside the left column's heading, or a right-click
  on the column's empty space or a project's name, starts a new session or
  adds, scans for, or removes a project without leaving the page. The left
  column is the list of projects: click a project's name (or press ⌘2,
  **Open project**) and the middle becomes that project's detail, with its
  tabs **Overview**, **Changes**, **worktree**, **PR**, **Files**, **Agent
  settings**, and **Knowledge**. **Back to terminal** or a session row returns
  to the terminals.
- **Settings** (⌘,).

The toolbar holds **New session** (⌘N), **Search & actions** (⌘K), the Settings
button, and — when available — the remaining quota of each account.

---

## 3. Starting and managing agent sessions

### Add a project

From the **+** of the **Session** page's left column choose **Add project…** (⌘O) to open the
**Open a project folder** sheet. Type a path (`~` works) and the folders that
match are listed below. As in Finder, a click selects a row, a double-click
(⌘↓) goes into that folder, and ⌘↑ goes to the folder above; ↑↓ move the
selection, and **Open** (Enter) adds the selected folder (or, with nothing
selected, the typed one). Tab completes a name. Click the **Name** or **Date
modified** heading to sort, and again to reverse. The sidebar reaches Home,
Desktop, Documents, Downloads and the folders that hold your projects; ‹ ›
(⌘[ ⌘]) go back and forward, and **Show hidden folders** (⌘⇧.) lists folders
starting with `.`. The order and the hidden-folder choice last until you quit.
A path that does not exist yet turns the button into **Create folder…**, which
asks once and then creates an empty folder and adds it. **Choose in Finder…**
opens the macOS dialog instead; cancelling it brings you back to the sheet with
the path you had. The same sheet opens from **New project…** in the
**New Session** sheet. Dragging a folder from Finder into the window also adds
it. **Scan a workspace…**, in the same **+** menu, imports every Git
repository found up to three levels below a folder.

For work without a folder yet or a shared space inside a group, choose **Create project without a folder…** from the first-launch screen, the column **+** or empty-space menu, a group menu, the **New Session** project picker, or the footer of the folder picker. Sessions run in your home folder (`~`) with auto-approve turned off and Git, file, and knowledge scanning disabled. When a folder is ready, attach it later with **Link folder…** from the project header, detail tabs, or the sidebar project menu.

### Start a session

Press **New session** (⌘N) from any page. A sheet opens over the current page:

1. **Agent** — Codex, Claude Code, Antigravity, OpenCode, Grok Build, or
   **別のコマンドを使う** (Use a different command). A green mark means the tool is available on this Mac.
   For a custom command, fill in **起動コマンド（必須）** (Launch command, required).
2. **Account** — the login or API key to run under, once you have registered one
   for that agent (see [Settings](#9-settings-and-language)). The default is
   **This machine**.
   Under it, **Model** chooses the model to start. The list shows each model's
   name beside the ID passed to the CLI; typing narrows it, and an ID that is
   not listed can be typed and used as it is. **Default (leave it to the CLI)**
   is that CLI's own default model.
3. **Request (optional)** — what you want the agent to do. It is typed into the
   agent as the first message. **Insert template** adds a built-in request
   (review this diff, fix the CI error, resolve merge conflicts, add tests) or
   one of the repository's `.operon/prompts/*.md`. **Fetch from GitHub Issue…**
   lists open issues through `gh`; choosing one fills the request and the
   session name. Typing `@` offers `@diff`, `@knowledge:<title>`, and project
   files; they go in as text for the agent to read, and Operon does not expand
   them.
4. **Where to work** — **Project root**, or a worktree (shown as
   **Worktree: branch**). Create worktrees in the project's **worktree** tab.
5. **More settings (optional)** — collapsed by default. It holds the session
   name, the CLI's own permission mode, **Reasoning effort**, the
   switches that CLI accepts, and **ほかのセッションの後に開始** (Start after
   another session).

**Run multiple agents in parallel (compare in separate worktrees)** gives the
same request to two or more of Claude Code, Codex, Antigravity, OpenCode, and
Grok Build at once, each in a new worktree and branch of its own, so you can
compare what they did.

Press **<Agent> を起動 ⌘↩** (Start <Agent>, ⌘↩) to launch. **ターミナルだけ開く**
(Open a terminal only) starts a plain `tmux` shell with no agent. **Esc** or ✕
closes the sheet without launching.

Things the sheet enforces:

- Every mode, effort level, and switch comes from that CLI's own list; Operon
  invents no flags. Two switches the CLI refuses together cannot both be on.
- A switch or mode that lets the agent change files without asking is marked
  (危険, "dangerous"). The launch button stays disabled until you tick
  **理解したうえで起動する** (I understand — start anyway). This also applies to
  a custom command that contains such a flag.
- If `tmux` or the agent is missing, the sheet says so and offers a shortcut to
  **Settings → Agent**.
- Your last-used model, mode, effort, switches, and custom command are
  remembered per agent in `recent-agent-settings.json`.

### Queue sessions

Under **More settings**, **Start after another session** makes a session wait for
an earlier one. A queued session shows **今すぐ開始** (Start now) to run it
immediately. If the prerequisite fails, the queued session is marked blocked and
does not start by itself.

### Stop, retry, resume, close

The button in the corner of a session row and of the terminal header always
shows the one action that fits the state:

| State | Button |
| --- | --- |
| Running | **停止** (Stop). The record is kept. While a stop is still landing the button reads **停止中…**; pressing it again retries. |
| Queued | **今すぐ開始** (Start now) |
| Failed or lost, no saved conversation | **Retry** — runs the session again after checking and cleaning up the old terminal |
| Failed, lost, exited, or stopped, with a saved conversation | **会話 ID から再開** (Resume from conversation ID). Hover to see which model, mode, and switches carry over. |

Other actions:

- **名前を変更** (Rename): double-click a session's title, or use its `···` menu.
- **Mark unread**: in the `···` menu.
- **セッションを削除** (Delete session) — the ✕ on a row. A live terminal is
  stopped first; files and worktrees are never deleted.
- **ターミナルを閉じる** (Close terminal) removes the leftover terminal of a
  finished or failed session.
- **使っていないセッションを停止…** (Stop unused sessions…), in the command
  palette (⌘K), lists the Claude Code and Codex sessions of every project whose
  last answer is more than 24 hours old, longest unused first. All are ticked
  as it opens: untick what you want to keep and press the stop button to stop
  the rest at once and free their memory. Each conversation can be resumed from
  **History**. A session is not listed while it works or waits for you, is
  pinned, has a server running in its folder, has another session queued behind
  it, or has no conversation to resume. Operon never stops them by itself.
- Closing a session's tab (its ✕, or ⌘W) takes it off the screen; the
  agent keeps running and the session stays in the list. ⇧⌘T reopens it.
  A plain terminal that is only a shell waiting at its prompt ends with its
  tab and is kept in **History** as **Stopped** (a terminal that is running a
  command, or one also open outside Operon such as in Terminal.app, keeps
  running). A session whose tab is closed is not restored
  automatically, neither after a crash nor when Operon starts again.
- The `···` menu in the terminal header offers **Terminal.app で開く**
  (open the `tmux` session in Terminal.app, for mouse use and `tmux` commands),
  **表示中のログをすべてコピー** (copy the whole buffer without colour codes), and
  **今すぐ同期** (refresh now). It also holds **Open in external editor**,
  **Send recent error to agent**, and — where they apply —
  **Run script (.operon/run.sh)…**, **Checkpoints**, **Create PR…**, and
  **Merge worktree into main…** ([section 5](#5-git-diffs-files-and-the-editor)).

### The terminal pane

New tabs opened with **+** or ⌘T start at the registered project root. To reuse the current session folder, enable folder inheritance under **Worktree & branch sync** in Settings.

Each session tab and left-column row leads with its CLI's mark, its state a
badge on the corner holding the state's mark (a plain terminal waiting at its
prompt shows none); the **+** right after the last tab
asks what to start — a terminal or one of the agents — and
⌘T opens a plain terminal directly. ⇧⌘] and ⇧⌘[, or ⌃Tab and ⌃⇧Tab, move to the next
and previous tab. The terminal you switch to takes the keyboard, so you can type straight away. A
group can be split by dragging a tab to an edge of the workspace — up to four
groups, each at least 320 × 200 points — and a divider resizes them. Each
project keeps its own tabs and layout when you switch.

Click the pane to type into the agent; input methods such as the Japanese IME
work. Drag across terminal output to select text (double-click selects a word,
triple-click selects a line, and ⌥-drag selects a rectangular block), then copy
with ⌘C or use the right-click menu to Copy, Copy All, or Paste (live panes);
finished sessions with retained output support selection and copying the same
way. To select more than one screen, drag over a little text (or click), scroll,
and Shift-click where the selection should end, or drag past the pane's top or
bottom edge and it scrolls as it selects. A CLI that handles the mouse itself,
such as Claude Code's full-screen view or Codex, gets your clicks and drags and
does the selecting, scrolling and copying; Shift-drag selects in Operon instead.
Scrollback is up to 5,000 lines in the app (`tmux` itself keeps 50,000),
navigable with the wheel or the right-edge scrollbar, and **Latest** jumps to the
newest line. The side panel opens to the right of the
terminal (fold it with its arrow or ⌥⌘B, reopen with **Show side panel** or
⌥⌘B) and has three tabs: **Files**, **Conversation**
(your requests and the AI's last reply to each; click either to go to it in
the terminal), and **Changes**. Each tab, and the session
list's heading, has a grip (⠿): drag it to the left, right, top, or bottom edge
of the workspace to dock that panel there on its own, or right-click the grip
to choose an edge; **Change panel placement** does the same from a button.
Releasing in the middle or on the panel's own edge, or pressing Escape, cancels.
An edge the window is too small to show the panel on is outlined in amber and
refuses it; widen the window to use it.

Paths in terminal output are links: hold **⌘** or **⌥** and click to open the
file in the built-in editor at that line. Right-click one for a menu: Open in
Operon, Open in default app, Show in Finder, Copy path. Only paths that resolve
to a file inside the session's own folder are offered; a bare file name such as
`slides.pptx` counts when exactly one file in that folder has that name.
Addresses printed by a dev server open in the browser the same way. A plain
click only focuses the pane, so the agent never loses the keyboard by accident.

---

## 4. Supervision, status, and notifications

### Status

Live and actionable sessions carry one of three status groups, with a hover that gives the detail:

| Label | Meaning |
| --- | --- |
| **Needs you** | Waiting for an answer, exited abnormally without an automatic restore, or stopped because a prerequisite failed |
| **Running** | Starting, working, stopping, or queued, or a terminal in which a command runs |
| **Idle** | Finished its turn; ready for your next request |

Among idle sessions, a Claude Code or Codex session that has started but not yet
received its first request reads **Not started**, and its status mark shows a
centred dot instead of the pause bars. Sending the first request ends it, and a
`/clear` that starts a new conversation brings it back. A resumed conversation
stays **Idle**. Grok Build does the same. Some versions of Codex do not say that
they have started until the first request, and read **Idle** until then.

A terminal without an agent goes by what it has in front: **Idle** while the
shell waits at its prompt, **Running** while a command runs. Start a CLI in it and
it shows that agent's state; leave the CLI and it goes back. A CLI asked for one
answer, such as `claude -p`, counts as a command. The end of a command sends no
notification. When a session's tmux window is split, or has another one beside it,
the state is that of the pane the agent is in.

Completed or cancelled sessions show **Exited normally** or **Stopped** on their own records in **History** (or on a pinned/reopened tab). When an unpinned session exits cleanly or is stopped, its workspace tab closes automatically and the record remains in **History**; if a running session crashes or its terminal disappears unexpectedly, Operon restores it in the same tab from its saved conversation ID or shell (retrying after 15, 30, 60, 120, and 240 seconds if it keeps crashing, then stopping with a notice). Only a session whose tab is open is restored.

Quitting and reopening Operon puts every project's session tabs, splits, and front
tab back; file tabs are not reopened. A session that was running at the time and
whose terminal is gone — the Mac restarted, or the `tmux` server ended — is
restored the same way: a CLI reopens its saved conversation, a terminal opens a
shell in its folder. A CLI with no conversation left to reopen starts a new one in the
same tab, with its launch options and without sending your first request again. If
Operon cannot tell which saved conversation was the session's, the session stays
stopped with **Retry**. When an interactive CLI exits normally, its pane continues as a login
shell with the earlier output kept above the prompt. A terminal in which you type
`claude`, `codex`, or `agy` becomes a session of that CLI once its hook reports.

The **Session** page lists each project's live sessions in the order you act on
them: waiting on you first, then running, then idle.

The session sidebar's header has three toggle chips — **Needs you**, **Running**,
**Idle** — each with a live count, and a segment below them that
narrows by CLI (Codex, Claude Code, Antigravity, OpenCode, Grok, others). Turn some on to show
only those sessions; the column says how many it shows, and **Clear** turns the
filter off. The same three chips filter the list in **History** (alongside **All**), where **Clear the
filter** does the same. The filter is not remembered after a restart.

Arrange the column by hand: drag a project by its name, or a session's row within
its project. Right-click a row or a tab and choose **Pin** to keep it first; a
pinned session cannot be closed until you **Unpin** it. **Create group**, in the
column's **+** menu, adds a project group; drag projects into it, or use **Move to
group** in a project's menu. Deleting a group leaves its projects in the list.

Sessions that need you are pinned under **要対応** (Needs you) at the top of the
list, longest wait first, each with how long it has waited and — when its agent
has finished a turn — what the agent last said, or 許可または回答を待っています
(waiting for a permission or an answer). Click one, or press ⌘J, to open it with
the keyboard already in its terminal; the toolbar's **要対応 N** button does the
same while any session waits. Once answered, it returns to its project group.
The Dock icon carries the number of waiting sessions as a badge, so it is in
view while another application is in front; the badge goes when nobody waits.

A waiting row whose terminal is running also has a one-line reply field. Type
there and press Enter: the words, then Enter, are typed into that session's
terminal, and the screen stays where it was — 「はい」 answers a question, 「2」
picks a prompt's second option. Open the session instead when the question
needs reading. A reply left half typed is dropped when the session stops
waiting.

To tell idle agents of the current project the same thing, open the command
palette (⌘K) and choose アイドル中のエージェントへ送信…. The sheet lists the
sessions that can be chosen — those whose terminal is running and whose agent
has finished its turn or has not started yet — each with a checkbox, and none is ticked when it opens:
an agent that has only just started also counts as idle, and a line meant for
others would become its first instruction. Tick the ones to tell, or すべて選択
for all of them; one line, then Enter, is typed into each ticked session. A
session that becomes idle while the sheet is open appears unticked. Agents that
are working or waiting on a prompt are left alone, even when ticked.

A session whose agent is working says for how long once a minute has passed:
実行中 · 12分 in the heading of its open pane and on its row in the per-project
session list, and the same time when you hover its state on a tab or in the
project column. The time is the current turn's — it starts again when the agent
stops and works again — and it is not kept across a restart.

On **Home**, a banner counts the sessions waiting for you (waiting for an answer,
blocked, or finished unread) and opens the list already narrowed to them. A turn
that finishes while you are looking at another session leaves that session
marked until you open it; use **Mark unread** to mark one again. These marks do
not survive a restart.

### Where the status comes from

- **Hooks (recommended).** In **Settings → Agent**, **Detect state from the agent
  CLIs' hooks** registers a small managed entry in each CLI's own settings file —
  `~/.claude/settings.json`, `~/.codex/hooks.json` (and its trust entry in
  `~/.codex/config.toml`), `~/.gemini/config/hooks.json` for Antigravity, and
  `~/.grok/hooks/operon-status.json` for Grok Build — plus in every account folder
  you registered. OpenCode has no hook; its state is read from the screen. The CLI then reports working,
  waiting, and finished itself. Your existing entries are preserved, and turning
  the switch off removes exactly what Operon added. Each tool row shows
  **Hook installed**, **Hook not installed**, or **Hook failed**; hover for the
  reason.
- **Screen reading.** Without hooks, or when a hook report is older than 30
  minutes, Operon reads what each CLI draws around its input box — the row of the
  running turn above it, the key hints below it, a question in its place — to tell
  a working agent from one blocked on a question. Typing to an agent while it works
  does not change its state. Claude Code holds a question back while there is a draft
  in its input box: the session reads **Needs you** all the same, and the question
  appears once you send or clear the draft. With hooks on, a screen that keeps
  saying something else still corrects them, because a CLI does not report
  everything: an interrupted turn, for one, or a permission you have answered.

**Auto-approve the folder-trust prompt on first launch** (same section) answers
only the CLI's "do you trust this folder" question; it approves nothing else.

### Notifications

**Settings → Notifications → Notify when a turn finishes, input is needed, or a session exits**
shows a macOS notification when an agent finishes a turn, stops on a prompt, or
exits. macOS asks for permission the first time you turn it on. Clicking a
notification opens that session's terminal. If none appear, choose **Open macOS
notification settings** in the same place and allow them for Operon. A
notification that something else sent, such as a hook of your CLI, does not open
the session when clicked.

### Other indicators

- A session header shows what its own folder is listening on, for example
  `:5173 vite`, or **{n} ports active** when there are several. Each listening
  process belongs to the deepest folder containing its working directory: a
  session's worktree, any git worktree of the project, or the project root.
  When only other places in the project are listening, the header says
  **{n} ports active in this project** in a muted colour. Click it for a menu
  with **This working folder** and **Elsewhere in this project**; each row
  opens or copies its URL or stops the server. Stopping asks first
  (**Stop port**, showing the process, PID, and folder), checks that the same
  process still owns the port, sends SIGTERM, and says whether it stopped.
  Ports are read with `lsof` every 30 seconds.
- Under each server, and again before you stop it, the menu shows which session
  started it, when, its command line, and whether its parent process has exited.
  The session comes from the `OPERON_SESSION` variable the server inherited; no
  other environment value is kept. A server that did not inherit it (one started
  outside Operon, or an MCP server an agent launched) reads **Started by unknown**.
  One whose session has stopped or been removed is marked **Left running?**.
- Secrets in that command line are masked by pattern: `NAME=value` and
  `--flag value` where the name holds KEY, TOKEN, SECRET, PASSWORD, AUTH,
  CREDENTIAL, or COOKIE, `Bearer` and `Basic` values, credentials in URLs, and
  common token prefixes. This is not a guarantee: `-pSECRET`, `-p secret`, and
  quoted values with spaces are shown as they are.
- The toolbar shows the remaining quota of each account as a small chip with
  its vendor icon and semantic icons for windows, resets, tokens, cache, cost,
  and plan. When room allows, it shows both the 5-hour and 7-day windows
  (including the weekly reset's local weekday and clock time) or, for
  single-window and Codex Business accounts, local token totals beside the
  window or plan. In a narrower window chips step down cleanly before any that
  do not fit become **+N**, and clicking a chip opens the detail popover with
  every bucket and local token breakdown. A chip turns amber at 20% left and
  red at 10%. Operon makes no external request for it: it passively reads what
  Claude Code and Antigravity pass through their status line and what Codex
  writes into local rollout logs. OpenCode and Grok Build report nothing and
  show **—**.
- For Claude Code and Codex sessions, a runtime meter shows context use, the
  prompt-cache hit rate, and an estimated API cost. **Home** compares the last
  seven days.

### Agents that direct agents

An agent running in one of Operon's sessions can look at and steer the other
sessions of its project. Every managed session has Operon's executable in
`$OPERON_EXECUTABLE`; outside one, use
`/Applications/Operon.app/Contents/MacOS/Operon`.

```sh
"$OPERON_EXECUTABLE" agents list [--json]
"$OPERON_EXECUTABLE" agents read <ID> [--lines N]       # 1–200, default 40
"$OPERON_EXECUTABLE" agents send <ID> <text>
"$OPERON_EXECUTABLE" agents wait <ID> [--until idle|waiting|either] [--timeout S]   # 1–3600, default 600
```

- `ID` is the 8-character id `list` prints; any prefix of at least 4 that
  names one session works.
- Only the caller's own project is visible: the project of the session named
  in `$OPERON_SESSION`, else the registered project folder nearest above the
  current directory.
- `send` types one line and Enter only into an agent that has finished its
  turn (`idle`) or has not been given its first request yet (`not-started`). The screen is captured again just before typing, and a running
  turn, a prompt, or a menu over the input box stops the send. So does a terminal
  that waits at the shell's prompt (`at-prompt`). Line breaks and control
  characters are refused, and a session cannot send to itself.
- `wait` returns as soon as the state is the one asked for. A state the
  session was already in counts once it has been left — so `send` then `wait`
  waits for the turn the send started — or after it has held for 9 seconds.
- These limits are guardrails, not a security boundary: a command names its
  own session and folder. Allowing an agent to run `agents send` lets it
  prompt the other agents of the project, with their permissions.
- Exit codes: `0` done, `1` tmux failed, `2` no such session / not a project /
  ended / no agent in it (`at-prompt`), `3` Operon is not running, `4` wait timed out, `5` the target is busy,
  waiting for an answer, or showing something over its input box, `64` usage.
- The states are the ones the window shows, written to `agents.json` beside
  the local index on a change and every 15 seconds while Operon runs, and
  removed when it quits. A file older than 60 seconds counts as Operon not
  running.

---

## 5. Git, diffs, files, and the editor

Click a project's name in the **Session** page's left column to open its detail, and use its tabs.

### Changes

The **Changes** tab has three views, **Changed files**, **Diff**, and
**Commit history**.

- **Changed files** lists changed files on the left and the selected file's diff
  on the right. Tick the files that belong in the next
  commit; tracked modifications start ticked and untracked files start unticked.
  Write a message or press **Have the AI write it** (a local agent CLI drafts it
  from the staged patch into the field — it never commits by itself), then
  **Commit N files**. The `push` row shows how the branch compares with its
  upstream; push refuses when the remote has moved on. Operon has no force push.
  Committing re-stages exactly the ticked files; if a hunk-level selection made
  with `git add -p` is in the index, it refuses rather than flatten it.
- **Diff** draws each file folded, numbered on both sides, with the changed words
  marked inside a modified line. Every hunk header carries **Stage** and
  **Discard**, which act on that hunk of the project's checkout and nothing else
  in the file. **Discard does not ask first.** **AI review** asks a local agent
  CLI to review the diff (45-second limit); **Copy** copies the result.
- **Commit history** shows recent commits.

**Create PR…**, beside push (and in a worktree session's terminal menu), opens
a title, a description, and a draft switch, then runs `gh pr create`. **Draft
with AI** pre-fills the description from the start of the diff. The branch must
already be pushed; Operon never pushes behind your back.

### Checkpoints

In a worktree session with the status hooks on, every request you send records a
snapshot of the worktree under `refs/operon/checkpoints/`, without touching the
index. **Create manual checkpoint** in the terminal menu's **Checkpoints** takes
one by hand. The same menu lists the latest five: copy the diff since one, or
**Roll back to checkpoint**. A rollback restores the tracked files at once and
leaves files created since then in place.

### Notes on a diff

In **Diff**, click a line that exists after the change and write a note under
it (**この行について書く**, "Write about this line"; **保存**, Save). Notes are saved on
disk and survive a restart. The footer counts them (unresolved, sent, resolved)
and offers **Send them all to the session** (one message naming every file and
line, sent to the agent running in the project — refused while that agent is
mid-turn), **Copy Markdown**, **Clear resolved**, and **Clear all**. A note whose
line has since changed says **行が変わっています** (the line has changed) instead of
silently moving.

### Worktrees

The **worktree** tab creates a worktree from a new branch name. It starts from the
project's mainline (`origin/HEAD`, else `origin/main`, `origin/master`, `main`,
`master`) and says which one it used. If the name is taken, the next free
number is used (`name-2`, `name-3`, …). Each worktree offers **この場所で新規セッション**
(New session here) and **削除…** (Delete…); only clean, inactive worktrees are
removed, after a confirmation, and the branch is kept.

**Merge into main…** on a worktree (or **Merge worktree into main…** in a
session's terminal menu) merges its branch into the mainline locally with
`git merge --no-ff`. It refuses while either tree has uncommitted changes, while
a session is running or queued in that worktree or the main checkout, or when the
branch has nothing to merge. A conflict rolls the merge back and names the files.
Afterwards the worktree and the merged branch are removed (`git branch -d`)
unless you untick that.

If the repository contains `.operon/setup.sh`, Operon shows its first lines after
creating a worktree and asks **Run this repository's setup?** **Run** starts it
in a session of its own, which you can watch and stop. **Do not ask again until
the contents change** remembers your approval for that exact script; editing it
asks again.

A repository that checks in `.operon/run.sh` (a dev server or a build) gets
**Run script (.operon/run.sh)…** in the terminal menu. Each run shows the script
and asks (**Review run script**); the file is read again on approval and must
still match what you saw. The approved copy runs in a terminal of its own, and
**Stop the run script** in the same menu stops it.

### Pull requests

The **PR** tab lists open GitHub pull requests with review and CI-check summaries.
It needs the GitHub CLI (`gh`) installed and signed in.

### Files and the editor

The **Files** tab has a folding project tree with a Git badge on every changed
file, editor tabs, line numbers, and syntax highlighting. **⌘S** saves. Markdown
renders as Markdown. Files up to 128 KiB can be edited; larger ones up to 8 MiB
open read-only in a viewer that draws only the visible lines, and larger files
are not opened. Images up to 10 MiB preview. The tree skips `.git`,
`node_modules`, `target`, and `.next`.

Operon never silently overwrites an agent's work: saving a file that changed on
disk after you opened it is refused. The open file is compared with the disk
every two seconds; with no unsaved edits it reloads and says so, and with unsaved
edits a bar offers the reload or the diff. The **Agent settings** tab lists the
project's skills and instruction files.

A changed file can be compared inside the editor. **Side by side** puts the older
text on the left, **Unified** shows one column, and the choice is remembered. F7
and ⇧F7 step through the changes. The menu after **Compare:** picks any of the
newest 200 commits that touched the file. **Annotate** shows each line's commit,
author, and date; click one for **Show this commit's changes** or a comparison
with the working copy. It reads at most 4 MiB of blame output.

From the editor:

- **Open in external editor** opens the file, a worktree, or the project folder
  in VS Code, Cursor, Zed, Windsurf, Antigravity, Void, or Finder, picked from a
  menu.
- **Send to agent** sends an excerpt of the open file to the newest agent running
  in the project, or puts it in a new session's request when none is.
- **Send recent error to agent**, in a terminal's menu, finds the last error or
  stack trace in that pane's recent output and types it into the same pane.
- ⌘K also lists the selected project's files and the symbols (`fn`, `struct`,
  `enum`, `trait`, `interface`, `class`, `type`) of files open in the editor,
  and opens them at that line.

---

## 6. Cross-CLI handoff

A conversation from Claude Code, Codex CLI, or Antigravity can be handed off to
any built-in agent, including OpenCode and Grok Build — or to the same CLI again,
which starts a second conversation there without disturbing the original. OpenCode
and Grok Build can receive a handoff but not be the source of one. Operon reads the transcript files the
CLIs already saved and builds a compact **Handoff bundle** from them by rule.
**No model runs and no tokens are spent** building it, and the destination CLI's
own store is never modified; the destination starts a fresh session of its own
with the bundle as its first message.

The bundle holds the first request, up to 8 recent User / Assistant turns (each
at most 1,200 characters), and the last 3 tool results — a test run, a build log
— each shortened by rule to at most 1,000 characters, with errors and failures
kept. The whole bundle stays under 6,000 bytes. A tool result is never presented
as something the user or the assistant said, and reasoning is never carried.

**From a session**: open the session's `···` menu in the list and choose
**Hand off to <Agent>**. When a model or reasoning effort is set for that
destination, the entry names it.

**From a past conversation**: on **Session**, press **History**, expand **CLI
sessions (find and restore past conversations)**, pick the project, and press
**ローカル CLI セッションを検出** (Detect local CLI sessions). Each card shows the
conversation's ID, branch, and last request. Then either:

- **元の CLI で再開** (Resume in the original CLI), or
- choose **復元先** (destination) — the same CLI is listed as
  **<Agent>（同じ CLI に複製）** (copy into the same CLI) — optionally pick a
  model and reasoning effort for it (remembered per CLI), write
  **Handoff note (optional)**, and press **Hand off with bundle**.

A handoff shows a window with the source, the destination, and elapsed time; you
can send it to the background. The same **History** page also has **ローカル履歴**
(local history) — a full-text search of recent Codex and Claude transcripts.

### The shared-session archive

Each handoff keeps the original transcript verbatim in
`shared-sessions/<id>/source.jsonl`, with `handoff-bundle.md` (what the
destination received) and `manifest.json` beside it. Handing the same unchanged
conversation off again reuses that snapshot and its note; one that has moved on
is snapshotted afresh. An archive no handoff has used for seven days is deleted
at the next startup or handoff; archives from the earlier full-history restore
are left alone. Folders are created with mode `0700` and snapshots `0600`, so
only your account can read them. They may contain sensitive prompts, tool
output, and source code.

---

## 7. Knowledge

Knowledge turns your conversations with Claude Code, Codex, and Antigravity in a
project into short notes on decisions, causes and fixes, procedures, and
cautions, and makes whole conversations searchable. Notes nobody uses fade and
disappear; notes that are referenced or keep coming up stay.

**Turn it on** per project: open the project's **Knowledge** tab and press
**Collect knowledge in this project**. The first time, it needs the
EmbeddingGemma 2 model — **Download the model and start (310MB)** fetches it
once from a pinned Hugging Face revision and checks its SHA-256. The model runs
on this Mac's GPU; **Settings → Data and recovery → Semantic search
(EmbeddingGemma 2)** downloads or removes it. **Stop collecting (keep
knowledge)** pauses a project without deleting anything.

**How notes are made**: exchanges are ranked locally first. Only the few worth
keeping are sent to an available CLI (Claude Code, Codex, or Antigravity) for a
read-only, one-off summary — at most 30 calls a day, run outside the project's
folder.

**The tab**: switch between **List** and **Map** (notes grouped by meaning on a
2D map). **Sort:** and **Kind:** narrow the list; each note shows whether it is
**Verified** or **Unconfirmed**, and **Pin** keeps one from fading. An unconfirmed
note becomes verified when a later conversation confirms it. When a conversation
shows that a note is wrong or out of date, the note is rewritten in place, keeping
its sources; pinned notes are never rewritten. On the map, a larger point is
referenced more often and a stronger one is fresher.

**What agents see**: when a Claude Code or Codex session starts, that CLI is
given the titles of up to 10 notes — pinned, verified, and recently used ones
first, including titles made from conversations with other CLIs — and how to
search the knowledge. The search is Operon's own executable run from inside the
project's folder; it opens no window and works while the app is open:

```sh
Operon knowledge search "query" [--limit N] [--json]
```

Knowledge is stored in Operon's data folder on this Mac
(`knowledge/<project id>.sqlite3`), never in the repository.

---

## 8. Keyboard shortcuts

| Keys | Action | Notes |
| --- | --- | --- |
| ⌘K | **Search & actions** | Arrow keys move, Enter opens. Finds sessions by title, request, agent, branch, project, or what the agent last said; projects by name or path; the selected project's files and the symbols of files open in the editor. Among equal matches a waiting session comes first |
| ⌘N | **New session** | |
| ⌘J | Next session that needs you | Longest wait first; the keyboard goes to its terminal. The toolbar's **要対応 N** (Needs you N) does the same |
| ⌥⌘B | Show or hide the side panel | |
| ⌘1 / ⌘2 / ⌘3 | **Home** / **Open project** / **Session** | ⌘2 opens the chosen project's detail in the middle of the Session page |
| ⌘, | **Settings** | |
| ⌘O | Choose a project folder | |
| ⌘F | Find in the terminal | Enter = next, ⇧Enter = previous, Esc closes. Nothing typed reaches the agent |
| ⌘↩ | Start the session | In the new-session sheet |
| Esc | Close the new-session sheet | |
| ⌘S | Save the open file | In **Files** |
| ⌘T | Open an empty terminal | In the focused pane; the tab strip's **+** → Terminal without the menu. From any page |
| ⌘W | Close the active tab | A session's agent keeps running; a plain terminal that is only waiting at its prompt ends |
| ⇧⌘T | Reopen closed tab | Newest first; a removed session's tab is skipped |
| ⇧⌘] / ⇧⌘[ | Next / previous tab | Wraps round within the focused pane |
| ⌃Tab / ⌃⇧Tab | Next / previous tab | |
| ⌘ + click / ⌥ + click | Open a path or URL in terminal output | Paths in the editor, URLs in the browser; right-click a path for more |

⌘↩, Esc, ⌘S, ⌃Tab, ⌃⇧Tab, and the clicks are fixed; the others can be changed.
To change a shortcut, open **Settings → Key bindings** and press
**Open the keymap file**. The first time, Operon writes `keybindings.json` from
the current keys and reveals it; it never overwrites an existing file. The format:

```json
{
  "version": 1,
  "keybindings": {
    "palette.open": "Mod+K",
    "terminal.find": "Mod+Shift+F",
    "page.settings": null
  }
}
```

`Mod` means ⌘; other modifiers are `Shift`, `Alt`, and `Ctrl`. `null` removes the
key. The actions are `palette.open`, `session.new`, `attention.next`,
`page.home`, `page.projects`, `page.sessions`, `page.settings`, `project.add`,
`terminal.find`, and `panel.toggle`. A file that
gives one chord to two actions, or names an unknown action, is refused whole and
Operon starts with the defaults and tells you why.

---

## 9. Settings and language

**Settings** (⌘,) has six sections:

| Section | What it holds |
| --- | --- |
| **Appearance** | **Theme** (Dark by default, Light, and High Contrast (Dark) — applied immediately, including open terminals), **Terminal and code font** (four Sarasa faces), and **Language** |
| **Agent** | Tool status, the hook switch, folder-trust auto-approval, and **Agent accounts** |
| **Notifications** | The notification switch |
| **Data and recovery** | The data folder path, **データフォルダを表示** (show it in Finder), **tmux をスキャン** (scan `tmux`) to adopt sessions the index lost, and **Semantic search (EmbeddingGemma 2)** to download or remove the knowledge model |
| **Key bindings** | Every shortcut and its current key |
| **Remote access** | The remote switch, relay URL, permission mode, device pairing, and audit log |

**Language**: choose English, 日本語, or 한국어. The change applies on the next
frame and is saved. On first launch Operon picks your system language
(`LC_ALL`, `LC_MESSAGES`, `LANG`, then macOS's language list), falling back to
Japanese.

**Agent accounts**: an account is a second login or an API key for one CLI. Pick
the agent, name the account (for example "Work"), and choose its kind:

- **Plan** — a login kept in a folder of its own, for Claude Code, Codex, Grok
  Build, and OpenCode. **Create & log in** makes the folder and opens the CLI's
  login; **Pick a folder and add it** registers one you already have. Operon points
  the CLI at the folder, never reads the login inside it, and installs the managed
  hooks there too.
- **API** — a key for any of the five agents, kept in the macOS Keychain or read
  from an environment variable you name. Operon never writes it to its own files.
  Antigravity supports only this kind.

The account then appears under **Account** when you start a session. **Project &
group account bindings** assigns one to a project or a group, and **Pin** beside it
blocks launches with any other account.

**Remote access**: off until you tick **Enable remote access from mobile**. It lets
the [iPhone app](../ios/README.md) or the mobile web app reach your sessions through
a relay you deploy yourself ([relay guide](../relay/README.md)).

1. Enter the **Relay URL** and save. A relay that has an owner login also needs the
   **Deploy token (optional)**.
2. Choose the **Permission mode**: **Read-only**, **Chat & approve**, or **Full control**.
3. Press **Show pairing QR** and scan it with the phone. The code works once and
   expires after 300 seconds.

In the iPhone and iPad app, tap the arrow beside a group or project to expand it,
or tap its name to open its details. Use the status counts and CLI icons together
to narrow the list. Clearing the filters restores the rows you had expanded.
Tap a tab to switch within the project or use the session switcher to search
across projects. When the tabs are hidden, tap the session name at the top.
Tap ⌘ to show or hide shortcuts and arrow keys. The Mac keeps its own
filters and expanded rows.
With full control, swipe left on a row to archive it. This also closes the
tab on the Mac. If the tab is pinned, unpin it on the Mac first.
To rename or stop a session, tap the tab you are on, or touch and hold another tab
or a row in the list. The **…** menu has the same actions. Renaming needs a Mac app
that has this feature too.

**Kill switch** disconnects every device at once, and **Revoke** removes one. The
**Remote audit log** lists what was done remotely. **Automatically redact secrets
before sending** is on by default and masks API keys and tokens that match known
patterns.

---

## 10. Data locations and privacy

Everything is local. Operon has no telemetry, no accounts, and no cloud service.
Agents run as separate tools and may send project content to their own provider;
check each agent's permission and sandbox mode before launching.

Operon's data lives in `~/Library/Application Support/com.local.operon/`
(**Settings → Data and recovery** shows the exact path and opens it in Finder):

| Item | Purpose |
| --- | --- |
| `store-v2.json` | Projects, sessions, and preferences (schema-versioned; written atomically) |
| `store-v2.json.pending-cancellations.json` | Durable record of stops in progress |
| `recent-agent-settings.json` | Remembered launch options |
| `session-order.json` | The order you dragged projects and sessions into |
| `workspace-layout.json` | Each project's open session tabs, splits, and front tab |
| `agent-accounts.json` | Registered accounts and their folders (never an API key) |
| `keybindings.json` | Your shortcuts, if you created it |
| `diff-comments.json` | Notes written on diffs |
| `setup-trust.json` | Approved `.operon/setup.sh` digests |
| `approved-scripts/` | The exact bytes of each approved `.operon/setup.sh` or `.operon/run.sh`, by digest: what runs is this copy, with `$0` still the script's path in the repository. `${BASH_SOURCE[0]}` names the copy, so a script that finds its folder from it, or runs only when `${BASH_SOURCE[0]}` equals `$0`, should use `$0` or the worktree, which is the current directory. A script that runs `bash "$0"` again runs the repository's file as it is then, not the approved copy |
| `agent-hooks/` | Managed hook scripts, endpoint file, and the local `hook.sock` socket (mode `0700`) |
| `shared-sessions/` | The handoff archive ([section 6](#6-cross-cli-handoff)) |
| `knowledge/` | One knowledge database per project ([section 7](#7-knowledge)) |
| `models/embeddinggemma-2-Q8_0.gguf` | The knowledge model, once downloaded |
| `.operon-instance.lock` | Single-instance lock |

Operon also reads (never uploads) the agents' own transcript folders such as
`~/.claude/projects` and `~/.codex` to find and restore conversations. Builds
from before the rename to Operon kept data in a `xirp-copy` folder; it is
imported on first launch.

---

## 11. Troubleshooting

**"`tmux` is required"** — Install it with `brew install tmux`, then press
**Recheck tools** in **Settings → Agent**.

**Agent not found / "選んだ AI が見つかりません"** — The CLI must be on the `PATH`
your login shell sets up; check that `command -v <cli>` finds it in a new
terminal. After installing a CLI into a folder your profile newly adds, press
**Recheck tools** in **Settings → Agent** to reload the login shell's `PATH`
without restarting Operon. If a notice says the shell's `PATH` could
not be read, your profile took longer than 5 seconds or failed: Operon then
searches only the standard places. A profile can skip slow lines while
`OPERON_RESOLVING_ENVIRONMENT` is set, or you can write the CLI's full path in
a custom launch command.

**Single-instance lock** — Only one Operon may use the data folder. A second
launch shows **Operon is already open**; close the other copy and try again. This
includes an installed build and a `cargo run` build. If you see **Operon could
not open its local data**, check the folder's permissions and free disk space.

**Status never leaves "Running" or stays "Idle"** — Check that the hook shows
**Hook installed** for that CLI. If it shows **Hook failed**, hover for the reason.
Without hooks Operon falls back to reading the screen.

**A session shows Needs you, and its hover says its terminal is gone** — Its
`tmux` session disappeared outside Operon and could not be automatically
restored (for example, several saved conversations could be its own, or it kept
crashing through every retry; Operon records this as "lost", not "failed"). Use **Retry** or **会話 ID から再開**
(Resume from conversation ID).

**Sessions exist in `tmux` but not in Operon** — **Settings → Data and
recovery → tmux をスキャン** lists them; **セッションを引き継ぐ** (Adopt the
session) re-attaches one to a registered project.

**Attach from a real terminal** — Sessions are on your default `tmux` server:
`tmux ls`, then `tmux attach -t operon-xxxxxxxx`. A `_operon_<pid>_<n>` entry is
the app's own connection to `tmux`, listed while its window is open; leave it alone.

**A keybindings file is ignored** — The notice names the problem (invalid JSON,
unknown action, duplicate chord). Fix it, or delete the file to return to the
defaults.

---

## 12. Uninstalling and removing data

1. **Turn the hook switch off first** (**Settings → Agent**). This removes the
   entries Operon added to each CLI's settings file. Also remove any account
   folders you registered if you want those entries gone.
2. Stop your sessions, then quit Operon. Sessions are plain `tmux` sessions; ones
   you leave running continue until you stop them (`tmux kill-session -t
   operon-xxxxxxxx`).
3. Delete the app: move `Operon.app` (for example from `/Applications` or this
   repository's `dist/`) to the Trash.
4. To delete Operon's data, move
   `~/Library/Application Support/com.local.operon/` to the Trash. This removes
   your project list, session records, notes, knowledge, the knowledge model,
   and the handoff archive.
   Transcripts that Claude Code, Codex, or Antigravity wrote are theirs and are
   not touched.

Removing a project or deleting a session inside Operon never deletes files,
branches, or worktrees.
