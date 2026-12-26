#!/bin/bash
# PreToolUse(Edit|Write): the stage boundary, enforced rather than requested.
#
# Change 008 introduced the orchestrator's data — docs/sdlc/routes.yaml,
# docs/sdlc/risk.yaml, docs/sdlc/templates/state.yaml — and its readiness script,
# and wired none of it to anything that could refuse. `scripts/check-readiness.sh`
# was called by its own test and nothing else; `risk.yaml`'s `paused` tier was
# read by nobody. Prose in AGENTS.md is a promise, a hook is a gate. Tables
# without a hook
# leave compliance to good intentions: they carry the vocabulary, not the
# mechanism.
#
# So this refuses an edit to src/ when the change in flight has not passed the
# gate that stage 3 is supposed to sit behind.
#
# It stays quiet unless the pipeline is actually in use: with no in-flight change
# directory there is nothing to check, and a one-line fix is not meant to have
# one. That is deliberate — a gate that fires on every edit in a repository where
# most edits are small is a gate that gets switched off.
#
#   OPERON_SKIP_STAGE_GATE=1   proceed anyway (say why in the report)
set -uo pipefail
export GIT_NO_REPLACE_OBJECTS=1
export GIT_GRAFT_FILE=/dev/null
# The graft deprecation hint git 2.56 prints on every call; scripts/check-review.sh.
export GIT_ADVICE=0

# This runs before every Edit and Write, and only a `.rs` file is judged, so a
# payload that names none leaves here, before a process is started (change 388).
# JSON puts a quote after the name, and a \u can be any letter; a match decides
# nothing, it only reads on. `read` takes a pipe one byte at a time, so it takes
# the first part and `cat` the rest of a long one.
IFS= read -r -d '' -n 20000 payload && payload+=$(cat)
case $payload in
  *.rs\"* | *\\u*) ;;
  *) exit 0 ;;
esac
[ "${OPERON_SKIP_STAGE_GATE:-0}" = "1" ] && exit 0

{
  IFS= read -r -d '' path
  IFS= read -r -d '' running_in
} < <(printf '%s' "$payload" | jq -j '
  (.tool_input.file_path // .tool_input.TargetFile // .toolCall.args.TargetFile // .toolCall.args.file_path // ""),
  "\u0000",
  (.tool_input.Cwd // .toolCall.args.Cwd // .cwd // .session.cwd // .workspacePaths[0] // ""),
  "\u0000"')
case $path in *.rs) ;; *) exit 0 ;; esac

unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
# The nearest directory above the file that exists, by its real name: the file,
# or the directory it goes into, may not be there yet.
started_in=$PWD
probe_dir=""
case $path in /*) probe_dir=${path%/*} probe_dir=${probe_dir:-/} ;; esac
while [ -n "$probe_dir" ] && [ "$probe_dir" != "/" ] && [ ! -d "$probe_dir" ]; do
  probe_dir=${probe_dir%/*}
  probe_dir=${probe_dir:-/}
done
target_dir=$probe_dir
if [ -n "$probe_dir" ] && [ -d "$probe_dir" ]; then
  if cd -P -- "$probe_dir" 2>/dev/null; then
    path="$PWD/${path#"$probe_dir/"}"
    target_dir=$PWD
  fi
else
  target_dir=${running_in:-${CLAUDE_PROJECT_DIR:-.}}
fi
working_tree=$(cd -- "$target_dir" 2>/dev/null && git rev-parse --show-toplevel 2>/dev/null)
if [ -z "$working_tree" ] && [ -n "$running_in" ] && [ -d "$running_in" ]; then
  working_tree=$(cd -- "$running_in" 2>/dev/null && pwd -P)
fi
cd -P -- "${working_tree:-${CLAUDE_PROJECT_DIR:-$started_in}}" || exit 0
relative=${path#"$PWD/"}

# Only source edits are gated. The artifacts, the harness, and the documents are
# how a change gets itself *to* stage 3; gating those would deadlock the pipeline
# against itself.
case "$relative" in
  src/*.rs | src/*/*.rs) ;;
  *) exit 0 ;;
esac

block() {
  printf 'Edit blocked at the stage boundary: %s\n\n%s\n' "$1" "$2" >&2
  exit 2
}

