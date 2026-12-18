#!/usr/bin/env python3
"""Change 363's mutation sweep: a run's tmux server is its own, cargo starts
the suite through the script that has a watcher waiting to release it, and each
of the script's releases is guarded. The runner and its rules are
scripts/mutation_sweep.py.

CI has no tmux. There the guards that start a real server return early, and a
mutation only they catch would read as uncaught, so those are swept where tmux
exists and the six that need none are swept everywhere.
"""
import atexit
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = [
    "suite_tmux_363_the_suite_runs_under_the_script_that_releases_its_server",
    "suite_tmux_363_the_suites_server_inherits_no_operon_session_from_its_shell",
    "suite_tmux_363_a_run_ends_with_its_server_and_every_session_released",
    "suite_tmux_363_the_next_run_releases_a_dead_runs_server_and_no_live_ones",
    "suite_tmux_363_a_run_killed_with_its_whole_group_still_releases_its_server",
    "suite_tmux_363_agents_are_told_to_try_tmux_through_the_script",
]

# The sweep's runs get a socket directory of their own. One mutation makes the
# script release servers whose runs are alive, and in the directory every
# checkout shares that would be another worktree's suite, mid-run. Under /tmp
# because a socket's path may be 104 bytes and no longer.
SOCKETS = tempfile.mkdtemp(prefix="operon-363-", dir="/tmp")
atexit.register(shutil.rmtree, SOCKETS, True)

# `--config`, because cargo looks for .cargo/config.toml from the directory it
# is run in, and this runs from anywhere.
#
# The second check asks the script directly. The script is what cargo runs the
# suite through, so one that reported a failing command as passing would report
# the suite that says so as passing too: no test inside the suite can catch it.
SCRIPT = ROOT / "scripts/suite-tmux.sh"
CHECKS = [
    [
        "env",
        f"TMUX_TMPDIR={SOCKETS}",
        "cargo",
        "test",
        "--locked",
        "--config",
        str(ROOT / ".cargo/config.toml"),
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ],
    ["env", f"TMUX_TMPDIR={SOCKETS}", "sh", "-c", '! bash "$1" false', "sh", str(SCRIPT)],
]

TMUX = ROOT / "src/tmux.rs"
CONFIG = ROOT / ".cargo/config.toml"
AGENTS = ROOT / "AGENTS.md"

MUTATIONS = {
    "every-run-shares-one-server-again": (
        TMUX,
        '    given.unwrap_or_else(|| format!("operon_suite_{pid}"))',
        '    given.filter(|_| pid == 0).unwrap_or_else(|| "operon_suite".to_owned())',
    ),
    "cargo-starts-the-suite-without-the-script": (
        CONFIG,
        'runner = "scripts/suite-tmux.sh"\n',
        "",
    ),
    "the-suites-server-inherits-the-shells-operon-session": (
        TMUX,
        "            command.env_remove(key);",
        "            let _ = key;",
    ),
    "agents-may-start-a-server-of-any-name": (
        AGENTS,
        " Never start a server with a bare `tmux -L <name>`.",
        "",
    ),
    "nothing-waits-to-release-the-runs-server": (
        SCRIPT,
        """perl -MPOSIX -e 'defined(my $pid = fork) or exit 1; exit 0 if $pid; setsid(); exec @ARGV or exit 127' \\
  bash "$here/suite-tmux.sh" --watch "$$" </dev/null >/dev/null 2>&1 ||
  { echo "suite-tmux: 解放の見張りを起動できないので実行しません" >&2; exit 1; }
""",
        "",
    ),
    "a-failing-run-is-reported-as-passing": (
        SCRIPT,
        'exec "$@"\n# operon: end of scripts/suite-tmux.sh',
        '"$@"\nexit 0\n# operon: end of scripts/suite-tmux.sh',
    ),
}

if shutil.which("tmux"):
    MUTATIONS.update(
        {
            "a-finished-run-keeps-its-server": (
                SCRIPT,
                '  release "$prefix$2"\n',
                "",
            ),
            "a-dead-runs-server-is-never-released": (
                SCRIPT,
                'sweep\n[ "$#" -gt 0 ] || exit 0\n',
                '[ "$#" -gt 0 ] || exit 0\n',
            ),
            "a-live-runs-server-is-released-too": (
                SCRIPT,
                '    kill -0 "$pid" 2>/dev/null && continue\n',
                "",
            ),
            "the-watcher-dies-with-the-runs-process-group": (
                SCRIPT,
                " setsid();",
                "",
            ),
        }
    )

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
