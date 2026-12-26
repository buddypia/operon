#!/usr/bin/env python3
"""What the tests of change 400 must notice. The runner is scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

PUBLIC = "outside_400_a_tracked_file_names_no_person_machine_or_account"
ASKED = "outside_400_a_commit_and_the_change_check_ask_what_may_be_public"
RERUN = "outside_400_only_a_run_without_a_runner_is_started_again"
WAIT = "outside_400_the_ci_wait_goes_on_when_there_was_no_runner"
RELEASE = "outside_400_a_release_is_the_app_ci_built_for_its_tag"
UNIVERSAL = "outside_400_the_universal_app_is_built_for_every_mac_it_says"
WORKFLOWS = "outside_400_the_workflows_serve_a_fork_without_trusting_it"
SETTINGS = "outside_400_nobodys_own_settings_are_shared"
LANDED = "outside_400_a_landed_record_is_judged_again_only_with_its_evidence"
TESTS = [PUBLIC, ASKED, RERUN, WAIT, RELEASE, UNIVERSAL, WORKFLOWS, SETTINGS, LANDED]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

CHECK = ROOT / "scripts/check-public.py"
AGAIN = ROOT / "scripts/rerun-unstarted.py"
PUBLISH = ROOT / "scripts/publish-release.sh"
PACKAGE = ROOT / "scripts/package-macos.sh"
OBLIGATIONS = ROOT / "scripts/run-obligations.sh"
MUTATIONS = {
    "a-home-folder-is-let-through": (CHECK, "    for found in HOME.finditer(text):", "    for found in ():", PUBLIC),
    "a-private-word-is-let-through": (CHECK, "    if private:", "    if False:", PUBLIC),
    "the-commit-gate-does-not-ask": (
        ROOT / ".claude/hooks/gate-commit.sh", "if [ -f scripts/check-public.py ]; then", "if false; then", ASKED),
    "the-change-check-does-not-ask": (
        ROOT / "scripts/change.py", '"scripts/check-public.py")\n    if status:',
        '"scripts/check-public.py")\n    if False:', ASKED),
    "a-job-that-failed-is-run-again": (AGAIN, "    if ran or not unfinished:", "    if not unfinished:", RERUN),
    "an-older-commit-is-run-again": (AGAIN, '    if tips != [run["head_sha"]]:', "    if not tips:", RERUN),
    "it-is-run-again-without-end": (AGAIN, '    if run["run_attempt"] >= ATTEMPTS:', "    if False:", RERUN),
    "the-wait-gives-up-on-a-run-it-restarted": (
        ROOT / "scripts/wait-ci.sh", '  [ "$again" -eq 0 ] && { sleep "$poll"; continue; }\n', "", WAIT),
    "a-tag-may-name-another-version": (PUBLISH, '[ "$tag" = "v$version" ] ||', "true ||", RELEASE),
    "a-commit-off-main-is-released": (
        PUBLISH, 'git merge-base --is-ancestor "$commit" refs/remotes/origin/main ||', "true ||", RELEASE),
    "the-app-of-another-commit-is-released": (
        PUBLISH, "if built != (commit, version):", "if False:", RELEASE),
    "a-dry-run-publishes": (PUBLISH, 'if [ "$dry_run" -eq 1 ]; then', "if false; then", RELEASE),
    "the-app-needs-the-runners-macos": (
        PACKAGE, '  export MACOSX_DEPLOYMENT_TARGET="$minimum_macos"\n', "", UNIVERSAL),
    "the-app-is-linked-without-clangs-runtime": (
        PACKAGE, ' -- -C "link-arg=$clang_runtime"', "", UNIVERSAL),
    "a-strangers-code-gets-our-token": (
        ROOT / ".github/workflows/outside-pr.yml", "  pull_request:\n", "  pull_request_target:\n", WORKFLOWS),
    "ci-does-not-ask": (
        ROOT / ".github/workflows/ci.yml", "        run: python3 scripts/check-public.py\n",
        "        run: true\n", WORKFLOWS),
    "one-persons-language-is-shared": (
        ROOT / ".claude/settings.json", '{\n  "hooks"', '{\n  "language": "japanese",\n  "hooks"', SETTINGS),
    "one-persons-bundle-id-is-shared": (
        ROOT / "ios/project.yml", "        CODE_SIGN_STYLE: Automatic\n",
        "        CODE_SIGN_STYLE: Automatic\n        PRODUCT_BUNDLE_IDENTIFIER: dev.operon.remote\n", SETTINGS),
    "a-name-taken-out-runs-old-evidence": (OBLIGATIONS, "([^/]+\\.md|(state|review)", "((state|review)", LANDED),
    "a-changed-sweep-is-not-run": (OBLIGATIONS, "([^/]+\\.md|(state|review)", "([^/]+\\.(md|py)|(state|review)", LANDED),
    "a-changed-claim-is-not-run": (OBLIGATIONS, "([^/]+\\.md|(state|review)", "([^/]+\\.md|(state|review|verification)", LANDED),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
