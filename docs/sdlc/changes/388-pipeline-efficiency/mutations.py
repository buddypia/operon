#!/usr/bin/env python3
"""The mutation sweep of change 388: one way to break each thing the plan's Goal claims, and one
sentence the CI log owes its reader. The runner is scripts/mutation_sweep.py, and its header holds the
seven rules every sweep keeps. Its line in verification.yaml is `empirical-mutation`, and CI runs it.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. Every mutation below names the one of these
#    that guards it, and is judged by that one alone.
STOP = "the_stop_gate_judges_everything_when_its_list_of_passes_cannot_be_read"
LANDING = "a_pushed_commit_does_not_supply_the_gate_that_judges_the_push"
LANDED = "what_landed_on_origin_main_is_not_judged_again"
EARLY = "an_unsafe_early_in_a_long_diff_is_seen_by_a_grep_that_stops_there"
LONG = "a_command_ahead_of_a_long_text_is_seen_by_a_grep_that_stops_there"
SILENT = "a_call_that_holds_nothing_judged_leaves_each_guard_without_a_process"
TEXT_ONLY = "a_push_that_is_only_text_passes_until_something_can_run_it"
TRUNK = "the_trunk_guard_refuses"
ANOTHER = "a_worktree_of_another_session_can_be_read_but_not_worked_in"
LOOP = "a_loop_is_followed_round_after_round"
OTHER_RUN = "a_failed_run_of_any_event_keeps_a_commit_from_being_reused"
RECORDS = "a_push_of_records_reuses_the_run_of_the_code_below_it"
NEW_CODE = "code_ci_has_not_seen_runs_the_whole_suite"
HELD = "an_obligation_runs_again_when_what_it_is_about_changed"
CHANGE = "a_change_is_recorded_verified_and_closed_in_the_commits_of_its_work"
WORDS = "an_approval_line_is_written_only_from_words_a_person_said"
SEED = "seed_target_takes_the_checkout_that_built_the_most_for_the_new_worktree"
PRUNE = "prune_target_removes_the_object_files_of_replaced_builds"
NOT_COMPILED = "a_mutant_that_does_not_compile_is_not_a_catch"
NAMED = "a_mutation_that_names_its_test_is_judged_by_that_test_alone"
SERVED = "map_serves_a_fresh_page_on_loopback_and_stops"
DECISIONS = "decisions_388"
PLACES = "find_code_388_the_likeliest_places_come_first"
PUBLISHED = "find_code_388_only_what_is_published_is_sent"
TESTS = [STOP, LANDING, LANDED, EARLY, LONG, SILENT, TEXT_ONLY, TRUNK, ANOTHER, LOOP, OTHER_RUN, RECORDS,
         NEW_CODE, HELD, CHANGE, WORDS, SEED, PRUNE, NOT_COMPILED, NAMED, SERVED, DECISIONS, PLACES, PUBLISHED]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK.
MUTATIONS = {
    "a-list-nobody-could-read-passes-every-commit": (
        ROOT / ".claude/hooks/gate-stop.sh",
        """        unpassed=$(printf '%s\\n' "$commits" | grep -vxFf "$judged")
""",
        """        unpassed=$(printf '%s\\n' "$commits" | grep -vxFf "$judged"; true)
""",
        STOP),
    "a-pushed-commit-brings-the-gate-that-judges-the-push": (
        ROOT / "scripts/check-landing.sh",
        'ask "$2" "the main before this push" "$landing"',
        'ask "$landing" "the main before this push" "$landing"',
        LANDING),
    "what-landed-is-judged-again": (
        ROOT / ".githooks/reference-transaction",
        " refs/heads refs/remotes/origin/main 2>/dev/null | awk",
        " refs/heads 2>/dev/null | awk",
        LANDED),
    "every-remote-branch-vouches-for-its-commits": (
        ROOT / ".githooks/reference-transaction",
        " refs/heads refs/remotes/origin/main 2>/dev/null | awk",
        " refs/heads refs/remotes 2>/dev/null | awk",
        LANDED),
    "a-match-that-cut-git-off-is-no-match": (
        ROOT / "scripts/check-review.sh",
        '''    "0 0" | "141 0") return 0 ;;
''',
        '''    "0 0") return 0 ;;
    "141 0") return 1 ;;
''',
        EARLY),
    "a-long-text-hides-the-command-before-it": (
        ROOT / ".claude/hooks/guard-bash.sh",
        """if grep -E "$push_named" <<<"$command" >/dev/null \\
  || grep -E "$push_named" <<<"$words" >/dev/null \\
""",
        """if printf '%s' "$command" | grep -E "$push_named" >/dev/null \\
  || printf '%s' "$words" | grep -E "$push_named" >/dev/null \\
