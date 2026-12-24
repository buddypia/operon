#!/usr/bin/env bash
# Run a CI step's script as GitHub's own bash would, keeping what it prints in
# $SUITE_LOG as well. Change 386.
#
#   shell: bash scripts/run-logged.sh {0}
#
# So the suite's step stays the plain `run: cargo test --locked`, with nothing
# after it that could swallow a failure, and scripts/run-obligations.sh can read
# which tests passed. The step's exit status is this one's: `pipefail`, and tee
# is the only other command.
set -uo pipefail
[ "$#" -eq 1 ] && [ -n "${SUITE_LOG:-}" ] ||
  { echo "usage: SUITE_LOG=<file> run-logged.sh <script>" >&2; exit 2; }
bash --noprofile --norc -eo pipefail "$1" 2>&1 | tee "$SUITE_LOG"
# operon: end of scripts/run-logged.sh
