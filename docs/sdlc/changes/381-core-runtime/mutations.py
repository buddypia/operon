"""Change 381's mutation sweep: each mutation undoes one rule of the core
runtime and must turn its test red.

The tests that talk to a tmux server return at once where there is no tmux, as
on the CI runner, and nothing they guard could be caught there. Their mutations
run only where tmux is on the PATH, and with them those that the runner has no time
left for.
"""

import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = [
    "runtime_381_an_old_server_gets_no_control_client",
    "runtime_381_when_a_reading_stands",
    "runtime_381_history_grows_as_tmux_grew_it",
    "runtime_381_a_flood_leaves_the_reader_where_they_were",
    "runtime_381_a_colour_stops_at_the_end_of_its_row",
    "runtime_381_ctrl_with_a_mark_has_a_name_tmux_knows",
    "runtime_381_no_character_is_read_in_two",
    "runtime_381_the_find_bar_is_inside_the_pane",
    "runtime_381_the_find_bar_leaves_the_grid_alone",
    "text_input_381_",
]
APP = ROOT / "src/app.rs"
TMUX = ROOT / "src/tmux.rs"
CONNECTION = ROOT / "src/tmux/connection.rs"
OBSERVER = ROOT / "src/tmux/observer.rs"
ENGINE = ROOT / "src/terminal/engine.rs"
MANAGER = ROOT / "src/terminal/manager.rs"
RENDER = ROOT / "src/terminal/render.rs"
INPUT = ROOT / "src/text_input.rs"
PANE = ROOT / "src/ui/terminal.rs"
RELAUNCH = ROOT / "src/app/relaunch.rs"
OUTPUT = ROOT / "src/app/terminal_output.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
MUTATIONS = {
    "an-old-server-is-connected-to": (
        CONNECTION,
        "        .is_some_and(|version| version >= first)\n",
        "        .is_some_and(|version| version >= (2, first.1))\n",
    ),
    "a-reading-of-the-same-second-stands": (
        OBSERVER,
        "            && mark.last_output.is_some_and(|at| at < self.at)\n",
        "            && mark.last_output.is_some()\n",
    ),
    "histories-that-do-not-meet-are-joined": (
        ENGINE,
        "                same_cells(row, &self.term.grid()[history_line(collected + index)])\n",
        "                index < known.len() || row.len() > 0\n",
    ),
    "a-flood-moves-the-reader": (
        ENGINE,
        "        if self.history_size() <= theirs {\n            self.trim_history();\n        }\n",
        "",
    ),
    "the-reader-is-put-where-the-counts-say": (
        ENGINE,
        "            .find(|at| is_at(*at))\n",
        "            .find(|at| is_at(*at) || true)\n",
    ),
    "the-find-bar-hides-the-last-rows": (
        RENDER,
        "    kept.map_or(too_high, |row| too_high.min(row as f32 * cell_height))\n",
        "    kept.map_or(0.0, |_| 0.0)\n",
    ),
    "a-colour-runs-into-the-next-row": (
        ENGINE,
        "        self.feed(b\"\\r\\n\");\n        self.term.grid_mut().cursor.template.bg = background;\n",
        "        self.term.grid_mut().cursor.template.bg = background;\n        self.feed(b\"\\r\\n\");\n",
    ),
    "ctrl-slash-has-no-name": (
        PANE,
        '            egui::Key::Slash | egui::Key::Minus => Some("/"),\n',
        "",
    ),
    "a-character-is-read-in-two": (
        MANAGER,
        "bytes.split_at(whole_input(bytes, room));\n",
        "bytes.split_at(room.min(bytes.len()));\n",
    ),
    "a-composition-moves-on-with-the-keyboard": (
        INPUT,
        "        if (moved || interrupt || owner.is_none()) && self.events.is_empty() {\n",
        "        if (interrupt || owner.is_none()) && self.events.is_empty() && !moved {\n",
    ),
}
if shutil.which("tmux"):
    TESTS += [
        "runtime_381_a_lost_connection_types_nothing_twice",
        "runtime_381_nobody_stays_in_the_connections_session",
        "runtime_381_what_opens_in_the_connections_session_moves_on",
        "runtime_381_where_a_client_is_sent_on_to",
        "runtime_381_a_line_cut_short_says_nothing",
        "runtime_381_a_poll_without_an_answer_changes_nothing",
        "runtime_381_a_paste_outlives_its_pane",
        "runtime_381_quitting_does_not_wait_for_stuck_input",
        "runtime_381_quitting_waits_for_input_on_its_way",
        "runtime_381_typing_keeps_its_order_from_pane_to_pane",
        "runtime_381_no_text_is_too_long_for_tmux",
        "runtime_381_a_bare_usage_reader_is_put_right",
        "runtime_381_a_script_can_be_started_while_it_is_written_again",
        "runtime_381_a_hung_session_is_ended_off_the_frame",
        "runtime_381_a_paste_at_once_is_one_paste",
        "runtime_381_any_prefix_is_a_key",
        "runtime_381_claude_starts_the_hook_itself",
        "runtime_381_only_a_claude_known_to_take_args_gets_them",
        "runtime_381_every_key_reaches_the_program",
        "runtime_381_the_find_bar_follows_a_scrolled_pane_at_its_limit",
        "runtime_381_the_oldest_claude_on_the_path_decides",
    ]
    MUTATIONS |= {
        "the-find-bar-takes-no-room": (
            OUTPUT,
            "            2.0 * SPACE_XS + ui.spacing().item_spacing.y + CONTROL_HEIGHT_SMALL\n",
            "            0.0 * CONTROL_HEIGHT_SMALL\n",
        ),
        "the-find-bar-hides-the-caret": (
            RENDER,
            "    kept.map_or(too_high, |row| too_high.min(row as f32 * cell_height))\n",
            "    kept.map_or(too_high, |_| too_high)\n",
        ),
        "a-drop-overtakes-what-is-half-typed": (
            OUTPUT,
                "        self.send_what_is_half_typed();\n        if",
            "        if",
        ),
        "a-lost-send-is-sent-again": (
            CONNECTION,
            "            Asked::Lost if request.repeatable => None,\n",
            "            Asked::Lost if request.repeatable || timeout > Duration::ZERO => None,\n",
        ),
        "a-long-text-is-refused": (
            CONNECTION,
            "const COMMAND_LINE_BYTES: usize = 16_000;\n",
            "const COMMAND_LINE_BYTES: usize = usize::MAX;\n",
        ),
        "too-many-keys-are-refused": (
            CONNECTION,
            "const COMMAND_LINE_ARGUMENTS: usize = 1_000;\n",
            "const COMMAND_LINE_ARGUMENTS: usize = usize::MAX;\n",
        ),
        "a-poll-restores-a-session-being-ended": (
            APP,
            "            if self.session_launch_running(id) || self.hung_session_ending(id) {\n",
            "            if self.session_launch_running(id) {\n",
        ),
        "a-session-being-ended-is-restored-twice": (
            RELAUNCH,
            "        } else if self.hung_session_ending(session_id) {\n",
            "        } else if session_id.is_nil() {\n",
        ),
        "an-unsure-send-is-called-lost": (
            CONNECTION,
            "操作が届いたか確認できませんでした。",
            "操作は届きませんでした。",
        ),
        "a-person-with-nowhere-to-go-stays": (
            CONNECTION,
            "                None => self.tell(&[\"detach-client\", \"-t\", client])?,\n",
            "                None => self.tell(&[\"list-clients\"])?,\n",
        ),
        "nobody-is-sent-on": (
            CONNECTION,
            "        clients.retain(|[control, ..]| control != \"1\");\n",
            "        clients.retain(|[control, ..]| control == \"2\");\n",
        ),
        "whoever-steps-on-is-turned-back": (
            CONNECTION,
            "    let on = if left == next {\n        previous\n",
            "    let on = if left == next {\n        next\n",
        ),
        "a-stray-window-ends-with-the-connection": (
            CONNECTION,
            "        panes.retain(|[own, ..]| own != \"1\");\n",
            "        panes.clear();\n",
        ),
        "a-line-cut-short-is-a-session-gone": (
            TMUX,
            "                failed: Some(TmuxState::Unknown),\n            };\n        };\n",
            "                failed: None,\n            };\n        };\n",
        ),
        "a-poll-without-an-answer-is-an-answer": (
            OBSERVER,
            "    if panes.is_no_answer() {\n",
            "    if panes.is_no_answer() && sessions.is_empty() {\n",
        ),
        "a-paste-is-cut-with-its-pane": (
            MANAGER,
            "            while self.writing.recv_timeout(PTY_INPUT_STALL_LIMIT).is_ok() {}\n",
            "            let _ = (&self.writing, PTY_INPUT_STALL_LIMIT);\n",
        ),
        "quitting-cuts-what-is-getting-there": (
            MANAGER,
            "        *link.got_on_at() = Instant::now();\n        // One untaken sign",
            "        // One untaken sign",
        ),
        "quitting-waits-for-stuck-input": (
            MANAGER,
            "            release.wait_at_exit();\n",
            "            release.wait();\n            let _ = Release::wait_at_exit;\n",
        ),
        "a-prefix-is-swallowed": (
            MANAGER,
            "            let passed_on = [typed.as_slice(), &sends].concat();\n",
            "            let passed_on = [typed.as_slice(), &sends[..0]].concat();\n",
        ),
        "a-prefix-stays-off": (
            MANAGER,
            "        for arguments in &self.link.keys.to_put_back {\n",
            "        for arguments in self.link.keys.to_put_back.iter().take(0) {\n",
        ),
        "a-prefix-left-off-is-everybodys": (
            MANAGER,
            "            .filter(|(_, was)| !was.is_empty())\n",
            "            .filter(|(_, was)| was.len() > 99)\n",
        ),
        "a-key-overtakes-the-one-before-it": (
            MANAGER,
            "                        let _ = pane.input.send(PaneInput::After(sent));\n",
            "                        drop(sent);\n",
        ),
        "enter-comes-before-the-client-is-ready": (
            MANAGER,
            "wait_until(is_over, || link.output_epoch.load(Ordering::Acquire) > 0);\n",
            "wait_until(is_over, || link.output_epoch.load(Ordering::Acquire) < 1);\n",
        ),
        "escape-waits-in-tmux": (
            ENGINE,
            "        egui::Key::Escape => Some(encode_csi_u(27, egui::Modifiers::NONE)),\n",
            "        egui::Key::Escape => Some(vec![0x1b]),\n",
        ),
        "claude-starts-a-shell-for-the-hook": (
            HOOKS,
            "            let command = if takes_args {\n",
            "            let command = if takes_args && event.is_empty() {\n",
        ),
        "the-event-stays-with-the-first-script": (
            HOOKS,
            "  export {HOOK_EVENT_ENV}=\"$1\"\n",
            "  {HOOK_EVENT_ENV}=\"$1\"\n",
        ),
        "an-old-claude-is-given-args": (
            HOOKS,
            "    version.is_some_and(|version| version >= CLAUDE_HOOK_ARGS_SINCE)\n",
            "    version.is_none_or(|version| version >= CLAUDE_HOOK_ARGS_SINCE)\n",
        ),
        "one-new-claude-is-enough": (
            HOOKS,
            "    found.peek().is_some() && found.all(|program| claude_takes_hook_args(&program))\n",
            "    found.peek().is_some() && found.any(|program| claude_takes_hook_args(&program))\n",
        ),
        "a-persons-line-is-taken-for-an-old-entry": (
            HOOKS,
            "        Some(command) if command == statusline_command(script) => StatusLineSlot::Ours,\n",
            "        Some(command) if command.contains(&statusline_command(script)) => StatusLineSlot::Ours,\n",
        ),
        "a-quoted-reader-is-somebody-elses": (
            HOOKS,
            "        Some(command) if command == statusline_command(script) => StatusLineSlot::Ours,\n",
            "",
        ),
        "a-bare-usage-reader-stays-bare": (
            HOOKS,
            "        settings[\"statusLine\"][\"command\"] = statusline_command(script).into();\n",
            "        settings[\"statusLine\"][\"command\"] = script.display().to_string().into();\n",
        ),
        "a-script-lands-before-it-can-be-started": (
            HOOKS,
            "        |file| {\n"
            "            file.set_permissions(fs::Permissions::from_mode(0o755))?;\n"
            "            file.sync_all()\n"
            "        },\n"
            "        |directory| directory.sync_all(),\n"
            "    )?\n"
            "    .accept_best_effort_dir_sync();\n",
            "        |file| file.sync_all(),\n"
            "        |directory| directory.sync_all(),\n"
            "    )?\n"
            "    .accept_best_effort_dir_sync();\n"
            "    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;\n",
        ),
        "a-match-stays-where-the-text-was": (
            OUTPUT,
            "            (engine.id(), engine.content_generation())\n",
            "            (engine.id(), engine.history_size() as u64)\n",
        ),
    }
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
