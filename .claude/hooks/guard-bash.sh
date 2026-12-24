#!/bin/bash
# PreToolUse(Bash): the approval gates. Stage 5 Play 2 of the AI-native SDLC —
# an agent may act right up to a gate and may not pass it.
#
# `deny` is for commands that destroy a record no rerun can rebuild. `ask` is for
# a boundary whose answer is outside this working directory. Every decision
# explains itself, because a block with no reason gets worked around.
#
# The release boundary used to be an `ask` too, putting three questions to a
# person that are all facts about the tree at that instant. Change 032 replaced
# the questions with the checks: scripts/check-release-preconditions.sh
# establishes them, and only its silence produces `allow`. The `ask` is still
# here, and is what a failed check falls back to.
set -uo pipefail

# This runs before every Bash call, so a payload that can hold nothing judged
# below leaves here, before a process is started: 14 of them took a second on a
# busy machine, and the 20-second limit, past which the command runs unjudged, was
# reached 158 times in two weeks (change 388). The patterns are what JSON leaves
# of each rule's words: a quote is \" in it, a backslash \\, a newline \n, and a
# \u can be any letter. `push` may have quotes, backslashes and line ends between
# its letters, because the rule below reads it so. Each pattern is wider than its
# rule; a match decides nothing, it only reads on. `read` returns 0 only at a NUL
# byte, and `cat` then takes the rest.
#
# Every grep below that only answers reads a here-string. GNU grep stops at its
# first match when it prints to /dev/null, and under `pipefail` the pipe it cut
# read as no match: on Linux a push ahead of a long text was none (change 388).
IFS= read -r -d '' payload && payload+=$(cat)
case $payload in
  *push* | *pus[\'\\]* | *pu[\'\\]*) ;;
  *p[\'\\]u* | *p[\'\\][\'\"\\]u* | *p[\'\\][\'\"\\][\'\"\\]*) ;;
  *'git tag'* | *'git '[\$\`\'\\\ ]* | *'git '[![:ascii:]]* | *git[\\]* | *git[![:ascii:]]*) ;;
  *'gh release'* | *replace-macos-bundle.sh* | *Operon.app* | *operon-package.lockfile*) ;;
  *\\u*) ;;
  *) exit 0 ;;
esac

command=$(printf '%s' "$payload" | jq -r '.tool_input.command // empty')
[ -z "$command" ] && exit 0

# Most calls name nothing this guard decides, and answering them took some
# twenty forks each (change 385). Every decision below needs one of the words in
# the first `case`, or `push` once quotes and backslashes fall away. A line
# joined by a backslash, or a long command (bash 3.2 takes seconds to rewrite
# one), goes the whole way.
if [ "${#command}" -le 4000 ]; then
  case "$command" in
    *git* | *'gh release'* | *replace-macos-bundle.sh* | *.operon-package.lockfile* | */Applications/Operon.app* | *\\$'\n'*) ;;
    *)
      bare=${command//[\\\"\']/}
      case "$bare" in *push*) ;; *) exit 0 ;; esac
      ;;
  esac
fi

decide() {
  jq -n --arg decision "$1" --arg reason "$2" '{
    hookSpecificOutput: {
      hookEventName: "PreToolUse",
      permissionDecision: $decision,
      permissionDecisionReason: $reason
    }
  }'
  exit 0
}

has() {
  case $command in
    *"$1"*) return 0 ;;
  esac
  return 1
}

# --- deny: records a rerun cannot rebuild ------------------------------------

# Where the repository of this script is; only the rules that need it ask.
repository() { cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd; }

if has '.operon-package.lockfile' && grep -E '\brm\b' <<<"$command" >/dev/null; then
  decide deny "Never delete dist/.operon-package.lockfile; find the packaging run that holds it: \`pgrep -f package-macos.sh\`. It is an advisory flock the kernel releases on exit or crash, so a leftover file means another packaging run is live."
fi

if has '/Applications/Operon.app' && grep -E '\brm\b' <<<"$command" >/dev/null; then
  root=$(repository)
  decide deny "Never rm /Applications/Operon.app; swap it: \`bash scripts/replace-macos-bundle.sh $root/dist/Operon.app /Applications/Operon.app $root/dist/Operon.previous.app\`. Replacing the installed app is a transaction that script owns, and it keeps a recoverable backup; rm leaves the user with no app and nothing to roll back to."
fi

# --- the release gate: checked, and only asked when the check cannot pass ------
#
# The script exits 0 only when all four conditions hold, and prints the failed one
# otherwise. Its output becomes the reason either way, so the transcript records
# what was established rather than merely that something was.

if has 'replace-macos-bundle.sh'; then
  root=$(repository)
  if verdict=$(bash "$root/scripts/check-release-preconditions.sh" "$command" 2>&1); then
    decide allow "Release gate — $verdict"
  fi
  decide ask "Release gate — this swaps this project's production bundle, /Applications/Operon.app, and it may not proceed until the release preconditions hold. $verdict"
fi

# --- ask: boundaries outside this working directory ---------------------------

if has 'gh release'; then
  decide ask "Release gate — a GitHub release is published to users and cannot be quietly withdrawn. Confirm the tag points at a tree that passed the three gates, and that the attached bundle is the verified dist/Operon.app."
fi

# A plain push of one branch to origin is how a change reaches CI, which runs the
# suite the merge into main waits for (change 128), so it is part of landing and
# not a question. Plain means the whole command is that push and nothing else:
# no force, no `+` or `:` refspec, no second command. `-q` only quiets it.
# The branch word starts with a letter or digit, so `git push origin --force`,
# `-f` or `--mirror` — options git reads after the remote too — are not a branch.
#
# Two spellings of that same push pass with it (change 388), because what runs is
# still one push the guard has read whole. `git -C <path>` in front, when the path
# is a literal one and a checkout of this repository, whose `origin` is the same.
# And output handling after it: `2>&1`, then `cat`, `head`, `tail` or `grep` with
# one literal pattern, which read what the push prints, name no file, and change
# nothing before it runs. A pipe into any other program is still refused.
#
# A person is asked only about a push they can read whole: one line that is a
# lone `git push` with no shell syntax in it, whose destination or refspec is a
# decision — a force, a refspec, another remote. Anything else that names a
# push is refused with the form that runs, and the session reruns it alone
# (changes 182, 183): joined, redirected, piped elsewhere, aimed at another
# repository, with the remote and branch left implicit, or only text in a search.
# Nothing refused runs, so a force joined to a commit still reaches a person, as
# the lone push the session reruns; and the plain form's guarantee, that nothing
# the guard has not read runs with the push, holds.
#
# A push is `git`, then `push`, with any whitespace between. Once an option
# follows `git` (`-C dir`, `-c k=v`, `--no-pager`), any later word `push` on the
# line counts: an option's argument is a shell word, and no pattern reads every
# spelling of one (`-c a="b c"`, `-c a=$(echo b c)`), so the gate does not try,
# and a `git -C dir stash push` is refused with the push. A quote
# may end the word, so `bash -c "git push"` is one. It is read twice: as written,
# and as the shell hands git its words — a backslash-newline joined, quotes and
# backslashes dropped — so `"git" push`, `git pu""sh` and `git -C a\ b push`
# are pushes too. What the guard cannot read, because the shell computes it when
# the command runs, counts as a push: a git subcommand that is an expansion
# (`git $P`, `git $(echo push)`), always; a program that is one (`$G push`,
# `"$x" push`), an alias (`-c alias.p=push`, in any case) or an expansion after
# git's options (`git -C $W $P`), whenever `push` appears — so `git -C "$W"
# status`, the commonest such line in this repository's sessions, runs. A push
# run from a script file is not read: the gate catches a session's slip, not a
# session set on getting round it.
git_head='(^|[^[:alnum:]_-])git[[:space:]]+(-.*[[:space:]])?'
push_named="$git_head"'push([^[:alnum:]_-]|$)'
computed_subcommand='(^|[^[:alnum:]_-])git[[:space:]]+["'\'']?[$`]'
push_word='(^|[^[:alnum:]_-])push([^[:alnum:]_-]|$)'
computed='(^|[;&|(]|\$\()[[:space:]]*([A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*[[:space:]]+)*["'\'']?[$`]|[Aa][Ll][Ii][Aa][Ss]\.|(^|[^[:alnum:]_-])git[[:space:]]+-.*[$`]'
lone_push='^git push( [A-Za-z0-9._/:+=@^~-]+)*$'
plain_push='^git push( (-u|--set-upstream|-q|--quiet))* origin [A-Za-z0-9][A-Za-z0-9._/-]*$'
implicit_push='^git push( (-u|--set-upstream|-q|--quiet))*( origin)?$'
read_output='( 2>&1)?( ?\| ?(cat|(head|tail)( -n ?[0-9]+| -[0-9]+)?|grep( -[EFinvwxoc]+| -[ABCm] ?[0-9]+)* ([A-Za-z0-9._/:][A-Za-z0-9._/:-]*|'\''[^'\'']*'\''|"[^"$`\\]*")))*$'
handled_push="^git( -C /[A-Za-z0-9._/@+-]*)?${plain_push#^git}"
handled_push="${handled_push%\$}$read_output"
# The longest command the two readers below take on: 300 KB cost one of them 13 s.
longest_read=65536

# Whether the directory is a checkout of the repository this script is in.
own_checkout() (
  unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_COMMON_DIR GIT_PREFIX
  this=$(git -C "$(repository)" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)
  [ -n "$this" ] &&
    [ "$this" = "$(git -C "$1" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" ]
)

# The push that was asked for, as the command to run instead, or nothing when it
# cannot be handed back as one. The session runs it where it stands. So it is a
# command of its line, not words in a search, a quote, a comment or a heredoc, and nothing
# before it moved it but a `-C` into a checkout of this repository: those share
# their branches, but not HEAD.
asked_push() {
  [ ${#command} -le "$longest_read" ] || return 0
  local word='[A-Za-z0-9._/:+=@^~-]+'
  local shape="^(.*[;&|(] ?)?git( -C $word)?( push( $word)* origin( $word)+) ?([;&|)<>])"
  local moved='(^|[^[:alnum:]_-])(cd|pushd|popd)([^[:alnum:]_-]|$)|GIT_[A-Z_]+=|<<|["'\''`#]'
  [[ $(printf '%s\n' "${1:-$command}" | awk '{ gsub(/[ \t]+/, " "); sub(/^ /, ""); printf "%s;", $0 }' |
    sed -E "s/'[^']*'|\"([^\"\\]|\\\\.)*\"/%/g") =~ $shape ]] || return 0
  local before=${BASH_REMATCH[1]} directory=${BASH_REMATCH[2]# -C } push=git${BASH_REMATCH[3]}
  # The number in ` 2>&1` was read as one more word.
  case ${BASH_REMATCH[6]} in
    [\<\>]) push=${push% [0-9]} ;;
  esac
  [[ $push =~ $implicit_push ]] && return 0
  [[ $before =~ $moved ]] && return 0
  if [ -n "$directory" ]; then
    case $push in
      *HEAD*) return 0 ;;
    esac
    own_checkout "$directory" || return 0
  fi
  printf '%s' "$push"
}

# A push that is only text is not a push (change 388). Of the command this prints
# what runs: "text" when nothing in it can run what it says — every program only
# writes or shows text, `cat > f <<'EOF'` or `git commit -m "…"`, and every word
# is literal — or else "runs" and the command without the heredoc bodies that no
# shell reads. A body is left out only behind a quoted delimiter, where the shell
# expands nothing, when the program it feeds takes it as data or as its own
# language, and when no shell, launcher or script is run beside it that could be
# handed it. In doubt — a quote that does not close, a comment or a substitution
# before the operator, a second operator on its line, more text than this hook
# has time for — it fails, and the whole command is judged, as it was.
what_runs() {
  [ ${#command} -le "$longest_read" ] || return 1
  printf '%s\n' "$command" | awk '
    function shown(s, quoted) { gsub(quoted, "~", s); return s }
    function doubtful(s) { return s ~ /["\047`\\#(]|<<|[$]~/ }
    BEGIN {
      word = "\\\\(.|\n)|\047[^\047]*\047|\"([^\"\\\\$`]|\\\\(.|\n)"
      literal = word ")*\""
      expanded = word "|[$][A-Za-z0-9_])*\""
    }
    body {
      line = $0
      if (tabs) sub(/^\t+/, "", line)
      if (line == stop) { body = 0; closing = nested }
      # Inside `$(`, bash also ends the body at `EOF)`, and what follows runs.
      else if (nested && index(line, stop) == 1) { lost = 1; exit }
      next
    }
    {
      line = $0
      if (closing) {
        if (!sub(/^[ \t]*[)]"/, "", line)) { lost = 1; exit }
        line = held "\"\"" line
        closing = 0
      }
      at = index(line, "<<")
      if (!at) { kept = kept line "\n"; next }
      before = substr(line, 1, at - 1)
      after = substr(line, at)
      if (!match(after, /^<<-?[ \t]*("[A-Za-z0-9_]+"|\047[A-Za-z0-9_]+\047)/)) { lost = 1; exit }
      stop = substr(after, 1, RLENGTH)
      after = substr(after, RLENGTH + 1)
      tabs = (stop ~ /^<<-/)
      gsub(/^<<-?[ \t]*|["\047]/, "", stop)
      nested = (after == "" && sub(/"[$][(]cat[ \t]*$/, "", before))
      feeds = shown(kept before, expanded)
      if (doubtful(feeds) || doubtful(shown(after, expanded)) || after ~ /^[^ \t;&|<>]/) { lost = 1; exit }
      sub(/^(.|\n)*[;&|\n]/, "", feeds)
      if (feeds !~ (nested ? "^[ \t]*(git|gh|echo|printf)[ \t]" : "^[ \t]*(/usr/bin/|/opt/homebrew/bin/)?(cat|tee|git|gh|python3|node)([ \t]|$)")) { lost = 1; exit }
      body = 1
      if (nested) held = before
      else kept = kept before after "\n"
    }
    END {
      if (lost || body || closing) exit 1
      flat = shown(kept, literal)
      gsub(/\t/, " ", flat)
      any = "[A-Za-z0-9._/:=@%+,^~-]+"
      path = "[A-Za-z0-9._/:=@%+,-]+"
      tool = "((cat|ls|wc|head|tail|echo|printf|git( +-C +" any "| +--no-pager)* +(add|commit|status|log|diff|show))( +" any "| *2>&1| *[0-9]?>>? *" path ")*|(tee|mkdir|cd)( +" path "| *2>&1| *[0-9]?>>? *" path ")*)"
      if (flat ~ ("^[ \n]*(" tool " *(;|&&|[|][|]?|\n)[ \n]*)+$") && tolower(flat) !~ /[.]git(hooks|config|attributes)?[^a-z0-9_.-]/ && kept !~ /printf[ \t\047"\\]+-[\047"\\]*v/) { print "text"; exit }
      bare = kept
      gsub(/["\047\\]/, "", bare)
      if (tolower(bare) !~ /(>|tee)[^\n;&|]*scripts\//) gsub(/bash scripts\/[A-Za-z0-9._-]+/, "true", bare)
      gsub(/(^|[;&|(\n])[ \t]*\/(usr\/|opt\/homebrew\/)?bin\//, ";", bare)
      if (bare ~ /(^|[^A-Za-z0-9_.-])((ba|z|da|k|c|tc|fi)?sh|eval|xargs|ssh|sudo|env|nohup|nice|g?timeout|caffeinate|chmod|osascript|crontab|tmux)([^A-Za-z0-9_.\/-]|$)/) exit 1
      if (bare ~ /(^|[;&|({!\n]|(^|[ \t\n;])(if|while|until|do|then|else|time)[ \t])[ \t]*([A-Za-z_][A-Za-z0-9_]*=[^ \t\n]*[ \t]+)*([.]|source|exec|command|builtin|make|find|at|su|screen|open|script|expect|parallel|trap|[^ \t\n;&|()<>=]*\/[^ \t\n]*)([ \t\n;&|)]|$)/) exit 1
      print "runs"
      printf "%s", kept
    }'
}
words=$(printf '%s\n' "$command" | awk '{ if (sub(/\\$/, "")) printf "%s", $0; else print }' | tr -d '\\"'\''')
pushes=none
if grep -E "$push_named" <<<"$command" >/dev/null \
  || grep -E "$push_named" <<<"$words" >/dev/null \
  || grep -E "$computed_subcommand" <<<"$command" >/dev/null; then
  pushes=named
elif grep -E "$push_word" <<<"$words" >/dev/null \
  && grep -E "$computed" <<<"$command" >/dev/null; then
  pushes=computed
fi
if [ "$pushes" != none ] && runs=$(what_runs); then
  # A computed word counts only where the shell computes it; a push by name counts
  # wherever a program could still run it.
  case $runs in
    text) pushes=none ;;
    *)
      [ "$pushes" = computed ] && ! grep -E "$computed" <<<"${runs#runs}" >/dev/null &&
        pushes=none ;;
  esac
fi
if [ "$pushes" != none ]; then
  # Only the characters bash splits words on are folded; anything else stays
  # and fails the lone shape.
  line=$(printf '%s' "$command" | tr '\t\n' '  ' | tr -s ' ' | sed -E 's/^ //; s/ $//')
  if [ "$(printf '%s\n' "$command" | grep -c '[^[:space:]]')" = 1 ] \
    && grep -E "$lone_push" <<<"$line" >/dev/null; then
    grep -E "$plain_push" <<<"$line" >/dev/null && exit 0
    grep -E "$implicit_push" <<<"$line" >/dev/null \
      || decide ask "Publishing gate — this push is not a plain push of one branch to origin, so confirm the destination and the refspec are the ones you mean. Force-pushing main rewrites the audit trail the verification gate depends on."
  elif [ "$(printf '%s\n' "$command" | grep -c '[^[:space:]]')" = 1 ] \
    && grep -E "$handled_push" <<<"$line" >/dev/null; then
    case $line in
      'git -C '*)
        directory=${line#git -C }
        own_checkout "${directory%% *}" && exit 0 ;;
      *) exit 0 ;;
    esac
  fi
  asked=$(asked_push "${runs#runs}")
  outcome='that form runs without asking'
  [ -z "$asked" ] || [[ $asked =~ $plain_push ]] || outcome='a person is asked about it then'
  decide deny "Publishing gate — run \`${asked:-git push origin <branch>}\` as a Bash call of its own; $outcome.
If \`git push\` is only text here, keep it out of the command: \`git commit -F <file>\`, the Write or Edit tool, or the pattern \`git[[:space:]]push\`.
The form that runs is \`git push origin <branch>\` written plainly, from the repository it is for, the other commands as calls of their own. \`-u\` and \`-q\` are fine, so is \`git -C <path>\` with the absolute path of a checkout of this repository, and so is reading its output: \`2>&1\`, then \`| tail -5\`, \`| head -5\`, \`| cat\` or \`| grep <word>\`. No quotes, \`\\\` or \`\$\` in the push, and nothing else joined, piped or redirected. A force, a refspec or another remote is asked about when it stands alone."
fi

if grep -E '\bgit +tag\b' <<<"$command" >/dev/null \
  && ! grep -E '\bgit +tag +(-l\b|--list\b|-n)' <<<"$command" >/dev/null; then
  decide ask "Release gate — a tag is the name a release is cut from. Confirm the commit it points at passed the three gates."
fi

exit 0
