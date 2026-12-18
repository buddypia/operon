#!/usr/bin/env bash
# Run a command with a tmux server of its own, and release that server and
# every pty its sessions hold once the command is gone. Change 363.
#
#   scripts/suite-tmux.sh command [args...]   the server lives as long as it does
#   scripts/suite-tmux.sh                     only release what dead runs left
#
# The server is `tmux -L "$OPERON_SUITE_TMUX_SOCKET"`, exported to the command:
# `operon_suite_<pid of the command>`. `.cargo/config.toml` names this file as
# cargo's runner, so every `cargo test` goes through it with nothing to
# remember, and `tmux_command` in src/tmux.rs reads the name in the test build.
# A session trying tmux by hand uses the same server the same way:
#
#   bash scripts/suite-tmux.sh sh -c 'tmux -L "$OPERON_SUITE_TMUX_SOCKET" new-session -d cat; …'
#
# Why: the suite used one `-L operon_suite` server that every run in every
# worktree shared and none owned. Tests that start sessions from a background
# task and never end them, a test that panicked before its `kill_tmux_session`,
# a run that was interrupted or timed out — each left sessions there, and the
# server, a daemon in no run's process group, outlived them all: 23 days, until
# it held 340 of the machine's 511 ptys and nothing could open a terminal. It
# could not simply be killed at the end of a run either, because a run in
# another worktree was using it.
#
# The command is exec'd, so its exit status and its signals are its own and
# nothing here stands between a failing suite and whoever asked: a line after
# it that lost the status would turn every gate green. The release is therefore
# a watcher, started first, in a session of its own — `kill -9` of the run's
# whole process group, which is how scripts/run-bounded.sh and a mutation sweep
# end a hung run, does not reach it. It waits for the command's pid to be gone
# and kills the server.
#
# And should the watcher itself be killed, every start releases each
# `operon_suite_<pid>` whose pid is gone. A server whose owner is alive is
# another run's, and is left alone.
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
prefix=operon_suite_
sockets="${TMUX_TMPDIR:-/tmp}/tmux-$(id -u)"

# A tmux that stopped answering must not hold the release: the call is bounded,
# and whatever still runs on the socket afterwards is killed by name. The name
# is one run's, so the pattern matches that run's tmux and no other.
release() {
  bash "$here/run-bounded.sh" 5 tmux -L "$1" kill-server >/dev/null 2>&1
  pkill -KILL -f -- "-L $1( |\$)" >/dev/null 2>&1
  rm -f "$sockets/$1"
}

sweep() {
  local path name pid
  for path in "$sockets/$prefix"*; do
    [ -S "$path" ] || continue
    name=${path##*/}
    pid=${name#"$prefix"}
    case "$pid" in '' | *[!0-9]*) continue ;; esac
    kill -0 "$pid" 2>/dev/null && continue
    release "$name"
  done
}

# The watcher: `--watch <pid>`, started below and by nothing else.
if [ "${1:-}" = --watch ]; then
  while kill -0 "$2" 2>/dev/null; do sleep 0.2; done
  release "$prefix$2"
  exit 0
fi

# `cargo run`: the application names no server of the suite's — only the test
# build does — and may run for days, so it gets no watcher.
[ "$(basename "${1:-}")" != operon ] || exec "$@"

sweep
[ "$#" -gt 0 ] || exit 0

export OPERON_SUITE_TMUX_SOCKET="$prefix$$"
perl -MPOSIX -e 'defined(my $pid = fork) or exit 1; exit 0 if $pid; setsid(); exec @ARGV or exit 127' \
  bash "$here/suite-tmux.sh" --watch "$$" </dev/null >/dev/null 2>&1 ||
  { echo "suite-tmux: 解放の見張りを起動できないので実行しません" >&2; exit 1; }
exec "$@"
# operon: end of scripts/suite-tmux.sh