""",
        LONG),
    "a-guard-with-nothing-to-judge-goes-on": (
        ROOT / ".claude/hooks/guard-bash.sh",
        "  *) exit 0 ;;\nesac\n\ncommand=",
        "  *) ;;\nesac\n\ncommand=",
        SILENT),
    "a-body-that-bash-ends-early-hides-what-follows-it": (
        ROOT / ".claude/hooks/guard-bash.sh",
        "      else if (nested && index(line, stop) == 1) { lost = 1; exit }\n",
        "",
        TEXT_ONLY),
    "one-command-that-only-reads-excuses-the-call": (
        ROOT / ".cli/hooks/worktree-session-owner-guard.mjs",
        "segs.every(isHarmless)",
        "segs.some(isHarmless)",
        ANOTHER),
    "only-the-first-round-of-a-loop-is-followed": (
        ROOT / ".cli/lib/bash-segments.mjs",
        "        dirs = this.loopStarts(i, shell, dirs);\n",
        "",
        LOOP),
    "a-delimiter-in-a-character-class-ends-the-pattern": (
        ROOT / ".cli/hooks/worktree-policy-guard.mjs",
        "|\\[[.:=])",
        "|\\[[.=])",
        TRUNK),
    "a-forced-redirect-is-a-pipe": (
        ROOT / ".cli/lib/bash-segments.mjs",
        "    if (this.text[i - 1] === '>' && !this.afterEscape()) {",
        "    if (false) {",
        TRUNK),
    "a-failed-run-started-by-hand-goes-unseen": (
        ROOT / "scripts/ci-reuse.py",
        '        if run["status"] == "completed" and run["event"] != "push":',
        "        if False:",
        OTHER_RUN),
    "a-run-whose-tests-failed-counts-as-passed": (
        ROOT / "scripts/ci-reuse.py",
        'return "cancelled" if never_ran else ended',
        'return "success"',
        OTHER_RUN),
    "a-cancelled-run-hides-the-tests-that-failed-in-it": (
        ROOT / "scripts/ci-reuse.py",
        '    if run["conclusion"] == "success":\n        return "success"\n',
        '    if run["conclusion"] in ("success", "cancelled"):\n        return run["conclusion"]\n',
        OTHER_RUN),
    "only-the-names-of-the-files-are-compared": (
        ROOT / "scripts/ci-reuse.py",
        "return [entry for entry in listing if",
        'return [entry.split("\\t", 1)[1] for entry in listing if',
        NEW_CODE),
    "the-log-does-not-say-which-run-it-relies-on": (
        ROOT / "scripts/ci-reuse.py",
        "（{RECORDS} 以外のファイルがすべて同じ）: {runs(suite)[0]['html_url']}\"]",
        '（{RECORDS} 以外のファイルがすべて同じ）"]',
        RECORDS),
    "what-held-for-other-code-is-not-run-again": (
        ROOT / "scripts/run-obligations.sh",
        '[ "$(code_of "$verified")" != "$(code_of HEAD)" ]; then',
        "false; then",
        HELD),
    "a-red-obligation-still-writes-the-digest": (
        ROOT / "scripts/change.py",
        "    if ran.returncode:\n",
        "    if ran.returncode == 99:\n",
        CHANGE),
    "a-placeholder-counts-as-a-persons-words": (
        ROOT / "scripts/change.py",
        ' or re.fullmatch(r"<.*>", words)',
        "",
        WORDS),
    "a-target-in-the-middle-of-a-build-is-copied": (
        ROOT / "scripts/seed-target.sh",
        "LOCK_SH | LOCK_NB) ? 0 : 1",
        "LOCK_SH | LOCK_NB) ? 0 : 0",
        SEED),
    "the-object-files-in-use-go-too": (
        ROOT / "scripts/prune-target.sh",
        "run in linked { named = 1; next }",
        "run in linked { named = 1 }",
        PRUNE),
    "a-mutant-that-does-not-compile-is-no-failure": (
        ROOT / "scripts/mutation_sweep.py",
        "            failures.append(name)\n            if verdict == GREEN:\n",
        "            if verdict == GREEN:\n                failures.append(name)\n",
        NOT_COMPILED),
    "a-catch-by-any-test-will-do": (
        ROOT / "scripts/mutation_sweep.py",
        "run_checks(judges[name])",
        "run_checks(CHECKS)",
        NAMED),
    "the-map-asks-for-the-name-of-its-address": (
        ROOT / "scripts/change-map.py",
        "        def server_bind(self):",
        "        def server_bind_unused(self):",
        SERVED),
    "an-unsure-answer-is-a-yes": (
        ROOT / "scripts/decisions.py",
        "if value <= self.low else UNKNOWN",
        'if value <= self.low else "yes"',
        DECISIONS),
    "a-text-that-holds-a-key-is-sent": (
        ROOT / "scripts/decisions.py",
        "        if any(map(SECRET.search,",
        "        if False and any(map(SECRET.search,",
        DECISIONS),
    "the-least-likely-place-comes-first": (
        ROOT / "scripts/find-code.py",
        "key=lambda row: -1 if row[0] is None else row[0], reverse=True)",
        "key=lambda row: 2 if row[0] is None else row[0])",
        PLACES),
    "what-nobody-published-is-sent": (
        ROOT / "scripts/find-code.py",
        'git("merge-base", "HEAD", "refs/remotes/origin/main")',
        'git("rev-parse", "HEAD")',
        PUBLISHED),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
