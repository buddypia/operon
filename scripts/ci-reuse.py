#!/usr/bin/env python3
"""Which tests does this CI run still owe? Change 388.

Of the 655 push runs between 2026-10-22 and 2026-12-22, 81 of 451 on a branch added nothing but
change records to code CI had passed, and 154 of 204 on main had the very tree their branch had
passed with. Each ran the whole suite again, and on a branch every recorded sweep as well. This finds
the earlier run that already answered, and .github/workflows/ci.yml runs what is left.

    python3 scripts/ci-reuse.py           decide, in CI, from GITHUB_*, CACHE_HIT and `gh api`
    python3 scripts/ci-reuse.py --skips   the libtest arguments of a run that reuses the suite

ci.yml takes both the decision and the skip list from the copy main held before the push, so a branch
that breaks or widens this file is judged by the one before it, and so is the push that lands it.

What it writes to $GITHUB_OUTPUT. A step that finds nothing there runs everything, so a crash, a
timeout and an undecided question all end in the full run. The workflow that reads it may be an older
branch's, so a line that is to mean something else needs another name:

    suite=reused       the whole suite passed on a tree with the same files outside docs/sdlc/changes/
    records=reused     and with the same files inside it: there is nothing left to test
    verified=<commit>  the run that also ran every obligation recorded at <commit>;
                       scripts/run-obligations.sh skips those that have not changed since

WHAT IS COMPARED. Whole listings of two trees, never a list of changed files: a merge that brings code
in, a file moved out of docs/sdlc/changes/ and an amended commit all show up as another tree. The
workflow, the lock file, the toolchain and this script are in that listing too, so a change to any of
them runs everything. The runner's own compiler is not, and the cache is keyed on it: a cache that did
not match exactly (CACHE_HIT) runs everything, and that full run also fills it for the runs after.

WHICH RUN COUNTS. A push run of ci.yml, in this repository, on that very commit, whose test job
ended in success, and no other run of ci.yml on it, however started, whose test job failed or is
still to come. The rest of the run is not asked: every run repeats the other jobs, and they turn red
for what is no verdict on the tests, such as a runner that never came. A cancelled test job is left
aside: a newer push, a person or a missing runner stopped it. One that had failed before its run was
cancelled is a failure all the same. The run may itself have
reused an earlier one: its files outside the records were the same, so what it reused holds here as
well. A run started by hand (workflow_dispatch) reuses nothing and is no evidence: that is how to ask
for the whole suite. When it fails, no commit further back is asked either: the code is the same
there.
"""
import datetime
import json
import os
import subprocess
import sys

RECORDS = "docs/sdlc/changes/"
WORKFLOW = ".github/workflows/ci.yml"
# The job there that holds everything the outputs above speak of.
TEST_JOB = "clippy / test suite / obligations"
MAIN = "main"
# How far back to look: a branch pushes a handful of record-only commits in a row, not twenty.
MAX_COMMITS = 20
# The runner image changes about once a week, and everything on it but the compiler goes unseen here.
# This bounds one step back: the run it finds may itself have reused an older one. The weekly scan
# (scheduled-scan.yml) reuses nothing.
MAX_AGE = datetime.timedelta(days=7)

