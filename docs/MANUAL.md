English | [日本語](MANUAL.ja.md) | [한국어](MANUAL.ko.md)

# Operon User Manual

Operon is a local-first macOS app for running and supervising AI coding agents
(Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok Build, or a custom
command). Each agent runs in its own detached `tmux` session, so the work keeps going if you quit the app.

This manual covers day-to-day use. For the feature overview see
[README.md](../README.md); for contributing see [CONTRIBUTING.md](../CONTRIBUTING.md).

> **About label names.** Operon's interface is available in English, 日本語, and
> 한국어. In this manual, a label shown in bold such as **New session** is what you
> will see in the English UI.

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
| CMake and Xcode Command Line Tools | Only to build from source: `brew install cmake` and `xcode-select --install` |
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

With no projects added, the middle of the **Sessions** page shows **Start by opening a project**
and a checklist, **Before starting your first session**, with two rows: `tmux`
and a coding agent (one or more of Claude Code, Codex, Antigravity, OpenCode,
Grok Build). If either is missing, **Open the setup steps** takes you to
**Settings → Agent**, where each tool is listed with its status (the header reads
`n/8 available`), a
**Recheck tools** button, and a **Setup** button that opens the vendor's
instructions.

While at least one agent CLI is there and the status hooks have not been set up, a strip
at the top of every page but **Settings** reads "Set up CLI hooks to enable live status
detection, automatic worktree tab naming, and usage readings." **Auto setup** installs
the hooks, **Details** opens **Settings → Agent**, and ✕ puts the strip away for
good (what the hooks write is under [Where the status comes from](#where-the-status-comes-from)).

Apps launched from Finder have a short `PATH`. Like VS Code, Operon asks your
login shell (`$SHELL -i -l -c`, at most 5 seconds) for its `PATH` at startup
and again when you press **Recheck tools**, so a CLI your terminal runs by name —
including ones installed through mise, nvm, asdf, volta, pnpm or bun — is found by the
same name, with no path to set. It also adds `/opt/homebrew/bin`, `/usr/local/bin`,
`~/.local/bin`, and `~/.cargo/bin`. A launch command written as a full path is run as
written.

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
  **Antigravity CLI**, **OpenCode**, **Grok Build**, or a custom command. (The
  command of Antigravity CLI is `agy`. Internally it is stored under the older id
  `gemini`; the app and these docs call it Antigravity.)

The window has a toolbar and three pages:

- **Home** (⌘1) — what is running now, what is waiting for you, recent
  sessions, and a start button per project.
- **Sessions** (⌘3) — three columns. On the left, the projects with the sessions
  that have a tab open, the status filter chips, and **History**. In the middle, tab groups holding
  session terminals and files; drag a tab to an edge to split, up to four
  groups. On the right, the side panel (**Files**, **Conversation**,
  **Changes**). **History** swaps the middle for past sessions and
  conversations. The **+** beside the left column's heading, or a right-click
  on the column's empty space or a project's name, starts a new session or
  adds, scans for, or removes a project without leaving the page. The left
  column is the list of projects: click a project's name (or press ⌘2,
  **Open project**) and the middle becomes that project's detail, with its
  tabs **Overview**, **Changes**, **Worktrees**, **PR**, **Files**, **Agent
  settings**, and **Knowledge**. **Back to terminal** or a session row returns
  to the terminals.
- **Settings** (⌘,).

The toolbar holds the **Home** and **Sessions** tabs, **New session** (⌘N),
**Search & actions** (⌘K), the Settings button, **Needs you N** while a session
waits, and — when available — the remaining quota of each account. While remote access
is on, a status button reads **Remote connected: N**, **Remote ready**, or
**Remote offline**; press it to open **Remote access** in Settings. While a device is
connected, **Disconnect all** beside it turns remote access off (in a narrow window the
status button is its mark and the count, and **Disconnect all** is not shown). In a
narrow window the buttons first drop their keys; then **Search & actions** is its icon
alone, and **Needs you N** its mark and the count. What a button leaves out is shown
when you hover it.

---

## 3. Starting and managing agent sessions

### Add a project

From the **+** of the **Sessions** page's left column choose **Add project…** (⌘O) to open the
**Choose a project folder** sheet. Type a path (`~` works) and the folders that
match are listed below. As in Finder, a click selects a row, a double-click
(⌘↓) goes into that folder, and ⌘↑ goes to the folder above; ↑↓ move the
selection, and **Open** (Enter) adds the selected folder (or, with nothing
selected, the typed one). Tab completes a name. Click the **Name** or **Date
modified** heading to sort, and again to reverse. The sidebar reaches Home,
Desktop, Documents, Downloads and the folders that hold your projects. The buttons
left of the path field are **Back** (⌘[), **Forward** (⌘]) and **Go to the parent
folder** (⌘↑), and **Show hidden folders** (⌘⇧.) lists folders
starting with `.`. The order and the hidden-folder choice are saved and survive
a restart.
A path that does not exist yet turns the button into **Create folder…**, which
asks once and then creates an empty folder and adds it. **Choose in Finder…**
opens the macOS dialog instead; cancelling it brings you back to the sheet with
the path you had. The same sheet opens from **Add project…** in the
**New session** sheet. Dragging a folder from Finder into the window also adds
it. **Scan a workspace…**, in the same **+** menu, imports every Git
repository found up to three levels below a folder.

For work without a folder yet or a shared space inside a group, choose
**Create project without a folder…** from the first-launch screen, the column **+** or
empty-space menu, a group menu, the **New session** project picker, or the footer of the
folder picker (in the project picker of **New session** and in the folder picker it
reads **Create without a folder…**). Sessions run in your home folder (`~`) with
auto-approve turned off and Git, file, and knowledge scanning disabled. When a folder is
ready, attach it later with **Link folder…** from the project header, detail tabs, or
the sidebar project menu.

### Start a session

Press **New session** (⌘N) from any page. A sheet opens over the current page:

1. **Agent** — **Terminal**, Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok
   Build, or **Use a different command**. **Terminal** is not a selection: pressing
   it opens a plain terminal at once. A green check mark means the tool is available on
   this Mac; a warning mark means it is not ready yet (hover: **Not ready (check
   Settings)**). For a custom command, fill in **Launch command (required)**.
2. **Account** — the login or API key to run under, once you have registered one
   for that agent (see [Settings](#9-settings-and-language)). The default is
   **This Mac**.
   Under it, **Model** chooses the model to start (OpenCode and a custom command
   have no such row). The list shows each model's
   name beside the ID passed to the CLI; typing narrows it, and an ID that is
   not listed can be typed and used as it is. **Default (leave it to the CLI)**
   is that CLI's own default model.
3. **Request (optional)** — what you want the agent to do. It is typed into the
   agent as the first message. **Insert template** groups your repository's
   `.operon/prompts/*.md` (sorted by name, under **Project templates**), four
   common built-in requests (review this diff, fix the CI error, resolve merge
   conflicts, add tests), and five workflow playbooks (clarify design first,
   trace root cause, implement with minimal diff, verify independently, and
   propose learned rules), with a hover preview of each template. **Fetch from GitHub Issue…**
   (shown when `gh` is installed) lists open issues; choosing one fills the request
   and the session name. Pressing **@ Insert context** or typing `@` offers `@diff`,
   `@knowledge:<title>`, and project files; they go in as text for the agent to read,
   and Operon does not expand them.
4. **Where to work** — **Project root**, or a worktree (shown as
   **Worktree: branch**). Create worktrees in the project's **Worktrees** tab.
   For a parallel run it reads **A new worktree for each agent**.
5. **More settings (optional)** — collapsed by default. It holds the session
   name, the CLI's own permission mode, **Reasoning effort**, the switches that
   CLI accepts, **Extra arguments (optional)**, **Conversation ID to resume
   (optional)** (empty starts a new conversation), and **Start after another
   session**.

In a Git project, **Run multiple agents in parallel (compare in separate
worktrees)** gives the same request to two or more of Claude Code, Codex CLI,
Antigravity CLI, OpenCode, and Grok Build at once. Ticking it starts with the
agents that are available selected. One new worktree and branch is made for each
agent, so you can compare what they did. Each agent starts with the settings last
used for it. With fewer than two ticked, only the agent chosen in the row above is
started. If the last settings of a ticked agent other than the one chosen above hold a risky
option that has not been confirmed, the launch button stays disabled: choose that
agent above and confirm it.

Press **Launch \<Agent> ⌘↩** (for a parallel run, **Launch N agents ⌘↩**) to launch.
**Open terminal only** starts a plain `tmux` shell with no agent. **Cancel**, ✕, or Esc
closes the sheet without launching. Tick **Use these settings every time** to have the
sheet open with these settings (if you choose another agent afterwards, it opens with
that one). When the sheet differs from what is pinned, a
**Pin the current settings instead** button appears.

Things the sheet enforces:

- Every mode, effort level, and switch comes from that CLI's own list; Operon
  invents no flags. Two switches the CLI refuses together cannot both be on.
- A switch or mode that lets the agent change files without asking is marked
  **Dangerous**. The launch button stays disabled until you tick
  **I understand, launch**. This also applies to a custom command that contains
  such a flag. A ticked combination is remembered and comes up already ticked;
  unticking forgets it.
- If `tmux` or the agent is missing, the sheet says so and offers a shortcut to
  **Settings → Agent**.
- Your last-used model, mode, effort, switches, extra arguments, and custom
  command are remembered per agent in `recent-agent-settings.json`.

### Queue sessions

Under **More settings**, **Start after another session** makes a session wait for
an earlier one. The earlier session is finished when its CLI **exits normally**;
the end of a turn is not enough. A queued session shows **Start now** to run it
immediately. If the prerequisite fails, is stopped or is lost, or its record is
deleted, the queued session is marked blocked and does not start by itself.

### Stop, retry, resume, close

The button in the terminal header always shows the one action that fits the
state. The session cards on **Home** and in a project's **Overview** offer the
same action (**Stop** is in the card's `···` menu), and so do the cards of the
**Grid** view in **History**. Rows in the left column have no such button. In the
**History** list (**By project**), a running session's row shows a stop button while the
pointer is on it or the row is selected, and its `···` menu (or right-click) has
**Stop**.

| State | Button |
| --- | --- |
| Running | **Stop**. The record is kept (until automatic cleanup removes it). While a stop is still landing the button reads **Stopping…**; pressing it again retries. |
| Queued | **Start now** |
| Failed or lost, no saved conversation | **Retry** — runs the session again after checking and cleaning up the old terminal |
| Failed, lost, exited, or stopped, with a saved conversation | **Resume from conversation ID**. Hover to see which model, mode, and switches carry over. |

Other actions:

- **Rename**: double-click a tab, a left-column row, or the title of a row in
  **History**; it is also in their right-click menus and in a History row's `···`
  menu.
- **Mark unread**: in the `···` menu (or right-click menu) of a row in
  **History**.
- **Worktrees**: the same menu opens the project's **Worktrees** tab.
- **Delete session** — the trash button on a row or card in **History**, the
  `···` menu of a History row, or the `···` menu of a card on **Home** or
  **Overview**. A running session is stopped and removed after you confirm
  (**Cancel** / **Delete**); a queued, exited, stopped, failed, or lost one is
  removed without asking (one that is still starting cannot be deleted yet).
  Files and worktrees are never deleted. The ✕ on a left-column row and **Close**
  in its right-click menu only close the tab.
- **Close terminal** (**Close the leftover terminal** for a failed session)
  removes the leftover terminal of a finished or failed session. It is in the
  `···` menu of a card on **Home** or **Overview**, and on a card in the **Grid**
  view.
- **Stop unused sessions…**, in the command
  palette (⌘K), lists the Claude Code and Codex sessions of every project whose
  last answer is more than 24 hours old, longest unused first. All are ticked
  as it opens: untick what you want to keep and press **Stop N** to stop
  the rest at once and free their memory. Each conversation can be resumed from
  **History**. A session is not listed while it works or waits for you, is
  pinned, has a server running in its folder, has another session queued behind
  it, or has no conversation to resume. This stop is the manual one; Operon also
  cleans up on its own, as follows.
- **Automatic cleanup** — Operon checks once a minute and stops sessions unused
  for 24 hours or more: idle agents that have a conversation to resume, were never
  given a request, or have their tab closed, and plain terminals that are only a
  shell waiting at its prompt (except one also open outside Operon). Pinned,
  unread, working and waiting sessions, sessions with a server running in their
  folder, and sessions another one is queued behind are not stopped. A stopped
  conversation can be resumed from **History**. It also removes the record of a
  session that has been exited, stopped, failed or lost for 7 days (pinned or
  selected ones, and ones another session is queued behind, are kept; files,
  worktrees and the CLI's own conversation history are never deleted). Change the
  times or turn either off under **Settings → Data and recovery**, **Automatic
  session cleanup**: **Auto-stop unused sessions** offers Off, 1, 6, 12 or 24
  hours, 3 or 7 days; **Auto-remove ended session records** offers Off, 1, 3, 7,
  14 or 30 days.
- Closing a session's tab (✕ on the tab or on its left-column row, or ⌘W) takes it
  off the screen and out of the left column. The agent keeps running and the
  session stays in **History** (automatic cleanup stops it if it stays unused). A
  pinned session cannot be closed. ⇧⌘T reopens a closed tab.
  A plain terminal that is only a shell waiting at its prompt ends with its
  tab and is kept in **History** as **Stopped** (a terminal that is running a
  command, or one also open outside Operon such as in Terminal.app, keeps
  running). A session whose tab is closed is not restored
  automatically, neither after a crash nor when Operon starts again.
- The `···` menu in the terminal header offers **Open in Terminal.app (for mouse
  and tmux controls)**, **Copy all visible log** (copies the whole buffer without
  colour codes), and **Sync now** (refreshes the screen). It also holds **Send
  recent error to agent**, and — where they apply — the list of editors under
  **Open in external editor**, **Merge worktree into mainline…** (when the session
  runs in a worktree with a branch, not in the project root;
  [section 5](#5-git-diffs-files-and-the-editor)), **Create PR…** (when the folder has a
  branch and `gh` is installed), **Run script (.operon/run.sh)…**
  (**Stop the run script** while it runs), and **Checkpoints**.

### The terminal pane

New tabs opened with **+** or ⌘T start at the registered project root. To reuse the current session folder, enable folder inheritance under **Worktree & branch sync** in Settings.

Each session tab and left-column row leads with its CLI's mark, with its state as
a small badge on the mark's corner (a plain terminal waiting at its prompt shows
none). The **+** right after the last tab asks what to start — a terminal or one of the agents — and
⌘T opens a plain terminal directly. In the **+** menu, the row of an agent that takes a
model also shows the model used last (**Default** if there is none): press the name to
start with it, or press the model to choose another and start. ⇧⌘] and ⇧⌘[, or ⌃Tab and
⌃⇧Tab, move to the next and previous tab. The terminal you switch to takes the keyboard,
so you can type straight away. A group can be split by dragging a tab to an edge of the
workspace — up to four groups, each at least 320 × 200 points — and a divider resizes
them. When there is not enough room, the columns on both sides narrow first. Each
project keeps its own tabs and layout when you switch. In a split, drag a pane header's
grip to move it, or press ✕ (**Remove from view**) to take it off the screen. Above the
header, **group › project › session** shows where you are; click a step to open it in
the left column.

Click the pane to type into the agent; input methods such as the Japanese IME
work. Drag across terminal output to select text (double-click selects a word,
triple-click selects a line, and ⌥-drag selects a rectangular block), then copy
with ⌘C or use the right-click menu to **Copy**, **Copy all visible log**, or
**Paste** (live panes);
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
⌥⌘B) and has three tabs: **Files**, **Conversation**, and **Changes**. **Files**
and **Changes** show the session's own folder: for a session in a worktree, that
worktree's files and uncommitted changes, re-read every 2 seconds while
**Changes** is on screen, and every 10 seconds for the count on its tab otherwise.
**Conversation** lists by turn the requests you have sent and the AI's last reply to
each (the requests alone for OpenCode and Grok Build): the turn still open carries the
session's state, finished ones read **Done**, and clicking a request or a reply jumps the
terminal to it. The session list stays on the left. Each tab has a grip (⠿): drag it to the left,
right, top, or bottom edge of the workspace to dock that panel there on its own, or
right-click the tab to choose an edge; the **Change panel placement** button moves the
tabs on one edge together. Releasing in the middle or on the panel's own edge, or
pressing Escape, cancels. An edge the window is too small to show the panel on is
outlined in amber and refuses it; widen the window to use it.

Paths in terminal output are links. Hold **⌘** or **⌥** and click one to open
the file in the built-in editor at that line, or click or right-click it for a
menu that fits the file type: **Open in Operon**, **Open in default app**,
**Show in Finder**, and **Copy path** for a code or text file, with **Open in
browser** for a web page, **Preview in Operon** for Markdown and images, and a
player for video and audio. Only a path to a file that exists is a link; a bare
file name such as `slides.pptx` counts when exactly one file in the session's
folder has that name. An absolute or `~` path may lead outside the project,
except into Desktop, Documents, Downloads, or `/Volumes`; its menu then leaves
out what would open the file inside Operon, and ⌘-click only says that the file
is outside the project. URLs printed in output (including dev server addresses)
are links too: a plain click or right-click opens their action menu (**Open in
Operon Browser**, **Open in default browser**, **Copy URL**), and ⌘- or ⌥-click
opens them directly in the default browser. A plain click anywhere else only
focuses the pane.

---

## 4. Supervision, status, and notifications

### Status

Live and actionable sessions carry one of three status groups, with a hover that gives the detail:

| Label | Meaning |
| --- | --- |
| **Needs you** | Waiting for an answer, exited abnormally without an automatic restore, stopped because a prerequisite failed, or said something you have not seen yet (unread) |
| **Running** | Starting, working, stopping, or queued, or a terminal in which a command runs |
| **Idle** | Finished its turn; ready for your next request |

**Needs you** lies over the other two: an unread session whose agent is idle or
still working is counted and listed under **Needs you** and under its own group
as well.

Among idle sessions, a Claude Code, Codex or OpenCode session that has started but not yet
received its first request reads **Not started**, and its status mark shows a
centred dot instead of the pause bars. Sending the first request ends it, and a
`/clear` (`/new` in OpenCode) that starts a new conversation brings it back. A resumed conversation
stays **Idle**. Grok Build does the same. Some versions of Codex do not say that
they have started until the first request, and read **Idle** until then.

A terminal without an agent goes by what it has in front: **Idle** while the
shell waits at its prompt, **Running** while a command runs. Start a CLI in it and
it shows that agent's state; leave the CLI and it goes back. A CLI asked for one
answer, such as `claude -p`, or run for something other than a conversation, such as
`claude mcp list` or `codex login`, counts as a command. The end of a command sends no
notification. When a session's tmux window is split, or has another one beside it,
the state is that of the pane the agent is in, and what you send to the agent goes to
that pane. Once that pane has ended, the state is that of what is left.

Completed or cancelled sessions show **Exited normally** or **Stopped** on their own
records in **History** (or on a pinned/reopened tab). When an interactive CLI or
terminal exits cleanly, its tab becomes a login shell. When an unpinned session is
stopped, its workspace tab closes and the record remains in **History** (a run script,
or a session that another queued session waits for, also closes on a clean exit). If a
running session crashes or its terminal disappears unexpectedly, Operon restores it in
the same tab from its saved conversation ID or shell (retrying after 15, 30, 60, 120,
and 240 seconds if it keeps crashing, then stopping with a notice and leaving it under
**Needs you**). Only a session whose tab is open is restored.

Quitting and reopening Operon puts every project's session tabs, splits, and front
tab back; file tabs are not reopened. A session that was running at the time and
whose terminal is gone — the Mac restarted, or the `tmux` server ended — is
restored the same way: a CLI reopens its saved conversation, a terminal opens a
shell in its folder. A CLI with no conversation left to reopen starts a new one
in the same tab, with its launch options and without sending your first request again.
If Operon cannot tell which saved conversation was the session's, the session stays
stopped with **Retry**. A login shell that follows a clean exit keeps the earlier output above
its prompt. A terminal in which you start `claude`, `codex`, `agy` or another
supported CLI becomes a session of that CLI as soon as Operon sees it running in
the foreground.

The **Sessions** page lists each project's open session tabs: pinned first, then
in the order you arranged them; sessions you have not arranged follow, oldest
first, so a new one lands at the end.

The left column's header has three toggle chips — **Needs you**, **Running**,
**Idle** — each with a live count, and a segment below them that
narrows by CLI (Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok Build, Other).
Turn some on to show only those sessions; the column says how many it shows, and
**Clear** turns the filter off. The same three chips filter the list in **History**.
There, **All** turns the state filter off; when nothing matches, **Clear filter**
appears as well. The filter is not remembered after a restart.

Arrange the column by hand: drag a project by its name, or a session's row within
its project. Right-click a row or a tab and choose **Pin** to keep it first; a
pinned session cannot be closed until you **Unpin** it. **Create group**, in the
column's **+** menu, adds a project group; drag projects into it, or use **Move to
group** in a project's menu. Deleting a group leaves its projects in the list. **Rename** and **Change
icon and color…** in a project's or group's menu change its name and look (uploaded
images: PNG, JPEG, WebP, or GIF up to 10 MB).

**Unsorted**, at the top of the column, holds the sessions that belong to no project;
its **+** starts a terminal or a CLI in your home folder. Move a session by dragging its
row onto another project, or with **Move to project** in its right-click menu. Only its
project changes: it keeps running in the same folder. A session running in a worktree
cannot be moved.

Sessions that need you are pinned under **Needs you** at the top of the
**History** list (**By project** view), longest wait first, each with how long it
has waited and — when its agent has finished a turn — what the agent last said,
or **Waiting for a permission or an answer**. Click one, or press ⌘J, to open it
with the keyboard already in its terminal; the toolbar's **Needs you N** button
does the same while any session waits. Once answered, it returns to its project group.
The Dock icon carries the number of waiting sessions as a badge, so it is in
view while another application is in front; the badge goes when nobody waits.

A waiting row whose terminal is running also has a one-line reply field. Type
there and press Enter: the words, then Enter, are typed into that session's
terminal, and the screen stays where it was. When the question has a list of
choices, `yes`, `no` or a number such as `2` picks that choice; other words are
not sent, because the Enter behind them would confirm whichever choice is
highlighted. A reply that was not sent stays in the field, with the reason in a
notice. Open the session instead when the question needs reading. A reply left half typed is dropped when the session stops
waiting.

To tell idle agents of the current project the same thing, open the command
palette (⌘K) and choose **Send to idle agents…**. The sheet lists the
sessions that can be chosen — those whose terminal is running and whose agent
has finished its turn or has not started yet — each with a checkbox, and none is ticked when it opens:
an agent that has only just started also counts as idle, and a line meant for
others would become its first instruction. Tick the ones to tell, or
**Choose all** for all of them; one line, then Enter, is typed into each ticked session. A
session that becomes idle while the sheet is open appears unticked. Agents that
are working or waiting on a prompt are left alone, even when ticked. Operon looks at
each screen again just before it types; an agent that turns out to be busy, asking, or
behind a menu is left out, and the notice names it and says why.

A session whose agent is working says for how long once a minute has passed:
"Running · 12 min" in the heading of its open pane and on its row in the per-project
session list, and the same time when you hover its state on a tab or in the
project column. The time is the current turn's — it starts again when the agent
stops and works again — and it is not kept across a restart.

On **Home**, a banner counts the sessions waiting for you (waiting for an answer,
exited abnormally, blocked, or unread) and opens the list already narrowed to them. A turn
that finishes while you are looking at another session leaves that session
marked until you open it; use **Mark unread** to mark one again. These marks do
not survive a restart.

### Where the status comes from

- **Hooks (recommended).** In **Settings → Agent**, **Detect state from the agent
  CLIs' hooks** registers a small managed entry in each CLI's own settings file —
  `~/.claude/settings.json`, `~/.codex/hooks.json` (and its trust entry in
  `~/.codex/config.toml`), `~/.gemini/config/hooks.json` for Antigravity, and
  `~/.grok/hooks/operon-status.json` for Grok Build — plus in every account folder
  you registered. Unless you choose otherwise under **StatusLine settings**, it also
  puts a status-line reader into `statusLine` of Claude Code's `settings.json` and of
  Antigravity's `~/.gemini/antigravity-cli/settings.json`, when you have no status line
  of your own there. OpenCode gets a small plugin instead,
  `~/.config/opencode/plugins/operon-status/tui.js`, which does nothing outside Operon.
  An OpenCode that was already open may need to be started again. The CLI
  then reports working, waiting, and finished itself. Your existing entries are
  preserved, and turning the switch off removes exactly what Operon added. While it is
  on, **Re-sync** sets the entries up again and **Remove all** does the same as turning
  it off. Each tool row shows **Hook installed**, **Hook not installed**, or
  **Hook failed**; hover for the reason.
- **Screen reading.** Without hooks, or when a hook report is older than 30
  minutes, Operon reads what each CLI draws around its input box — the row of the
  running turn above it, the key hints below it, a question in its place — to tell
  a working agent from one blocked on a question. Typing to an agent while it works
  does not change its state. Claude Code holds a question back while there is a draft
  in its input box: the session reads **Needs you** all the same, and the question
  appears once you send or clear the draft. With hooks on, a screen that keeps
  saying something else still corrects them, because a CLI does not report
  everything: an interrupted turn, for one, or a permission you have answered. A turn
  you stop goes to **Idle** without a notification.

**Auto-approve the folder-trust prompt on first launch** (same section) answers
only the CLI's "do you trust this folder" question; it approves nothing else.
It is off on a new install, because trusting a folder lets a cloned
repository's own hooks, environment and MCP servers run. Even when it is on, a
project that a paired phone added is never trusted automatically.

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
  `:5173 vite`, or **Active ports: {n}** when there are several. Each listening
  process belongs to the deepest folder containing its working directory: a
  session's worktree, any git worktree of the project, or the project root.
  When only other places in the project are listening, the header says
  **Active ports in this project: {n}** in a muted colour. Click it for a menu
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
  `--flag value` where the name holds KEY, TOKEN, SECRET, PASSWORD, PASSWD, AUTH,
  CREDENTIAL, or COOKIE, `Bearer` and `Basic` values, credentials in URLs, and
  common token prefixes. This is not a guarantee: `-pSECRET`, `-p secret`, and
  quoted values with spaces are shown as they are.
- The toolbar shows under **Plan** what is left of each login's quota, one chip
  per login, led by the CLI's mark. A chip gives the 5-hour and the weekly
  window, or the one the login has, each as the share still left (**85% left**)
  with the time of its reset (the weekly one as the local weekday and clock
  time). A login with no window shows its plan name (such as Codex Business) and
  the tokens counted on this Mac, or **API** with the estimated cost (the tokens
  when no cost can be estimated). As the window narrows, a chip only leaves
  things out: first the bar and the window names, then the tokens beside a plan
  name, then all but the window with the least left; **Plan** shrinks to its mark
  wherever that is enough. When even that does not fit, the mark goes too and
  logins are left out from the end; those, and any after the sixth, are counted
  in **+N**. Clicking a chip, **Plan**, or **+N** opens **AI plan & usage** with
  every window and the local token breakdown. A chip's figure turns amber at 20%
  left and red at 10%, and fades once the reading is 30 minutes old. Operon makes
  no external request for it: it passively reads what Claude Code and Antigravity
  pass through their status line and what Codex writes into local rollout logs.
  OpenCode and Grok Build report nothing and show **N/A** (**—** when the window
  is narrow).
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
- Only the caller's own project is visible: the project of the session that shows
  the caller's conversation, else of the one named in `$OPERON_SESSION`, else the
  registered project folder nearest above the current directory, or the project whose git worktree that directory is in.
- `send` types one line (at most 4,000 characters) and Enter only into an agent that has
  finished its turn (`idle`) or has not been given its first request yet
  (`not-started`). The screen is captured again just before typing, and a running turn,
  a prompt, or a menu over the input box stops the send. So does a terminal that waits
  at the shell's prompt (`at-prompt`). Line breaks and control characters are refused,
  and a session cannot send to itself.
- `wait` returns as soon as the state is the one asked for. A state the
  session was already in counts once it has been left — so `send` then `wait`
  waits for the turn the send started — or after it has held for 9 seconds.
- These limits are guardrails, not a security boundary: a command names its
  own session and folder. Allowing an agent to run `agents send` lets it
  prompt the other agents of the project, with their permissions.
- Exit codes: `0` done, `1` tmux failed, `2` no such session / not a project /
  ended / no agent in it (`at-prompt`), `3` Operon is not running, `4` wait timed out,
  `5` the target cannot take an instruction now (it is working or waiting for an answer,
  say) or shows something over its input box, `64` usage.
- The states are the ones the window shows, written to `agents.json` beside
  the local index on a change and every 15 seconds while Operon runs, and
  removed when it quits. A file older than 60 seconds counts as Operon not
  running.

---

## 5. Git, diffs, files, and the editor

Click a project's name in the **Sessions** page's left column to open its detail, and use its tabs.

### Changes

The **Changes** tab has three views, **Changed files**, **Diff**, and
**Commit history**.

- **Changed files** lists changed files on the left and the selected file's diff
  on the right; each row's **Open in editor** button opens the file. Tick the
  files that belong in the next
  commit; tracked modifications start ticked and untracked files start unticked.
  Write a message or press **Have the AI write it** (a local agent CLI drafts it
  from the staged patch into the field — it never commits by itself), then
  **Commit files: N**. The **Push** row shows how the branch compares with its
  upstream; push refuses when the remote has moved on. Operon has no force push.
  Committing re-stages exactly the ticked files; if a hunk-level selection made
  with `git add -p` is in the index, it refuses rather than flatten it. A commit
  that fails shows why above the message, with **Fix with AI**, which hands the
  error to the agent running in the project, or copies the prompt when none is.
- **Diff** draws each file folded, numbered on both sides, with the changed words
  marked inside a modified line. Every hunk header carries **Stage** and
  **Discard**, which act on that hunk of the project's checkout and nothing else
  in the file. **Discard does not ask first.** **AI review** asks a local agent
  CLI to review the diff (120-second limit); **Copy** copies the result.
- **Commit history** shows recent commits.

**Create PR…**, beside **Push** (and in the terminal menu of a session whose folder
has a branch), opens a title, a description, and a draft switch, then runs `gh pr create`. **Insert
diff into description** puts the first 500 characters of the branch diff into
the description. The branch must already be pushed; Operon never pushes behind
your back. If creating it fails, the sheet stays open and shows the reason.

### Checkpoints

In a session of a Git project with the status hooks on, every request you send
records a snapshot of the folder the session works in (its worktree, or the project
root) under `refs/operon/checkpoints/`, without touching the index.
**Create manual checkpoint** in the terminal menu's **Checkpoints** takes one by hand
and says that it was made, or why not. **Roll back to checkpoint** in the same place
lists the latest five, each with its turn number: choosing one returns to it, and
**Copy diff** beside it copies the changes since then. A rollback restores the tracked
files at once and leaves files created since then in place.

### Notes on a diff

In **Diff**, click a line that exists after the change and write a note under
it (**Write about this line**, then **Save**). Notes are saved on
disk and survive a restart. The footer counts them (unresolved, sent, resolved)
and offers **Send them all to the session** (one message naming every file and
line, sent to the agent running in the project — refused while that agent is
mid-turn), **Copy Markdown**, **Clear resolved**, and **Clear all…** (it asks first). A note whose
line has since changed says **The line has changed** instead of silently
moving. Each note has **Resolve** (**Reopen** undoes it) and **Delete**.

### Worktrees

The **Worktrees** tab creates a worktree from a new branch name. It starts from the
project's mainline (`origin/HEAD`, else `origin/main`, `origin/master`, `main`,
`master`) and says which one it used. If the name is taken, the next free
number is used (`name-2`, `name-3`, …). Each worktree offers **New session
here**, **Show in Finder**, and **Open in external editor**, and each one but the
main worktree also **Merge into mainline…** and **Delete…**; only clean,
inactive worktrees are removed, after a confirmation, and the branch is kept.

**Merge into mainline…** on a worktree (or **Merge worktree into mainline…** in
a session's terminal menu) merges its branch into the mainline locally with
`git merge --no-ff`. It refuses while either tree has uncommitted changes, while
a session is running or queued in that worktree or the main checkout, or when the
branch has nothing to merge. It also refuses when the main checkout is not on the
mainline branch or has another merge in progress. A conflict rolls the merge back
and names the files.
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
Each one has an **Open in browser** button, and a draft is marked **Draft**.
It needs the GitHub CLI (`gh`) installed and signed in.

### Files and the editor

The **Files** tab has a folding project tree with a Git badge on every changed
file, editor tabs, line numbers, and syntax highlighting. **⌘S** saves. Markdown
renders as Markdown. Files up to 128 KiB can be edited; larger ones up to 8 MiB
open read-only in a viewer that draws only the visible lines, and larger files
are not opened. Images up to 10 MiB preview. The tree skips `.git`,
`node_modules`, `target`, and `.next`. The **Filter files** box narrows the tree,
and **Reload the file list and Git status** reads it again.

Operon never silently overwrites an agent's work: saving a file that changed on
disk after you opened it is refused. The open file is compared with the disk
every two seconds; with no unsaved edits it reloads and says so, and with unsaved
edits a bar offers **Reload** or **View diff**. The **Agent settings** tab lists the
project's skills and instruction files.

A changed file can be compared inside the editor. **Side by side** puts the older
text on the left, **Unified** shows one column, and the choice is remembered. F7
and ⇧F7 step through the changes. The menu after **Compare:** picks any of the
newest 200 commits that touched the file. **Annotate** shows each line's commit,
author, and date; click one for **Show this commit's changes** or a comparison
with the working copy; **Copy commit hash** is there too. It reads at most 4 MiB of blame output.

From the editor:

- **Open in external editor** opens the file, a worktree, or the project folder
  in VS Code, Cursor, Zed, Windsurf, Antigravity, Void, or Finder, picked from a
  menu.
- **Open in default app** opens the open file in its macOS default app.
- **Send to agent** sends an excerpt of the open file to the newest agent running
  in the project, or puts it in a new session's request when none is.
- **Send recent error to agent**, in a terminal's menu, finds the last error or
  stack trace in that pane's recent output and types it into that pane when it
  runs an agent; from a plain terminal it goes to the newest agent running in the
  project. Nothing is sent while the receiving agent is mid-turn or when there is
  none.
- ⌘K also lists the selected project's files and the symbols (`fn`, `struct`,
  `enum`, `trait`, `interface`, `class`, `type`) of files open in the editor,
  and opens them at that line.

---

## 6. Cross-CLI handoff

A conversation from Claude Code, Codex CLI, Antigravity, or OpenCode (read from
its local SQLite database) can be handed off to any built-in agent, including
OpenCode and Grok Build — or to the same CLI again, which starts a second
conversation there without disturbing the original. Grok Build can receive a
handoff and resume in the original CLI, but cannot be a handoff source or feed
knowledge collection because it does not store assistant replies locally. Operon
reads the transcript files or SQLite store the CLIs already saved and builds a
compact **Handoff bundle** from them by rule.
**No model runs and no tokens are spent** building it, and the destination CLI's
own store is never modified; the destination starts a fresh session of its own
with the bundle as its first message.

The bundle holds the first request, up to 8 recent User / Assistant turns (each
at most 1,200 characters), and the last 3 tool results — a test run, a build log
— each shortened by rule to at most 1,000 characters, with errors and failures
kept. The whole bundle stays under 6,000 bytes. A tool result is never presented
as something the user or the assistant said, and reasoning is never carried.

**From a session**: open the session's `···` menu in the list and choose
**Hand off to \<Agent>**. When a model or reasoning effort is set for that
destination, the entry names it.

**From a past conversation**: on **Sessions**, press **History**, expand **CLI
sessions (find and restore past conversations)**, pick the project, and press
**Detect local CLI sessions**. The newest 12 conversations are listed, and a line
says how many there are when there are more. Each card shows the conversation's
ID, branch, and last request. Then either:

- **Resume in the original CLI**, or
- choose **Restore to** — the same CLI is listed as
  **\<Agent> (duplicate in the same CLI)** — optionally pick a
  model and reasoning effort for it (remembered per CLI), write
  **Handoff note (optional)**, and press **Hand off with bundle**.

A handoff shows a window with the source, the destination, and elapsed time; you
can send it to the background. The same **History** page also has **Local
history** — a full-text search of recent Claude Code and Codex transcripts.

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
project into short notes on decisions, causes and fixes, procedures, cautions,
and facts, and makes whole conversations searchable. Notes nobody uses fade and
disappear; notes that are referenced or keep coming up stay.

**Turn it on** per project: open the project's **Knowledge** tab and press
**Collect knowledge in this project**. The first time, it needs the
EmbeddingGemma 2 model — **Download the model and start (310 MB)** fetches it
once from a pinned Hugging Face revision and checks its SHA-256. The model runs
on this Mac's GPU; **Settings → Data and recovery → Semantic search
(EmbeddingGemma 2)** downloads or removes it. **Stop collecting (keep
knowledge)** pauses a project without deleting anything. **Delete
knowledge…**, in the same menu, asks first, then deletes the project's knowledge and stops collecting; it cannot be undone. Type in the tab's **Search
knowledge** box and press Enter to search, and use **Open conversation** on a note's
source to open the original conversation.

**How notes are made**: exchanges are ranked locally first. Only the few worth
keeping are sent to an available CLI (Claude Code, Codex, or Antigravity) for a
read-only, one-off summary — at most 30 calls a day, run outside the project's
folder.

**The tab**: switch between **List** and **Map** (notes grouped by meaning on a
2D map). **Sort:** reorders the list and **Kind:** narrows it; each note shows whether it is
**Verified** or **Unconfirmed**, and **Pin** keeps one from fading. An unconfirmed
note becomes verified when a later conversation confirms it. When a conversation
shows that a note is wrong or out of date, the note is rewritten in place, keeping
its sources; pinned notes are never rewritten. On the map, a larger point is
referenced more often and a stronger one is fresher.

**What agents see**: with the status hooks on (**Settings → Agent**; off until
you turn them on), when a Claude Code or Codex session starts, that CLI is
given the titles of up to 10 notes — pinned, verified, and recently used ones
first, including titles made from conversations with other CLIs — and how to
search the knowledge. The search is Operon's own executable run from inside the
project's folder; it opens no window and works while the app is open:

```sh
"$OPERON_EXECUTABLE" knowledge search "query" [--limit N] [--json]
```

Outside a managed session, use `/Applications/Operon.app/Contents/MacOS/Operon`.
The **Knowledge** tab shows the command with its full path and a copy button.

Knowledge is stored in Operon's data folder on this Mac
(`knowledge/<project id>.sqlite3`). Automatic collection never writes to the
repository; only recurring, verified, or pinned **Decision**, **Procedure**, and
**Pitfall** notes (also flagged on the project's **Overview** tab and
emphasized on the **Knowledge** tab count) that you review in the confirmation
dialog and explicitly apply via **Apply to repository** are written to
`AGENTS.md` (with an option to link `@AGENTS.md` in `CLAUDE.md` so Claude Code
reads it too) or `.operon/prompts/<slug>.md`.

---

## 8. Keyboard shortcuts

| Keys | Action | Notes |
| --- | --- | --- |
| ⌘K | **Search & actions** | Arrow keys move, Enter opens. Finds sessions by title, request, agent, branch, project, or what the agent last said; projects by name or path; the selected project's files and the symbols of files open in the editor. Among equal matches a waiting session comes first |
| ⌘N | **New session** | |
| ⌘J | Next session that needs you | Longest wait first; the keyboard goes to its terminal. The toolbar's **Needs you N** does the same |
| ⌥⌘B | Show or hide the side panel | |
| ⌘1 / ⌘2 / ⌘3 / ⌘4 | **Home** / **Open project** / **Sessions** / **Browser** | ⌘2 opens the chosen project's detail in the middle of the Sessions page. ⌘4 opens the Browser Hub (multi-tab browser, bookmarks, 2-pane split comparison, and cross-session outputs sidebar); pages can also live beside sessions as workspace tabs |
| ⌘, | **Settings** | |
| ⌘O | Choose a project folder | |
| ⌘F | Find in the terminal | Enter = next, ⇧Enter = previous, Esc closes. Nothing typed reaches the agent |
| ⌘↩ | Start the session | In the new-session sheet |
| Esc | Close the open dialog or sheet | |
| ⌘S | Save the open file | In **Files** |
| ⌘T | Open an empty terminal | In the focused pane; the tab strip's **+** → Terminal without the menu. From any page |
| ⌘W | Close the active tab | A session's agent keeps running; a plain terminal that is only waiting at its prompt ends |
| ⇧⌘T | Reopen closed tab | Newest first; returns to its original split pane when still present, revives an idle plain terminal that auto-stopped on close, and skips removed or already-open tabs |
| ⇧⌘] / ⇧⌘[ | Next / previous tab | Wraps round within the focused pane |
| ⌃Tab / ⌃⇧Tab | Next / previous tab | |
| ⌘ + click / ⌥ + click | Open a path or URL in terminal output | Paths in the editor, URLs in the default browser; a plain click or right-click on a path or URL opens its menu |

⌘↩, Esc, ⌘S, ⌃Tab, ⌃⇧Tab, and the clicks are fixed; the others can be changed.
To change a shortcut, open **Settings → Key bindings**, click the shortcut button for an action, and press the new key combination (Esc cancels, Backspace clears). Changes apply immediately and save to `keybindings.json`; if a chord is already in use, you can swap or replace it inline, or reset one row or **Reset all to defaults**.
To edit the file directly instead, press **Open the key bindings file** in the same section. The first time, Operon writes `keybindings.json` from the current keys and reveals it; it never overwrites an existing file. The format:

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
`page.home`, `page.projects`, `page.sessions`, `page.browser`, `page.settings`, `project.add`,
`terminal.find`, `panel.toggle`, `tab.new`, `tab.close`, `tab.reopen`,
`tab.next`, and `tab.previous`. A file that
gives one chord to two actions, or names an unknown action, is refused whole and
Operon starts with the defaults and tells you why.

---

## 9. Settings and language

**Settings** (⌘,) has six sections:

| Section | What it holds |
| --- | --- |
| **Appearance** | **Theme** (Dark by default, Light, and High contrast (dark) — applied immediately, including open terminals), **Terminal and code font** (four Sarasa faces), and **Language** |
| **Agent** | Tool status (with the command that installs a missing `tmux` or GitHub CLI), the hook switch, folder-trust auto-approval, **Worktree & branch sync** (the new tab's folder, tab names, and the path **Changes** and **Files** use), **StatusLine settings**, and **Agent accounts** |
| **Notifications** | The notification switch |
| **Data and recovery** | The data folder path, **Show data folder** (opens it in Finder), **Automatic session cleanup**, **Semantic search (EmbeddingGemma 2)** to download or remove the knowledge model, **Local history search** (**Keywords only** or **Semantic search**), and **Scan tmux** to adopt sessions the index lost |
| **Key bindings** | Inspect, record, clear, and reset every shortcut in place (applied immediately) or open `keybindings.json` |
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
  hooks there too. The account's row has **Log in via Terminal.app** to log in
  again.
- **API** — a key for any of the five agents, kept in the macOS Keychain or read
  from an environment variable you name. Operon never writes it to its own files.
  Antigravity supports only this kind. The variable is read from the environment
  Operon itself was started with, not from your shell profile (an app opened from
  Finder does not see `.zshrc` exports). If you leave the source name empty,
  Operon reads the key variable chosen in the list beside it (by default the CLI's
  usual one, such as `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`).

The account then appears under **Account** when you start a session. **Project &
group account pinning** assigns one to a project or a group, and **Pin** beside it
blocks launches with any other account. **Remove this account** asks before it
removes one; a key kept in the Keychain is deleted with it, while a plan
account's folder stays.

**Remote access**: off until you tick **Enable remote access from mobile**. It lets
the [iPhone app](../ios/README.md) or the mobile web app reach your sessions through
a relay you deploy yourself ([relay guide](../relay/README.md)). The mobile web app
and the iPhone and iPad app follow the device/browser language: Japanese, English,
or Korean (Japanese for any other).

1. Enter the **Relay URL** and save. A relay that has an owner login also needs the
   **Deploy token (optional)**.
2. Choose the **Permission mode**: **Read-only**, **Chat & approve**, or **Full control**.
3. Press **Show pairing QR** and scan it with the phone, or use **Copy pairing
   link**. The code works once and expires after 300 seconds.

In the iPhone and iPad app, tap the arrow beside a group or project to expand it,
or tap its name to open its details. Use the status counts and CLI icons together
to narrow the list. Clearing the filters (**クリア**) restores the rows you had
expanded. Tap a tab to switch within the project or use the session switcher
(**切り替え**) to search across projects. When the tabs are hidden, tap the session
name at the top. Tap ＋ at the right of the input bar to open a fan menu: **方向**
shows the arrow keys and Enter, and **キー** shows the shortcuts. (The button is
absent when the permission is read-only.) The Mac keeps its own filters and
expanded rows. Depending on the agent and permission, the fan menu also has **コマンド**
(slash commands), **直接入力** (direct typing), **差分** (conversation and diff), and **表示**
(display). The ··· menu of a session screen opens **ファイル** (files) and, with
read-only permission, **会話と差分** (conversation and diff). With
**Chat & approve** or **Full control** you can answer a waiting approval (**承認** /
**拒否**). With full control you can also create a group, add a project, and start a
session from a project's screen (**新しいセッション**). With full control, swipe left on a row
to archive it. This also closes the tab on the Mac. If the tab is pinned, unpin it on
the Mac first. Archived rows are under **アーカイブ済み** (archived) on the project's screen;
with full control, swipe one left and choose **一覧に戻す** (back to the list) to reopen its
tab on the Mac. In the iPhone and iPad app, **承認・入力待ち** on the home screen lists the
sessions waiting for an answer. When usage data is available, **プラン** (plan) at the top
of that screen opens **AI プラン・使用量** (plans and usage). **Face ID / パスコードロック** in its
settings asks you to authenticate when you open the app or return to it.

On iPhone and iPad, a session waiting for an answer and one that ended
abnormally (including blocked and lost ones) both read **要対応**; the other
states read **実行中**, **アイドル**, and **未開始**. An unread session has a dot and, as
on the Mac, counts as needing you in both the app and the mobile web app. With full control and
while the Mac is connected, the **キー** (keys) row also has
**クリップボードから貼り付け** (paste from the clipboard).

With full control, tap the tab you are on, or touch and hold another tab or a row in
the list, to choose **名前を変更** (rename), **アーカイブ** (archive), **セッションを停止**
(stop, for a live session such as a running, idle, or not-started one), or
**セッションを再起動** (restart, for a failed or lost session). The ··· menu of a session
screen has the same actions. Renaming needs a Mac app that has this feature too.

In the mobile web app, **Enable needs-you notifications** under
**Connection and security** turns on a push notification that arrives when the number of
sessions that need you rises. The relay needs VAPID keys for it
([relay guide](../relay/README.md)).

**Disconnect all now** disconnects every device at once, and **Revoke** removes one.
A remote setting that cannot be saved goes back to what it was, and a notice says
why; a disconnect or a revoke stays in force even then, and the notice warns that
a restart may undo it. The
**Remote audit log** lists what was done remotely. **Automatically redact secrets
before sending** is on by default and masks API keys and tokens that match known
patterns.

---

## 10. Data locations and privacy

Operon's records stay on this Mac. Operon has no telemetry, no accounts, and no
cloud service.
Agents run as separate tools and may send project content to their own provider;
check each agent's permission and sandbox mode before launching. If you turn on
remote access, session states and screen contents are sent, encrypted, through the
relay you deployed to your paired devices. So are the files you open from the
phone (only files inside the session's folder; sensitive ones such as `.env` and
keys are refused).

Operon's data lives in `~/Library/Application Support/com.local.operon/`
(**Settings → Data and recovery** shows the exact path and opens it in Finder):

| Item | Purpose |
| --- | --- |
| `store-v2.json` | Projects, sessions, and preferences (schema-versioned; written atomically) |
| `store-v2.json.pending-cancellations.json` | Durable record of stops in progress |
| `recent-agent-settings.json` | Remembered launch options |
| `session-order.json` | The order you dragged projects and sessions into |
| `workspace-layout.json` | Each project's open session tabs, splits, and front tab |
| `project-appearance.json`, `custom-icons/` | Project and group icons and colours, and uploaded images |
| `auto-cleanup.json` | Automatic cleanup settings and session end times |
| `agent-accounts.json` | Registered accounts and their folders (never an API key) |
| `accounts/` | Account folders made by **Create & log in** (logins and conversation history) |
| `keybindings.json` | Your shortcuts, if you created it |
| `diff-comments.json` | Notes written on diffs |
| `setup-trust.json` | Approved `.operon/setup.sh` digests |
| `approved-scripts/` | The exact bytes of each approved `.operon/setup.sh` or `.operon/run.sh`, by digest: what runs is this copy, with `$0` still the script's path in the repository. `${BASH_SOURCE[0]}` names the copy, so a script that finds its folder from it, or runs only when `${BASH_SOURCE[0]}` equals `$0`, should use `$0` or the worktree, which is the current directory. A script that runs `bash "$0"` again runs the repository's file as it is then, not the approved copy |
| `agent-hooks/` | Managed hook scripts, endpoint file, and the local `hook.sock` socket (mode `0700`) |
| `shared-sessions/` | The handoff archive ([section 6](#6-cross-cli-handoff)) |
| `knowledge/` | One knowledge database per project ([section 7](#7-knowledge)) |
| `models/embeddinggemma-2-Q8_0.gguf` | The knowledge model, once downloaded |
| `plan-usage-cache.json` | Last-read usage limits |
| `agents.json` | Live agent states for the `agents` command (removed on quit) |
| `remote/` | Remote access: settings (relay URL, deploy token, paired devices), this Mac's private identity key, and the remote audit log (`0700`/`0600`) |
| `.operon-instance.lock` | Single-instance lock |
| `.operon-instance.sock` | Socket a second launch hands off through |
| `store.corrupt-*.json`, `store.recovery-*.json`, `*.unreadable-*.json` | Files set aside because they could not be read (`store.recovery-*` is where changes go when the file could not be moved) |

Operon also reads the agents' own transcript folders such as
`~/.claude/projects` and `~/.codex` to find and restore conversations. Builds
from before the rename to Operon kept data in a `xirp-copy` folder; it is
imported on first launch. If a transcript's last line is broken when a session is
resumed, Operon saves the original as `.jsonl.bak` and trims that line.

---

## 11. Troubleshooting

**"`tmux` is required"** — Install it with `brew install tmux`, then press
**Recheck tools** in **Settings → Agent**.

**"The selected agent was not found"** — The CLI must be on the `PATH`
your login shell sets up; check that `command -v <cli>` finds it in a new
terminal. After installing a CLI into a folder your profile newly adds, press
**Recheck tools** in **Settings → Agent** to reload the login shell's `PATH`
without restarting Operon. If a notice says the shell's `PATH` could
not be read, your profile took longer than 5 seconds or failed: Operon then
searches only the standard places. A profile can skip slow lines while
`OPERON_RESOLVING_ENVIRONMENT` is set, or you can write the CLI's full path in
a custom launch command.

**Single-instance lock** — Only one Operon may use the data folder. A second
launch brings the running Operon forward and quits. This includes an installed
build and a `cargo run` build. **Operon is already open** appears only when the
running copy cannot take over the launch (for example an older version); close it
and try again. If you see **Operon could not open its local data**, check the
folder's permissions and free disk space.

**Status never leaves "Running" or stays "Idle"** — Check that the hook shows
**Hook installed** for that CLI. If it shows **Hook failed**, hover for the reason.
Without hooks Operon falls back to reading the screen.

**A session shows Needs you, and its hover says its terminal is gone** — Its
`tmux` session disappeared outside Operon and could not be automatically
restored (for example, several saved conversations could be its own, or it kept
crashing through every retry; Operon records this as "lost", not "failed"). Use
**Retry** or **Resume from conversation ID**.

**Sessions exist in `tmux` but not in Operon** — **Settings → Data and
recovery → Scan tmux** lists them; **Adopt session** re-attaches one to a
registered project.

**Attach from a real terminal** — Sessions are on your default `tmux` server:
`tmux ls`, then `tmux attach -t operon-xxxxxxxx`. A `_operon_<pid>_<n>` entry is
the app's own connection to `tmux`, listed while its window is open; leave it alone.

**A keybindings file is ignored** — The notice names the problem (invalid JSON,
unknown action, duplicate chord). Fix it, or delete the file to return to the
defaults.

---

## 12. Uninstalling and removing data

1. **Turn the hook switch off first** (**Settings → Agent**). This removes the
   entries Operon added to each CLI's settings file. This covers the folders of
   registered accounts too, so do not remove an account before turning the switch
   off. For API accounts whose key is in the macOS Keychain, remove the account in
   **Settings → Agent** to delete the key; deleting the app or the data folder
   leaves it there.
2. Stop your sessions, then quit Operon. Sessions are plain `tmux` sessions; ones
   you leave running continue until you stop them (`tmux kill-session -t
   operon-xxxxxxxx`).
3. Delete the app: move `Operon.app` (for example from `/Applications` or this
   repository's `dist/`) to the Trash.
4. To delete Operon's data, move
   `~/Library/Application Support/com.local.operon/` to the Trash. This removes
   your project list, session records, notes, knowledge, the knowledge model, the
   handoff archive, and the remote-access key and audit log. Account folders made
   by **Create & log in** (`accounts/`) are inside it too, so their logins and
   conversation history are deleted; copy `accounts/` elsewhere first to keep
   them. Transcripts the CLIs wrote elsewhere are not touched. If you used a build
   from before the rename, delete
   `~/Library/Application Support/com.local.xirp-copy/` too; otherwise the next
   launch of Operon imports it.

These stay behind; delete them by hand if you do not want them: the `status_line`
that **Apply recommended Codex status_line** wrote to Codex's `config.toml`, the
`*.operon.bak` files beside the settings files, each repository's
`refs/operon/checkpoints/` (list them with `git for-each-ref refs/operon/`), and
the worktrees you made in Operon.

Removing a project or deleting a session inside Operon never deletes files,
branches, or worktrees.