# The value of the first `  <key>: "<value>"` line of a file, in `value`. Every
# process here is waited for before each edit of a source file, so what bash can
# read itself it does.
value=""
field() {
  local line
  value=""
  while IFS= read -r line || [ -n "$line" ]; do
    case $line in
      "  $2: \""*\")
        value=${line#"  $2: \""}
        value=${value%\"}
        return
        ;;
    esac
  done < "$1"
}

# --- which change is in flight? -------------------------------------------------
#
# Scoped to the change directories touched in this worktree/branch against
# refs/heads/main (matching gate-stop.sh), so a record another change left open
# never shadows the change in flight. Thirty did until change 202 closed them;
# gate-merge.sh now refuses a landing while any record on the branch is open.

if forked_from=$(git merge-base refs/heads/main HEAD 2>/dev/null); then
  in_play=$(
    {
      git diff -z --no-renames --name-only HEAD -- docs/sdlc/changes 2>/dev/null
      git ls-files -z --others --exclude-standard -- docs/sdlc/changes 2>/dev/null
      git diff -z --no-renames --name-only "$forked_from" HEAD -- docs/sdlc/changes 2>/dev/null
    } | perl -0 -ne '$c{$1} = 1 if m|^docs/sdlc/changes/([^/]*)/|; END { print map { "$_\n" } sort keys %c }'
  )
  candidates=""
  for dir_name in $in_play; do
    candidates="$candidates docs/sdlc/changes/$dir_name/state.yaml"
  done
else
  candidates=$(ls -r docs/sdlc/changes/*/state.yaml 2>/dev/null || true)
fi

in_flight=""
for state_file in $candidates; do
  [ -f "$state_file" ] || continue
  field "$state_file" status
  case $value in
    planning | ready | in-progress | reviewing | awaiting-user | blocked | failed)
      in_flight=$state_file
      in_flight_status=$value
      break
      ;;
  esac
done
[ -z "$in_flight" ] && exit 0

change=${in_flight%/*}
case "$in_flight_status" in
  awaiting-user | blocked | failed)
    block "$change has status \`$in_flight_status\`" \
"This change is currently parked at \`$in_flight_status\`. Resolve the blocker or user question and set \`status: \"in-progress\"\` in $change/state.yaml before editing source files."
    ;;
esac
field "$in_flight" route; route=$value
field "$in_flight" readiness; readiness=$value
field "$in_flight" screen; screen=$value
field "$in_flight" risk; risk=$value

# --- gate 1: the readiness verdict (for routes with a design stage) -------------

route_stages=""
if [ -f docs/sdlc/routes.yaml ] && [ -n "$route" ]; then
  field docs/sdlc/routes.yaml "$route"
  route_stages=${value%% *}
fi
case ",${route_stages:-design}," in
  *,design,*)
    case "$readiness" in
      go | conditional) ;;
      *)
        block "$change has readiness \`$readiness\`" \
"Stage 3 sits behind the readiness gate, and this change has not passed it.

  bash scripts/check-readiness.sh --record $change

It writes the verdict into $change/state.yaml. A No-Go is fixed in the plan or the
spec — answering a document problem in the implementation is what the gate exists
to prevent."
        ;;
    esac
    ;;
esac

# --- gate 2: the screen, when the change paints ---------------------------------

if [ "$screen" = "pending" ]; then
  block "$change has screen \`pending\`" \
"This change touches a surface docs/sdlc/risk.yaml marks \`screen yes\`, so its
screen is agreed before its code. Present a layout at a realistic width with the
Japanese strings and empty/error states, write it as screen.md, and record the
answer, which also sets \`screen\` in $change/state.yaml:

  python3 scripts/change.py approve --person \"<their words>\" --surface screen"
fi

# --- gate 3: the change classified the surface it is editing --------------------
#
# risk.yaml says what a surface is worth; state.yaml says what this change thinks
# it is doing. When those disagree the state is wrong, and every autonomy decision
# downstream was made against the wrong tier.

matched_tier=""
matched_surface=""
row='^  ([a-z-]+): "(.*)"'
while IFS= read -r line || [ -n "$line" ]; do
  [[ $line =~ $row ]] || continue
  surface=${BASH_REMATCH[1]}
  tuple=${BASH_REMATCH[2]}
  set -f
  set -- $tuple
  set +f
  tier=$1
  paths=$4
  IFS=',' read -ra candidates <<<"$paths"
  for candidate in "${candidates[@]}"; do
    case "$relative" in
      "$candidate" | "$candidate"/*)
        # high beats medium beats low; take the worst match.
        case "$tier" in
          high) matched_tier=high; matched_surface=$surface ;;
          medium) [ "$matched_tier" = high ] || { matched_tier=medium; matched_surface=$surface; } ;;
          low) [ -n "$matched_tier" ] || { matched_tier=low; matched_surface=$surface; } ;;
        esac
        ;;
    esac
  done
done < docs/sdlc/risk.yaml

if [ -n "$matched_tier" ] && [ "$matched_tier" != "$risk" ]; then
  # Only a *lower* recorded tier is a problem. A change that classified itself
  # higher than the file it is touching is being careful, not wrong.
  worse=0
  case "$matched_tier:$risk" in
    high:medium | high:low | medium:low) worse=1 ;;
  esac
  if [ "$worse" -eq 1 ]; then
    block "$relative is on the \`$matched_surface\` surface (\`$matched_tier\`), and $change records \`risk: $risk\`" \
"docs/sdlc/risk.yaml classifies this file higher than the change classifies
itself, so every autonomy decision made so far was made against the wrong tier.

Set \`risk: $matched_tier\` in $change/state.yaml, and take the autonomy that tier
allows — \`paused\` means stop and ask before editing, and record
\`status: awaiting-user\` while you wait."
  fi
fi

exit 0
