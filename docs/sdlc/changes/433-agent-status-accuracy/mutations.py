#!/usr/bin/env python3
"""Mutation sweep for change 433: the state each session shows is that of what runs in it."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

ACTIVITY = ROOT / "src/tmux/activity.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
OWNER = ROOT / "src/tmux/hook_owner.rs"
OBSERVER = ROOT / "src/tmux/observer.rs"
SESSIONS = ROOT / "src/app/session_activity.rs"
PHONE = ROOT / "src/remote/agent_view.rs"

DRAFT = "status_433_writing_to_a_working_agent_does_not_end_its_turn"
COVERED = "status_433_a_covered_screen_says_nothing"
LISTED = "status_433_a_list_over_the_composer_is_not_the_end_of_a_turn"
LONG_DRAFT = "status_433_a_long_draft_does_not_hide_the_turn"
LEFT_AT_WORK = "status_433_agents_left_at_work_are_read_under_the_composer"
MENU = "status_433_a_menu_is_told_by_its_keys_and_not_by_what_it_lists"
HELD = "status_433_a_question_behind_a_draft_still_waits"
SCROLLED = "status_433_scrolling_back_does_not_end_a_turn"
NEXT_REQUEST = "status_433_antigravity_works_again_on_the_next_request"
SUBAGENT = "status_433_a_subagents_question_reaches_the_person"
ANSWERED = "status_433_an_answered_question_goes_back_to_work"
STILL_AT_WORK = "status_433_a_turn_is_not_over_while_its_agents_work"
CORRECTED = "status_433_the_screen_corrects_what_the_hooks_left_wrong"
REFUSED = "status_433_a_refused_event_does_not_bear_the_state_out"
CALLED_OFF = "status_433_work_that_was_called_off_is_not_announced"
ON_SCREEN = "status_433_only_the_cli_on_screen_speaks_for_its_session"
TWO_PANES = "status_433_a_cli_in_another_pane_waits_for_the_one_before"
SERVER = "status_433_a_clis_server_is_told_from_a_cli_an_agent_runs"
CODEX_TURN = "status_433_a_codex_turn_goes_to_the_session_that_shows_it"
TERMINAL = "status_433_a_terminal_follows_what_runs_in_it"
SPLIT = "status_433_the_poll_reads_the_pane_the_cli_is_in"
ONE_ANSWER = "status_433_a_cli_asked_for_one_answer_is_a_command"
AT_REST = "status_433_only_an_agent_at_rest_is_written_to"
LEFT = "status_433_a_session_its_agent_has_left_is_not_published_as_running"
REFUSAL = "status_433_a_phone_cannot_allow_what_it_refuses"

TESTS = [
    DRAFT, COVERED, LISTED, LONG_DRAFT, LEFT_AT_WORK, MENU, HELD, SCROLLED, NEXT_REQUEST,
    SUBAGENT, ANSWERED, STILL_AT_WORK, CORRECTED, REFUSED, CALLED_OFF, ON_SCREEN, TWO_PANES,
    SERVER, CODEX_TURN, TERMINAL, SPLIT, ONE_ANSWER, AT_REST, LEFT, REFUSAL,
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    # What a screen says.
    "a-draft-hides-antigravitys-turn": (
        ACTIVITY,
        "    Some(if hinted || running {",
        "    Some(if hinted {",
        DRAFT,
    ),
    "a-list-in-antigravity-reads-as-the-end-of-the-turn": (
        ACTIVITY,
        "    if listed {\n        return Some(ScreenState::Hidden);",
        "    if listed {\n        return Some(ScreenState::Ready);",
        COVERED,
    ),
    "a-list-in-claude-reads-as-the-end-of-the-turn": (
        ACTIVITY,
        "        || unhinted && covers_claude_turn(above)\n",
        "",
        LISTED,
    ),
    "a-draft-taller-than-the-box-hides-claudes-turn": (
        ACTIVITY,
        "rows[top].contains('↑') && !at_edge(first)",
        "false && !at_edge(first)",
        LONG_DRAFT,
    ),
    "agents-under-the-composer-are-not-read": (
        ACTIVITY,
        "claude_agents(below).or_else(|| claude_sessions(above, below))",
        "claude_agents(&[]).or_else(|| claude_sessions(above, below))",
        LEFT_AT_WORK,
    ),
    "a-menu-is-told-by-what-it-lists": (
        ACTIVITY,
        "    Some(if closes && asked && !opened {",
        "    Some(if closes && asked {",
        MENU,
    ),
    "a-question-behind-a-draft-is-missed": (
        ACTIVITY,
        "    if holds_question(above) {\n        return Some(ScreenState::Asking);\n    }\n",
        "",
        HELD,
    ),
    "a-turn-that-is-scrolled-out-of-view-is-over": (
        ACTIVITY,
        "    says_over_claude(above, &SCROLLED_BACK)\n        || on_composer",
        "    on_composer",
        SCROLLED,
    ),
    # What a hook says.
    "antigravitys-next-request-stays-idle": (
        HOOKS,
        "        && !reading.turn_started\n        && reading.transcript_path.is_some()",
        "        && reading.transcript_path.is_some()",
        NEXT_REQUEST,
    ),
    "a-subagents-question-is-dropped": (
        HOOKS,
        "        && !(event.source == CliProvider::Claude",
        "        && !(event.source == CliProvider::Codex",
        SUBAGENT,
    ),
    "an-answer-is-not-matched-to-its-question": (
        HOOKS,
        "                    let input = input.get(\"questions\").unwrap_or(input);\n",
        "",
        ANSWERED,
    ),
    "a-turn-ends-while-its-agents-work": (
        HOOKS,
        "            \"Stop\" if background => AgentActivity::Working,\n",
        "",
        STILL_AT_WORK,
    ),
    # Where the two disagree.
    "the-screen-overrules-a-hook-at-once": (
        HOOKS,
        "let quiet = now.saturating_duration_since(status.received_at) >= grace;",
        "let quiet = true;",
        CORRECTED,
    ),
    "one-look-at-the-screen-is-enough": (
        HOOKS,
        "    if polls < ACTIVITY_CONFIRMATIONS {\n        status.screen_says",
        "    if polls < 1 {\n        status.screen_says",
        CORRECTED,
    ),
    "a-refused-event-puts-the-screen-off": (
        HOOKS,
        "        if unchanged.activity == reading.activity {\n            unchanged.received_at = now;\n        }",
        "        unchanged.received_at = now;",
        REFUSED,
    ),
    "a-turn-that-was-called-off-is-announced": (
        HOOKS,
        "status.end = if agent == CliProvider::Codex.agent() {",
        "status.end = if !agent.is_empty() {",
        CALLED_OFF,
    ),
    # Whose event it is.
    "a-cli-without-a-terminal-speaks-for-the-session": (
        OWNER,
        "cli.terminal.is_none() || cli.runs_once && on_the_side(cli)",
        "cli.runs_once && on_the_side(cli)",
        ON_SCREEN,
    ),
    "a-cli-asked-for-one-answer-speaks-for-the-terminal": (
        OWNER,
        " || cli.runs_once && on_the_side(cli)",
        " || false && on_the_side(cli)",
        ON_SCREEN,
    ),
    "a-cli-in-the-other-half-takes-the-row": (
        OWNER,
        "    if in_another_pane && pane.cli",
        "    if false && in_another_pane && pane.cli",
        TWO_PANES,
    ),
    "a-codex-an-agent-runs-passes-for-the-server": (
        OWNER,
        "next().is_some_and(off_terminal) && !next().is_some_and(off_terminal),",
        "next().is_some_and(off_terminal),",
        SERVER,
    ),
    "a-codex-turn-goes-to-the-pane-that-started-the-server": (
        SESSIONS,
        "        if from_cli_server(&event) {",
        "        if from_cli_server(&event) && false {",
        CODEX_TURN,
    ),
    # What a terminal has in front.
    "the-pane-the-person-looks-at-is-read": (
        OBSERVER,
        "    live.iter().rev().max_by_key(rank)",
        "    let _ = rank;\n    live.first()",
        SPLIT,
    ),
    "a-cli-that-left-still-answers-for-the-terminal": (
        SESSIONS,
        "            facts.owner = None;\n            self.forget_cli_state(id);\n",
        "            facts.owner = None;\n",
        TERMINAL,
    ),
    "a-shell-at-its-prompt-runs": (
        ROOT / "src/app/session_order.rs",
        "Some(TerminalFront::Shell) => SessionStatusKind::AtPrompt,",
        "Some(TerminalFront::Shell) => SessionStatusKind::Running,",
        TERMINAL,
    ),
    "a-cli-asked-for-one-answer-takes-the-session": (
        ROOT / "src/tmux.rs",
        "commands.contains(&word) {\n            return true;",
        "commands.contains(&word) {\n            return false;",
        ONE_ANSWER,
    ),
    "a-question-on-screen-is-pasted-over": (
        ROOT / "src/app/agent_send.rs",
        "            AgentActivity::AwaitingInput => {\n"
        "                Some(tr(\"エージェントが回答を待っています。先に答えてください。\"))\n"
        "            }\n"
        "            AgentActivity::Idle => None,",
        "            AgentActivity::AwaitingInput | AgentActivity::Idle => None,",
        AT_REST,
    ),
    "a-shell-its-agent-left-is-called-busy": (
        ROOT / "src/tmux/control.rs",
        "    if entry.state == AGENT_STATE_AT_PROMPT {\n        return ended(entry);\n    }\n",
        "",
        LEFT,
    ),
    "a-refusal-from-a-phone-confirms-the-choice-under-the-cursor": (
        PHONE,
        " || !asks_yes_no && on_screen() {",
        " || !asks_yes_no && on_screen() && false {",
        REFUSAL,
    ),
    # The line a person reads: every count is right and the words are not.
    "a-shell-at-its-prompt-says-a-command-runs": (
        ROOT / "src/ui/widgets.rs",
        "SessionStatusKind::AtPrompt => tr(\"コマンドは動いていません\")",
        "SessionStatusKind::AtPrompt => tr(\"コマンドを実行中\")",
        TERMINAL,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
