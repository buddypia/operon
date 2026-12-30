#!/usr/bin/env python3
"""Mutation sweep for change 440: the eight status items change 433 left."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TMUX = ROOT / "src/tmux.rs"
ACTIVITY = ROOT / "src/tmux/activity.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
PLUGIN = ROOT / "src/tmux/opencode_hook.js"
OBSERVER = ROOT / "src/tmux/observer.rs"
CONTROL = ROOT / "src/tmux/control.rs"
SESSIONS = ROOT / "src/app/session_activity.rs"
PHONE = ROOT / "src/remote/agent_view.rs"

TRUST = "the_reworded_trust_prompts_are_answered_like_the_ones_they_replaced"
WAKEUP = "status_440_the_phone_hears_of_every_session_that_begins_to_wait"
COMMAND = "status_440_a_command_of_the_cli_itself_is_not_a_conversation"
STOPPED = "status_440_a_stopped_turn_is_over_at_once_and_is_no_news"
PANE = "status_440_a_poll_knows_the_pane_of_the_agent_and_when_it_has_left"
TARGET = "status_440_what_is_sent_goes_to_the_pane_of_the_agent"
REPLY = "status_440_a_reply_answers_the_question_it_was_written_for"
COMPOSER = "status_440_a_message_waits_for_the_composer"
KEPT = "status_440_what_did_not_go_is_told_and_kept"
ASKED = "status_440_a_codex_turn_is_told_by_what_was_asked"
OUTSIDE = "status_440_a_codex_server_from_outside_operon_reports_too"
CALLER = "status_440_a_command_is_known_by_its_conversation"
OPENCODE = "status_440_opencode_tells_what_it_is_doing"
BELIEVED = "status_440_opencode_is_believed_over_its_screen"
PLUGGED = "status_440_the_opencode_plugin_leaves_the_others_alone"

TESTS = [
    TRUST, WAKEUP, COMMAND, STOPPED, PANE, TARGET, REPLY, COMPOSER, KEPT, ASKED, OUTSIDE,
    CALLER, OPENCODE, BELIEVED, PLUGGED,
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MUTATIONS = {
    # What the screens say.
    "the-new-trust-prompt-is-not-known": (
        TMUX,
        '    ("trust this folder?", "2026-12-30"),\n',
        '    ("trust this folder ?", "2026-12-30"),\n',
        TRUST,
    ),
    "an-order-at-the-head-of-a-prompt-is-a-command": (
        TMUX,
        "next.starts_with('-') || topic && COMMAND_ACTIONS.contains(next)",
        "true || topic && COMMAND_ACTIONS.contains(next)",
        COMMAND,
    ),
    "a-turn-stopped-before-it-was-shown-is-over": (
        HOOKS,
        "if screen == ScreenState::Stopped && status.shown && !status.background =>",
        "if screen == ScreenState::Stopped && !status.background =>",
        STOPPED,
    ),
    "a-stopped-turn-is-announced": (
        ACTIVITY,
        "        screen != ScreenState::Stopped || *notice != ActivityNotice::Finished\n",
        "        screen != ScreenState::Stopped || *notice == ActivityNotice::Finished\n",
        STOPPED,
    ),
    "a-message-goes-into-what-covers-the-composer": (
        ACTIVITY,
        "(!only_scrolled_back(agent, screen)).then_some(Withheld::Covered),",
        "(only_scrolled_back(agent, screen)).then_some(Withheld::Covered),",
        COMPOSER,
    ),
    # Which pane is the agent's.
    "a-poll-without-an-answer-forgets-the-pane": (
        OBSERVER,
        "                reading.pane = pane_before.filter(still);\n",
        "                reading.pane = pane_before.filter(still).and(None);\n",
        PANE,
    ),
    "a-shell-the-agent-left-behind-is-not-told": (
        OBSERVER,
        "front.filter(told).filter(|_| reading.split)",
        "front.filter(told).filter(|_| live.len() > 1)",
        PANE,
    ),
    "what-is-sent-goes-to-the-pane-in-front": (
        SESSIONS,
        "Some(Some(pane)) => pane_target(&session.tmux_name, pane),",
        "Some(Some(_)) => session.tmux_name.clone(),",
        TARGET,
    ),
    # A line for an agent that asks.
    "a-line-confirms-the-choice-under-the-cursor": (
        PHONE,
        "        None if open_menu(rows).is_none() && open_yes_no(agent, rows).is_some() => Ok(typed()),",
        "        None if !rows.is_empty() => Ok(typed()),",
        REPLY,
    ),
    "a-reply-that-did-not-go-is-lost": (
        ROOT / "src/app/waiting_reply.rs",
        "        if draft.is_empty() {\n            *draft = text;\n        }\n",
        "        drop((draft, text));\n",
        KEPT,
    ),
    # Whose turn it is.
    "a-turn-is-not-told-by-its-prompt": (
        SESSIONS,
        "            asked.retain(|id| self.shows_prompt(*id, &turn.prompt));\n",
        "            asked.retain(|id| self.shows_prompt(*id, &turn.prompt) && false);\n",
        ASKED,
    ),
    "a-conversation-outside-operon-takes-the-session": (
        SESSIONS,
        "                ([], [id]) if !outside => Some(*id),\n",
        "                ([], [id]) if !outside || true => Some(*id),\n",
        OUTSIDE,
    ),
    "a-command-goes-by-the-name-of-the-servers-pane": (
        CONTROL,
        "    (!another).then_some(named)\n",
        "    (!another || true).then_some(named)\n",
        CALLER,
    ),
    "the-phone-hears-only-of-another-session": (
        ROOT / "src/remote/ui.rs",
        "            .any(|(id, since)| told.get(id) != Some(since));\n",
        "            .any(|(id, _)| !told.contains_key(id));\n",
        WAKEUP,
    ),
    # OpenCode.
    "a-compact-is-the-end-of-a-turn": (
        PLUGIN,
        'ended = answered ? "Stop" : undefined',
        'ended = "Stop"',
        OPENCODE,
    ),
    "the-end-is-told-before-it-is-known-how": (
        PLUGIN,
        'if (now.event === "Idle" && !settled) {',
        'if (now.event === "Idle" && settled === null) {',
        OPENCODE,
    ),
    "the-screen-overrules-the-plugin": (
        HOOKS,
        "    if agent == CliProvider::OpenCode.agent() && !quiet {\n",
        "    if agent == CliProvider::OpenCode.agent() && !quiet && false {\n",
        BELIEVED,
    ),
    "a-state-said-again-is-announced": (
        SESSIONS,
        "notice.filter(|_| !repeated)",
        "notice.filter(|_| !repeated || true)",
        BELIEVED,
    ),
    "an-account-of-opencode-has-no-plugin": (
        HOOKS,
        'account.path.join("config/opencode")',
        "account.path.clone()",
        PLUGGED,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