# Slow tests that never look at this checkout's docs/sdlc/changes/. Each was read before it was
# listed: it works on a fixture of its own or on no file at all. A run that reuses the suite leaves
# these out and runs every other test, so a test nobody listed is run, not missed. They are two
# fifths of the suite's time. `the_tests_a_records_run_leaves_out_exist` in src/tests.rs holds the
# names to real tests.
NOT_ABOUT_RECORDS = """
    a_bundle_test_pause_nobody_releases_ends_and_rolls_back
    a_change_is_recorded_verified_and_closed_in_the_commits_of_its_work
    a_command_that_exits_while_its_output_is_held_still_answers
    a_landing_is_judged_as_the_merge_it_makes
    a_plain_push_to_origin_is_not_asked_about
    a_scrub_may_edit_closed_records_only_to_lose_a_listed_name
    a_timeout_reaches_what_the_command_started
    backlog_346_product_map_renders_hostile_strings_without_injecting_dom
    backlog_claim_keeps_an_item_someone_may_still_work_on
    change_receipt_stops_git_on_stream_overflow_and_deadline
    knowledge_map_lays_out_the_largest_base_in_time
    map_server_cuts_a_request_that_dribbles_past_five_seconds
    model_check_a_restored_layout_is_whole_for_every_tree_and_share
    model_check_a_saved_workspace_is_refused_unless_panes_are_the_groups
    perf_knowledge_pipeline
    perf_syntax_theme_cache
    test_dock_move_keeps_every_shown_panel_on_screen
    test_session_file_tree_adversarial_rapid_switching_stress
    the_merge_gate_waits_for_ci_and_falls_back_to_the_local_suite
    the_mutation_sweep_template_ends_a_run_that_will_not_finish
    the_review_gate_lets_a_record_land_after_its_branch_took_main_in_again
    the_review_gate_refuses_what_it_says_it_refuses
    the_review_gate_refuses_what_it_says_it_refuses_after_a_landing
    the_review_gate_refuses_what_it_says_it_refuses_by_route_and_base
    the_review_gate_refuses_what_it_says_it_refuses_from_a_checkout_without_it
    the_review_gate_refuses_what_it_says_it_refuses_through_git
    the_review_gate_refuses_what_it_says_it_refuses_when_a_table_is_lowered
    the_stop_gate_refuses_a_branch_carrying_an_unjudged_commit
    verify_app_run_presses_again_when_a_press_changed_nothing
""".split()


class Doubt(Exception):
    """Something could not be established, so the run repeats everything."""


def answer_of(*command):
    """What a command printed; anything but a clean exit in time is a doubt."""
    # The objects as they are, not as refs/replace or a graft file shows them.
    environment = dict(os.environ, GIT_NO_REPLACE_OBJECTS="1", GIT_GRAFT_FILE="/dev/null", GIT_ADVICE="0")
    done = subprocess.run(command, env=environment, capture_output=True, text=True, timeout=30)
    if done.returncode != 0:
        raise Doubt(f"{' '.join(command[:3])}: {done.stderr.strip()[-200:] or done.returncode}")
    return done.stdout


def outside_records(commit):
    """The mode, object and path of every file of `commit` that is not a change record."""
    listing = answer_of("git", "ls-tree", "-r", "-z", "--full-tree", commit).split("\0")
    return [entry for entry in listing if entry and not entry.split("\t", 1)[1].startswith(RECORDS)]


def same_code(head):
    """`head` and the ancestors that differ from it in nothing but records, nearest first."""
    wanted = outside_records(head)
    line, waiting, seen = [], [head], set()
    while waiting and len(line) < MAX_COMMITS:
        commit = waiting.pop(0)
        if commit in seen:
            continue
        seen.add(commit)
        if outside_records(commit) == wanted:
            line.append(commit)
            waiting += answer_of("git", "rev-parse", f"{commit}^@").split()
    return line


def whole_list(name, path):
    """The list `name` in one answer of GitHub's API, or a doubt when it is only the first page."""
    answer = json.loads(answer_of("gh", "api", path))
    if answer["total_count"] != len(answer[name]):
        raise Doubt(f"{path} が {answer['total_count']} 件のうち {len(answer[name])} 件しか届きません")
    return answer[name]


def tests_ended(run, repository):
    """How the test job of a run ended: `success`, `cancelled` for no verdict, or anything else."""
    if run["status"] != "completed":
        return run["status"]
    if run["conclusion"] == "success":
        return "success"
    jobs = whole_list("jobs", f"repos/{repository}/actions/runs/{run['id']}/jobs?per_page=100")
    ended = next((job["conclusion"] for job in jobs if job["name"] == TEST_JOB), "missing")
    # A run cancelled while it waited lists no test job, or one that was skipped.
    never_ran = run["conclusion"] == "cancelled" and ended in ("missing", "skipped")
    return "cancelled" if never_ran else ended


def passed_runs(commit, repository, this_run, now):
    """The other push runs on `commit`, if there are any and no run of the workflow speaks against it."""
    runs = whole_list(
        "workflow_runs", f"repos/{repository}/actions/workflows/ci.yml/runs?head_sha={commit}&per_page=100")
    for run in runs:
        about = [run["head_sha"], run["path"],
                 run["repository"]["full_name"], run["head_repository"]["full_name"]]
        if about != [commit, WORKFLOW, repository, repository]:
            raise Doubt(f"聞いていない実行が返りました: {about}")
    ended = [(run, tests_ended(run, repository)) for run in runs if run["id"] != this_run]
    against = [run for run, how in ended if how not in ("success", "cancelled")]
    for run in against:
        if run["status"] == "completed" and run["event"] != "push":
            raise Doubt(f"{commit[:12]} で手で始めた全テストが通っていません: {run['html_url']}")
    if against:
        return []
    pushes = [run for run, how in ended if how == "success" and run["event"] == "push"]
    for run in pushes:
        if now - datetime.datetime.strptime(run["created_at"], "%Y-%m-%dT%H:%M:%S%z") > MAX_AGE:
            return []
    return pushes


def decide(environment, now):
    """The outputs of this run, and the lines that say why. No outputs: everything runs."""
    if environment["GITHUB_EVENT_NAME"] != "push":
        raise Doubt("push で始まった実行ではありません")
    if environment.get("CACHE_HIT") != "true":
        raise Doubt("この lock・toolchain・runner のキャッシュがまだありません")
    head = answer_of("git", "rev-parse", "HEAD").strip()
    if head != environment["GITHUB_SHA"]:
        raise Doubt(f"checkout が {head[:12]} で、この実行の commit ではありません")
    if answer_of("git", "rev-parse", "--is-shallow-repository").strip() != "false":
        raise Doubt("履歴が途中までしかありません")

    line = same_code(head)
    tree = {commit: answer_of("git", "rev-parse", f"{commit}^{{tree}}") for commit in line}
    asked = {}

    def runs(commit):
        if commit not in asked:
            asked[commit] = passed_runs(
                commit, environment["GITHUB_REPOSITORY"], int(environment["GITHUB_RUN_ID"]), now)
        return asked[commit]

    same_tree = next((commit for commit in line if tree[commit] == tree[head] and runs(commit)), None)
    suite = same_tree or next((commit for commit in line if runs(commit)), None)
    if suite is None:
        raise Doubt(f"{RECORDS} 以外が同じで CI を通った commit が、手前の {len(line)} 件にありません")
    outputs = {"suite": "reused"}
    why = [f"全テストは {suite[:12]} の結果を使います（{RECORDS} 以外のファイルがすべて同じ）: {runs(suite)[0]['html_url']}"]
    if same_tree:
        outputs["records"] = "reused"
        why.append("記録も含めて同じ木なので、記録を読むテストも繰り返しません。")
    else:
        why.append("記録が違うので、記録を読まないと確かめてある遅いテスト以外は、この commit で実行します。")
    if environment["GITHUB_REF"] != f"refs/heads/{MAIN}":
        # Only a run on a branch runs obligations, so a run of main proves nothing about them.
        on_branch = ((commit, run) for commit in line for run in runs(commit) if run["head_branch"] != MAIN)
        commit, run = next(on_branch, (None, None))
        if commit:
            outputs["verified"] = commit
            why.append(f"検証記録は {commit[:12]} から変わったものだけを実行します: {run['html_url']}")
    return outputs, why


def main():
    if sys.argv[1:] == ["--skips"]:
        print(" ".join(f"--skip tests::{name}" for name in NOT_ABOUT_RECORDS))
        return
    if sys.argv[1:]:
        sys.exit("usage: ci-reuse.py [--skips]")
    try:
        outputs, why = decide(os.environ, datetime.datetime.now(datetime.timezone.utc))
    except Exception as doubt:  # whatever went wrong, the answer is the same
        outputs, why = {}, [f"すべて実行します: {doubt if isinstance(doubt, Doubt) else repr(doubt)[:300]}"]
    print("\n".join(why))
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        summary.write("### この実行が確かめる範囲\n" + "".join(f"- {line}\n" for line in why))
    # Last, and in one write: half an answer must not be read as one.
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write("".join(f"{name}={value}\n" for name, value in outputs.items()))


if __name__ == "__main__":
    main()
