#!/usr/bin/env bash
# Has this change been reviewed, by the reviewers it needs, on the diff it is?
#
# A change nobody checked used to leave the repository in the same state as one
# that was checked: same commit, same green suite, nothing recording which
# happened. That is a single point of failure with no signal when it fails.
#
# So a change lands on evidence, the commands in its verification.yaml, and the
# evidence carries the digest of the diff it is about: evidence on another diff is
# not weaker evidence, it is none. `python3 scripts/change.py verify` runs the
# commands and writes the digest. A change from before 242 was judged by the
# verdicts in its review.yaml, and history is still read that way.
#
#   bash scripts/check-review.sh                 the change in flight, by hand
#   bash scripts/check-review.sh <change-dir>    that one
#   bash scripts/check-review.sh --all           every refusal at once, not just the first
#   bash scripts/check-review.sh --index         what a commit will land: the index
#   bash scripts/check-review.sh --against HEAD^ the diff an amended commit records
#   bash scripts/check-review.sh --commit <sha>  a commit object, as its own diff
#                                                against its first parent; what
#                                                .githooks/reference-transaction runs
#   bash scripts/check-review.sh --commit <sha> --main <tip>
#                                                the same while main is being
#                                                moved to <tip>: what the hook
#                                                runs on an update of main
#
#   exit 0   ship; stdout is the first-view block — or nothing here was to be judged
#   exit 1   blocked; stdout is ONE reason, because a gate whose first line is a
#            list is a gate whose first line stops being read
#   exit 2   the check could not be run at all
#
# It fails closed, and there is no bypass: an unreviewable change is an unmerged
# change. `the_review_gate_has_no_bypass` in src/tests.rs keeps that true.
#
# What it cannot see: a commit that touches no change directory, carries no dirty
# one, and stays off every surface docs/sdlc/risk.yaml calls high or
# `reviewer_for_surface` names. That is the
# one-line fix the pipeline is not meant to gate. Anything on those surfaces is
# refused without a change directory, and a review.yaml may not land without the
# code it judged, so the way around this gate is a low-risk file and a session
# that chose to take it.
set -uo pipefail
# `git replace` rewrites what every later `git` call sees: a replacement object
# can give a commit a different tree, so the diff this gate judges is not the
# diff the repository keeps. The refs live in `refs/replace/*` and a clone
# fetches them on request, so they are not local-only. Judge the real objects.
export GIT_NO_REPLACE_OBJECTS=1
# And the graft file, which does the same thing by another mechanism and is
# not stopped by the variable above: `$GIT_DIR/info/grafts` — or GIT_GRAFT_FILE
# — rewrites a commit's parents, so `sha^` names a commit the author chose. A
# twin with the same tree makes the diff empty and the gate finds nothing to
# judge. Measured: `-c core.graftFile=/dev/null` does not close it; this does.
export GIT_GRAFT_FILE=/dev/null
# git 2.56 deprecates grafts and hints so on every call made with the variable
# above, which buried this gate's own message. Advice only; errors still print.
export GIT_ADVICE=0

# Output budget. Findings reach a terminal and a hook's systemMessage, both read
# in full, and volume is how a refusal stops being read. `cut -c` counts characters
# under the hook's UTF-8 locale, so the ceiling is characters, not bytes.
MAX_FINDINGS=5
FINDING_CHARS=200

# Words that mean something only inside this review machinery. A `person:`
# line that needs one of them has not been translated yet (sdlc 085).
HARNESS_WORDS='nits?|digest|carried|carry|rounds?|important'
# Hiragana and katakana (U+3040–U+30FF start with E3 81–83) and the common
# kanji block (U+4E00–U+9FFF start with E4–E9).
JAPANESE_LEAD_BYTES=$'\xe3[\x81-\x83]|[\xe4-\xe9]'

# One line per carried finding: `<id> US <person line> US <reviewer's text>`,
# the person line empty when the finding has none. US, the unit separator, and
# not a tab: `read` folds a run of tabs into one, and an empty person line
# would vanish into the field after it. The id is what precedes the
# first ` · `, the reviewer's text everything after `  - `. Reads the record
# the rest of this script judged, `$review_text`.
carried_items() {
  printf '%s\n' "$review_text" | sed -n '/^carried:/,/^[a-z]/p' | awk '
    function flush() { if (raw != "") { id = raw; sub(/ · .*/, "", id); print id "\037" person "\037" raw } }
    /^  - / { flush(); raw = substr($0, 5); person = ""; next }
    /^    person: "/ { person = $0; sub(/^    person: "/, "", person); sub(/"[[:space:]]*$/, "", person); next }
    END { flush() }'
}

# What is being judged. `byhand` is the "run it while reviewing" case: the index
# if anything is staged, otherwise the working tree. `--index` is the same
# question asked of the index alone — what a plain commit would land. `--commit`
# is what .githooks/reference-transaction passes from inside git, once the
# commit object exists and before the branch moves to it: the commit's own
# tree, judged against its first parent, which is the diff it records whether
# it was plain, amended, `-a`, a pathspec, or `-C` from another directory. A
# verdict about the working tree is a verdict about something other than what
# lands — the substitution this gate exists to remove, one layer down.
show_all=0
mode=byhand
base=HEAD
commit=""
target=""
obligations_dir=""
landing_main=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --all) show_all=1 ;;
    --index) mode=index ;;
    # An amended commit records its diff against HEAD's parent. The verdict has
    # to be about that diff, or a record from the commit being amended away
    # would describe half of what lands.
    --against) shift; base="${1:-}" ;;
    --commit) shift; commit="${1:-}"; mode=commit ;;
    # CI's entry, change 242: see verification_check.
    --obligations) shift; obligations_dir="${1:-}" ;;
    # Where main is about to move: the hook judges a pull's commits in the
    # `prepared` state, while refs/heads/main still names the main before it.
    --main) shift; landing_main="${1:-}" ;;
    "") ;;
    *) target="${1%/}" ;;
  esac
  shift
done
empty_tree=4b825dc642cb6eb9a060e54bf8d69288fbee4904

# A gate run used to start about 280 processes, most of them to cut one value
# out of a text it had already read, and a pull runs it once per commit. So git
# is asked for everything at once and the texts are read in bash (change 388);
# `the_review_gate_starts_no_process_per_row_or_obligation` keeps it so. The
# functions below that answer a caller leave the answer in `$REPLY`, because
# `$(…)` is a process too.
NL=$'\n'
LOWER=abcdefghijklmnopqrstuvwxyz
NAME_CHARS=ABCDEFGHIJKLMNOPQRSTUVWXYZ${LOWER}0123456789_

# Where the checkout is, what the diff starts from, whether the commit is a
# merge, and where the branch left main: one question, for the hook's case.
# Anything it does not answer in full — no main yet, a root commit, a name that
# is not plain — leaves `asked` at 0, and each is asked for on its own.
asked=0
merge=0
base_sha=""
fork_sha=""
ask_once() {
  local id='[0123456789abcdef]+' answer all
  if [ "$mode" = commit ]; then
    set -- "$commit" "${commit}^1" "${commit}^@"
  else
    set -- "$base" "${base}^{commit}"
  fi
  case "$1" in "" | -* | ^* | *..* | *[!A-Za-z0-9_./~^-]*) return ;; esac
  # Printed in the order they are named, and `A...B` as B, A, then `^` and each
  # merge base.
  answer=$(exec git rev-parse --show-toplevel "$1^{commit}" "refs/heads/main...$2" "${@:3}" 2>/dev/null) || return
  all="^([^$NL]*)$NL$id$NL($id)$NL$id(($NL\\^$id)*)(($NL$id)*)\$"
  [[ $answer =~ $all ]] || return
  asked=1
  repo_root=${BASH_REMATCH[1]}
  base_sha=${BASH_REMATCH[2]}
  fork_sha=${BASH_REMATCH[3]#"$NL^"}
  fork_sha=${fork_sha%%"$NL"*}
  case "${BASH_REMATCH[5]}" in *"$NL"*"$NL"*) merge=1 ;; esac
}
ask_once

# The repository is the one the caller is in, not the one this file sits in:
# the git hook may be running this script out of the main branch's tree, from
# a temporary file, for a checkout that has none.
if [ "$asked" -eq 0 ]; then
  repo_root=$(git rev-parse --show-toplevel 2>/dev/null) \
    || repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)" || {
    echo "the repository root could not be resolved"
    exit 2
  }
fi
cd "$repo_root" || { echo "cannot enter $repo_root"; exit 2; }
if [ "$asked" -eq 1 ]; then
  [ "$mode" = commit ] && base="${commit}^1"
elif [ "$mode" = commit ]; then
  git rev-parse --verify --quiet "${commit}^{commit}" >/dev/null 2>&1 \
    || { echo "--commit ${commit}: not a commit"; exit 2; }
  # The first parent, or the empty tree for a root commit.
  base=$(git rev-parse --verify --quiet "${commit}^" 2>/dev/null || echo "$empty_tree")
else
  git rev-parse --verify --quiet "${base}^{commit}" >/dev/null 2>&1 \
    || { echo "--against ${base}: not a commit"; exit 2; }
fi

# --- what the commit will record ---------------------------------------------
#
# Every file this gate reads — the record, the route table, the risk table, the
# state, the reviewer definitions — is read from where the commit reads it. In
# `--index` mode that is the index; a working-tree edit to routes.yaml that
# lowers a route to `none` and is never staged would otherwise lower the
# required set for this commit and leave no trace in it. By hand, the working
# tree is what there is.
landing() {
  case "$mode" in
    index) git show ":$1" 2>/dev/null ;;
    commit) git show "${commit}:$1" 2>/dev/null ;;
    *) cat "$1" 2>/dev/null ;;
  esac
}
# The same file as the base has it. The tables that decide what a diff needs —
# the risk surfaces, the route's reviewer set — are read from both sides and the
# stricter side wins, so a commit that lowers a table is still judged by the
# table it lowered. A commit is the one place that can edit its own judge.
landed_before() {
  git show "${base}:$1" 2>/dev/null
}

# --- one read for every file -------------------------------------------------
#
# What `read_once` read, by the name git knows it by: 0 there, 1 not there. A
# file it was not asked for, or could not vouch for, is read on its own by the
# two functions above, so a read that fails costs time and decides nothing.
held_names=()
held_texts=()
held_marks=()
held_count=0
held() {
  local i=0
  REPLY=""
  while [ "$i" -lt "$held_count" ]; do
    if [ "${held_names[$i]}" = "$1" ]; then
      REPLY=${held_texts[$i]}
      return "${held_marks[$i]}"
    fi
    i=$((i + 1))
  done
  return 2
}
# `read_once <rev>:<path>…`, every one in a single `git cat-file`. The sizes are
# asked for before any content, and the whole answer has to be exactly as long
# as they add up to: bash drops a NUL as it reads, and a file that could shorten
# the answer could move where the next one appears to begin and speak for it.
read_once() {
  local LC_ALL=C none=0000000000000000000000000000000000000000
  local name line size text all infos="" contents="" sizes="" at=0 want=0
  [ "$#" -gt 0 ] || return
  for name in "$@"; do
    case "$name" in *"$NL"*) return ;; esac
    infos="${infos}info $name$NL"
    contents="${contents}contents $name$NL"
  done
  all=$(exec git cat-file --batch-command <<<"$infos${contents}info $none") || return
  for name in "$@"; do
    line=${all%%"$NL"*}
    all=${all#*"$NL"}
    want=$((want + ${#line} + 1))
    if [ "$line" = "$name missing" ]; then
      sizes="$sizes ${#line}:-"
      continue
    fi
    size=${line#* blob }
    case "$size" in "" | *[!0-9]*) return ;; esac
    want=$((want + size + 1))
    sizes="$sizes ${#line}:$size"
  done
  [ "$((want + ${#none}))" -eq "$((${#all} - 8))" ] || return
  for line in $sizes; do
    size=${line#*:}
    at=$((at + ${line%:*} + 1))
    held_names[held_count]=$1
    held_texts[held_count]=""
    held_marks[held_count]=1
    if [ "$size" != - ]; then
      # As `$(…)` would have left it.
      text=${all:at:size}
      while [ "${text%"$NL"}" != "$text" ]; do text=${text%"$NL"}; done
      held_texts[held_count]=$text
      held_marks[held_count]=0
      at=$((at + size + 1))
    fi
    held_count=$((held_count + 1))
    shift
  done
}
landing_name() {
  case "$mode" in
    index) REPLY=":$1" ;;
    commit) REPLY="${commit}:$1" ;;
    *) REPLY="" ;;
  esac
}
# The two sides of a file, as text.
landing_text() {
  if [ "$mode" = byhand ]; then
    REPLY=""
    [ -f "$1" ] && [ -r "$1" ] && REPLY=$(<"$1")
    return
  fi
  landing_name "$1"
  held "$REPLY"
  [ "$?" -ne 2 ] || REPLY=$(landing "$1")
}
before_text() {
  held "${base}:$1"
  [ "$?" -ne 2 ] || REPLY=$(landed_before "$1")
}
lands() {
  local known
  landing_name "$1"
  held "$REPLY"
  known=$?
  [ "$known" -eq 2 ] || return "$known"
  case "$mode" in
    index) git cat-file -e ":$1" 2>/dev/null ;;
    commit) git cat-file -e "${commit}:$1" 2>/dev/null ;;
    *) [ -f "$1" ] ;;
  esac
}

# --- the flat tables ---------------------------------------------------------
#
# Text that is not whole characters in this locale goes to the command each of
# these replaced: BSD sed stops at such a line and says so, and what it read
# before that line is what the gate has always judged.
whole() { [[ $1 =~ ^.*$ ]]; }
# What `sed -n "$3" | head -1` prints: the group in `$2`, on the first line that
# pattern matches whole. No `$2` is a key that is itself a pattern.
first_of() {
  local re="(^|$NL)$2($NL|\$)"
  if [ -n "$2" ] && whole "$1"; then
    REPLY=""
    [[ $1 =~ $re ]] && REPLY=${BASH_REMATCH[2]}
  else
    REPLY=$(printf '%s\n' "$1" | sed -n "$3" | head -1)
  fi
}
# `key: "value"`, with trailing blanks or a comment tolerated after the quote.
# `$3` is what stands before the key.
quoted() {
  local re="" plain="^[$NAME_CHARS-]*\$"
  [[ $2 =~ $plain ]] && re="${3-}$2: \"([^\"$NL]*)\" *(#[^$NL]*)?"
  first_of "$1" "$re" "s/^${3-}$2: \"\([^\"]*\)\" *\(#.*\)\{0,1\}$/\1/p"
}
field() { quoted "$1" "$2" "  "; }
# One top-level block of a flat table: `methods:` up to the next top-level key.
# Its blank lines are not kept.
section() {
  local line inside=0 IFS=$NL
  if ! whole "$1"; then
    REPLY=$(printf '%s\n' "$1" | sed -n "/^$2:/,/^[a-z]/p")
    return
  fi
  REPLY=""
  set -f
  for line in $1; do
    if [ "$inside" -eq 1 ]; then
      REPLY="$REPLY$line$NL"
      case "$line" in [$LOWER]*) inside=0 ;; esac
    else
      case "$line" in "$2:"*) inside=1 REPLY="$REPLY$line$NL" ;; esac
    fi
  done
  set +f
}
# The `  - ` items of one, a line each.
list_items() {
  local line items="" IFS=$NL
  section "$1" "$2"
  if ! whole "$REPLY"; then
    REPLY=$(printf '%s\n' "$REPLY" | sed -n 's/^  - //p')
    return
  fi
  set -f
  for line in $REPLY; do
    case "$line" in "  - "?*) items="$items${line#"  - "}$NL" ;; esac
  done
  set +f
  REPLY=$items
}
names_methods() {
  if whole "$1"; then
    case "$NL$1" in *"${NL}methods:"*) return 0 ;; esac
    return 1
  fi
  grep '^methods:' <<<"$1" >/dev/null
}
base_name() {
  REPLY=$1
  while [ "${#REPLY}" -gt 1 ] && [ "${REPLY%/}" != "$REPLY" ]; do REPLY=${REPLY%/}; done
  [ "$REPLY" = / ] || REPLY=${REPLY##*/}
}

problems=()
note() { problems+=("$1"); }

# --- evidence, not verdicts (change 242) -------------------------------------
#
# A verdict was an opinion bound to a digest: the gate could say it existed and
# was fresh, never that it was true. An obligation is a command, and in CI
# scripts/run-obligations.sh runs it on the branch head, or names the run it
# still holds from, so what is recorded here is not merely believed. This
# function judges a record's shape and coverage; it is the only parser of
# verification.yaml, and CI reaches it through `--obligations` so the two cannot
# disagree.
#
#   $1 record text   $2 docs/sdlc/verification-methods.yaml text
#   $3 the spec's requirement numbers   $4 change name
#
# Leaves its findings with `note`, the validated obligations in
# `$obligations_ok` as `id<US>method<US>kind<US>command` lines, and the methods
# they use in `$methods_present` for `note_missing_methods`.
#
# What a command may be. CI executes it, so a record that could say `true` —
# or `cargo test --locked --config build.rustc-wrapper=…` — would be a verdict
# again, or worse. So: the method's literal prefix, then ONE plain name with no
# leading dash, no slash, nothing a shell would read. A mutation sweep may only
# be the change's own `mutations.py`. A test filter must name a test that
# exists, because `cargo test` with a filter that matches nothing passes.
verification_check() {
  local record=$1 methods_text=$2 numbers=$3 change_name=$4
  local methods_block items item head cmd id method row kind prefix rest seen_ids="" n
  local plain="^[$NAME_CHARS][$NAME_CHARS.-]*\$"
  obligations_ok=""
  verified_empirical=0
  verified_formal=0
  methods_present=""
  section "$methods_text" methods
  methods_block=$REPLY
  list_items "$record" obligations
  items=$REPLY
  if [ -z "$items" ]; then
    note "❌ BLOCK — ${change_name} · 検証記録に obligations の行がありません
変更の主張ごとに「  - ID 方法 :: コマンド」を 1 行ずつ書いてください（docs/sdlc/templates/verification.yaml）。"
    return
  fi
  methods_present=" "
  look_up_tests "$items"
  while IFS= read -r item; do
    [ -n "$item" ] || continue
    head=${item%% :: *}
    cmd=${item#* :: }
    set -f
    set -- $head
    set +f
    if [ "$head" = "$item" ] || [ "$#" -ne 2 ]; then
      note "❌ BLOCK — ${change_name} · 検証行が「ID 方法 :: コマンド」の形ではありません
読めた行: ${item}"
      continue
    fi
    id=$1
    method=$2
    case "$id" in
      [RFI][0-9]*) case "${id#?}" in *[!0-9]*) id="" ;; esac ;;
      *) id="" ;;
    esac
    if [ -z "$id" ]; then
      note "❌ BLOCK — ${change_name} · 検証行の ID「$1」は R（要件）・F（再現した指摘）・I（その他の不変条件）に番号を付けたものではありません"
      continue
    fi
    case " $seen_ids " in
      *" $id "*)
        note "❌ BLOCK — ${change_name} · 検証行の ID ${id} が 2 回あります"
        continue ;;
    esac
    seen_ids="$seen_ids $id"
    field "$methods_block" "$method"
    row=$REPLY
    if [ -z "$row" ]; then
      note "❌ BLOCK — ${change_name} · ${id} の方法 ${method} は docs/sdlc/verification-methods.yaml にありません"
      continue
    fi
    kind=${row%% *}
    prefix=${row#* }
    rest=""
    case "$cmd" in
      "$prefix"*) rest=${cmd#"$prefix"} ;;
    esac
    if [ "$method" = empirical-mutation ]; then
      [ "$cmd" = "python3 docs/sdlc/changes/${change_name}/mutations.py" ] || rest=""
      lands "docs/sdlc/changes/${change_name}/mutations.py" || rest=""
    elif ! [[ $rest =~ $plain ]]; then
      rest=""
    fi
    case "$rest" in *..*) rest="" ;; esac
    if [ -z "$rest" ]; then
      note "❌ BLOCK — ${change_name} · ${id} のコマンドは ${method} で許されていません
許されるのは「${prefix}」に名前を 1 つ続けた形だけです（変異検査はこの変更の mutations.py だけ）。読めた値: ${cmd}"
      continue
    fi
    case "$prefix" in
      "cargo test --locked "*)
        if ! { test_exists "${cmd#cargo test --locked }"; } 2>/dev/null; then
          note "❌ BLOCK — ${change_name} · ${id} の「${cmd}」に当たるテストが src/tests.rs にありません
該当するテストが 0 件でも cargo test は成功するので、これは証拠になりません。"
          continue
        fi ;;
      # A harness name that matches nothing is the same false evidence: Kani
      # with no harness to check reports no failure.
      "cargo kani "*)
        if ! { proof_exists "$rest"; } 2>/dev/null; then
          note "❌ BLOCK — ${change_name} · ${id} の「${cmd}」に当たる #[kani::proof] が src/tests.rs にありません
該当する証明がなければ Kani は何も検証せずに終わるので、これは証拠になりません。"
          continue
        fi ;;
    esac
    methods_present="$methods_present$method "
    case "$kind" in
      formal) verified_formal=$((verified_formal + 1)) ;;
      *) verified_empirical=$((verified_empirical + 1)) ;;
    esac
    obligations_ok="${obligations_ok}${id}"$'\037'"${method}"$'\037'"${kind}"$'\037'"${cmd}"$'\n'
  done <<<"$items"

  for n in $numbers; do
    case " $seen_ids " in
      *" R$n "*) ;;
      *) note "❌ BLOCK — ${change_name} · 要件 ${n} を検証する行がありません
spec.md の要件 ${n} に、R${n} の行を verification.yaml に足してください。" ;;
    esac
  done
}

# Every name the items ask about, looked up in src/tests.rs together: the file is
# 4.7 MB, and reading it once per obligation was most of a run. Leaves the lines
# holding `fn ` and one of the names in `$test_lines`; `test_exists` matches them.
test_lines=""
look_up_tests() {
  local item name lines names=() where=(--no-index)
  test_lines=""
  proof_lines=""
  while IFS= read -r item; do
    case "$item" in *" :: cargo test --locked "*) ;; *) continue ;; esac
    name=${item#* :: }
    name=${name#cargo test --locked }
    case "$name" in "" | -* | *[!$NAME_CHARS-]*) continue ;; esac
    [ "${#names[@]}" -eq 0 ] || names[${#names[@]}]=--or
    names[${#names[@]}]=-e
    names[${#names[@]}]=$name
  done <<<"$1"
  [ "${#names[@]}" -gt 0 ] || return
  case "$mode" in
    index) where=(--cached) ;;
    commit) where=("$commit") ;;
  esac
  lines=$(exec git grep --heading --no-color --no-line-number --no-column -a -F \
    -e 'fn ' --and \( "${names[@]}" \) "${where[@]}" -- src/tests.rs 2>/dev/null)
  # The first line is the path they are in. A directory of that name has others.
  case "${lines%%"$NL"*}" in
    src/tests.rs | "$commit:src/tests.rs") test_lines=${lines#*"$NL"} ;;
  esac
}
# The name is a pattern, as it is to grep: a dot in it stands for any character.
# One that is not among the lines looked up — such a name, a name nothing has, a
# file git does not read as this script does — is asked of the file itself. Both
# are called with stderr closed: a locale the machine lacks is complained about
# each time it is put back.
test_exists() {
  local LC_ALL=C called="fn [a-z0-9_]*$1[a-z0-9_]*\("
  [[ $test_lines =~ $called ]] \
    || [ -n "$(landing src/tests.rs | LC_ALL=C tr -d '\0' | LC_ALL=C grep -E "$called")" ]
}
# The attribute must sit in the attribute block right above the function, not
# merely somewhere before it: `$proof_lines` is what follows each such block.
proof_lines=""
proof_exists() {
  local LC_ALL=C called="${NL}[[:space:]]*(pub\\(crate\\) )?fn ${1//./[^$NL]}\\("
  [ -n "$proof_lines" ] || proof_lines=$NL$(landing src/tests.rs | LC_ALL=C awk '
    /^[[:space:]]*#\[/ || /^[[:space:]]*\/\/\// { if ($0 ~ /#\[kani::proof\]/) proof = 1; next }
    { if (proof) print; proof = 0 }')
  [[ $proof_lines =~ $called ]]
}

# The numbers under `## Requirements` in a spec, blank separated.
requirement_numbers() {
  local line inside=0 found="" IFS=$NL number='^([0123456789]+)\.'
  if ! whole "$1"; then
    REPLY=$(printf '%s\n' "$1" | awk '/^## Requirements/{f=1;next} /^## /{f=0} f&&/^[0-9]+\./{sub(/\..*/,""); print}')
    return
  fi
  set -f
  for line in $1; do
    case "$line" in
      "## Requirements"*) inside=1 ;;
      "## "*) inside=0 ;;
      [0123456789]*)
        [ "$inside" -eq 1 ] && [[ $line =~ $number ]] && found="$found${BASH_REMATCH[1]} " ;;
    esac
  done
  set +f
  REPLY=$found
}

# `who:method` for every method the route and the touched surfaces ask for.
# `$1` route, `$2` methods table text, `$3` surface names, `$4` 1 when the diff
# adds a child or `unsafe` anywhere.
required_methods() {
  local route=$1 surface_names=$3 spawns=$4 out="" row routes surfaces m s
  section "$2" routes
  routes=$REPLY
  section "$2" surfaces
  surfaces=$REPLY
  field "$routes" "$route"
  row=$REPLY
  [ "$row" = "-" ] && row=""
  for m in ${row//,/ }; do out="$out route:$m"; done
  for s in $surface_names; do
    field "$surfaces" "$s"
    for m in ${REPLY//,/ }; do out="$out $s:$m"; done
  done
  if [ "$spawns" -eq 1 ]; then
    field "$surfaces" subprocess
    # No colon in the name: `note_missing_methods` splits on the first one.
    for m in ${REPLY//,/ }; do out="$out 子プロセスやunsafeを足すdiff:$m"; done
  fi
  REPLY=$out
}
# Whether a line of the record provides what a pair asks for.
provided() { case "$methods_present" in *" ${1#*:} "*) return 0 ;; esac; return 1; }
# `$1` change name, `$2` the pairs; with a `$3`, the refusals come in one order
# whatever order the tables ask in.
note_missing_methods() {
  local pair pairs=$2 missing=0
  [ -n "$methods_present" ] || return
  for pair in $pairs; do provided "$pair" || missing=1; done
  [ "$missing" -eq 1 ] || return
  [ -z "${3-}" ] || pairs=$(printf '%s' "$pairs" | tr ' ' '\n' | grep -v '^$' | sort -u | tr '\n' ' ')
  for pair in $pairs; do
    provided "$pair" || note "❌ BLOCK — ${1} · ${pair%%:*} には ${pair#*:} の検証が必要です
docs/sdlc/verification-methods.yaml がそう定めています。"
  done
}

# CI's entry. `--obligations <change-dir>` judges the record as it is in the
# working tree and prints one validated obligation per line,
# `id<TAB>method<TAB>command`; scripts/run-obligations.sh runs exactly those.
# The digest is not checked here — on CI the tree is the branch head and the
# diff against it is empty. The commit gate bound the record to each branch
# commit's diff, but a landing is judged by its merge commit, whose diff is the
# whole branch: scripts/check-landing.sh, CI's first step, judges that merge
# (change 338). The surfaces are not checked here either, for the same reason;
# the route's methods and the spec's requirements are.
if [ -n "$obligations_dir" ]; then
  dir=${obligations_dir%/}
  [ -f "$dir/verification.yaml" ] || { echo "no verification.yaml in $dir" >&2; exit 2; }
  mode=byhand
  base_name "$dir"
  ob_change=$REPLY
  landing_text "$dir/state.yaml"
  field "$REPLY" route
  ob_route=$REPLY
  landing_text docs/sdlc/verification-methods.yaml
  ob_methods=$REPLY
  [ -n "$ob_methods" ] || { echo "docs/sdlc/verification-methods.yaml is missing" >&2; exit 2; }
  landing_text "$dir/spec.md"
  requirement_numbers "$REPLY"
  requirements=$REPLY
  [ -r "$dir/verification.yaml" ] || cat "$dir/verification.yaml" # says why it cannot
  landing_text "$dir/verification.yaml"
  verification_check "$REPLY" "$ob_methods" "$requirements" "$ob_change"
  required_methods "$ob_route" "$ob_methods" "" 0
  note_missing_methods "$ob_change" "$REPLY"
  if [ "${#problems[@]}" -gt 0 ]; then
    printf '%s\n\n' "${problems[@]}" >&2
    exit 1
  fi
  while IFS=$'\037' read -r id method _ cmd; do
    [ -z "$id" ] || printf '%s\t%s\t%s\n' "$id" "$method" "$cmd"
  done <<<"$obligations_ok"
  exit 0
fi

# --- the digest: which diff is this ------------------------------------------
#
# Every path except the change directories. Including a change's own paper trail
# would invalidate the verdict at the moment the verdict was written down, which
# is a mechanism nobody can use. What the exclusion gives up — a spec that claims
# something false — is covered by the suite instead: harness_documents_only_
# name_paths_that_exist and scripts/check-readiness.sh both run before this gate
# is reached.
#
# Two things settled the index over the working tree for the hook:
#
#   - `git diff HEAD` cannot see an untracked file at all. This script was
#     invisible to its own digest until it was staged.
#   - In a tree two sessions share, the working tree carries the other session's
#     uncommitted work, so their save invalidated a verdict that was never about
#     their code. Refusing that is wrong in the safe direction, and a gate that
#     is wrong predictably is one people route around.
#
# One git invocation, chosen once, piped straight into the digest. Capturing the
# diff into a variable first would drop its trailing newline, and the digest
# would then be a number nobody outside this script could reproduce — which for
# a value printed in a refusal message is most of its usefulness gone.
EXCLUDE=':(exclude)docs/sdlc/changes'
# A record alone is judged as the branch it records (change 190). When main
# moves in under a reviewed branch and forces an edit, the re-verdict can ride
# in the merge commit; once that commit is made, the only commit left to carry
# it holds the record and no code, and the empty-diff refusal below sent it to
# a rewrite of a pushed branch. So a commit that changes a review.yaml and no
# code is judged against main: the digest, the reviewers and every verdict
# check run on the branch's whole diff, as its own code commit would be. On
# main itself that diff is empty and the record is refused as before.
quiet_diff() {
  git -c core.quotePath=false diff --no-ext-diff --no-textconv --quiet "$base" -- "$@" 2>/dev/null
}
run_diff() {
  # `--text`: the `-diff` attribute makes git print `Binary files … differ` and
  # no content, so the `Command::new`/`unsafe` trigger below saw no `+` lines
  # and never fired — while `--name-only` stayed correct and the `index` line
  # kept the digest moving, so neither freshness nor surface classification
  # noticed. It arrives through `.git/info/attributes` (untracked, shared by
  # every worktree), an unadded `.gitattributes`, or `core.attributesFile`:
  # three paths that leave nothing in any commit. Measured: one matching added
  # line without the attribute, none with it, one again with `--text`. It is
  # on the digest too, deliberately — what the gate can read is part of what it
  # judged, so setting the attribute must move the digest rather than quietly
  # shrink what the digest covers.
  # `--no-ext-diff --no-textconv`: with `diff.external` set, or
  # `GIT_EXTERNAL_DIFF` in the environment, git prints nothing of its own and
  # the program's output instead. `GIT_EXTERNAL_DIFF=/usr/bin/true` made this
  # digest `e3b0c44298fc1c14` — the sha256 of empty input — for every diff, so
  # one recorded verdict at that digest was fresh forever, and the trigger that
  # widens the reviewer set on an added `Command::new` never fired either.
  # git exits 0, so the failure check below sees nothing wrong. A textconv
  # filter is the same mechanism, one path at a time.
  # `-c core.quotePath=false`: a path with a non-ASCII byte is otherwise
  # printed quoted and octal-escaped, and matches no surface.
  case "$diff_mode" in
    cached) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text --cached "$base" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
    commit) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text "$base" "$commit" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
    *) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text "$base" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
  esac
}
# The paths the diff changes: `$changed` outside the change directories, and
# inside them `$record_paths` and the `$record_count` directories they are in.
# Everything below that asks what changed reads these.
list_changes() {
  local line dir last="" IFS=$NL
  case "$mode" in
    index) diff_mode=cached ;;
    commit) diff_mode=commit ;;
    *)
      if git -c core.quotePath=false -c color.ui=false diff --cached --quiet "$base" -- . "$EXCLUDE" 2>/dev/null; then
        diff_mode=worktree
      else
        diff_mode=cached
      fi
      ;;
  esac
  changed=$(run_diff --name-only)
  [ "$?" -eq 0 ] || { echo "the current diff could not be read; is this a git repository?"; exit 2; }
  case "$mode" in
    commit) record_paths=$(exec git -c core.quotePath=false -c color.ui=false diff "$base" "$commit" --no-renames --name-only -- docs/sdlc/changes 2>/dev/null) ;;
    *) record_paths=$(exec git -c core.quotePath=false -c color.ui=false diff --cached "$base" --no-renames --name-only -- docs/sdlc/changes 2>/dev/null) ;;
  esac
  record_dirs=""
  record_count=0
  if whole "$record_paths"; then
    set -f
    for line in $record_paths; do
      case "$line" in docs/sdlc/changes/*/*) ;; *) continue ;; esac
      dir=${line#docs/sdlc/changes/}
      dir=${dir%%/*}
      [ "$dir" = "$last" ] && continue
      last=$dir
      record_dirs="$record_dirs$dir$NL"
      record_count=$((record_count + 1))
    done
    set +f
    record_dirs=${record_dirs%"$NL"}
  else
    record_dirs=$(printf '%s\n' "$record_paths" | sed -n 's|^docs/sdlc/changes/\([^/]*\)/.*|\1|p')
    record_count=2
  fi
  if [ "$record_count" -gt 1 ]; then
    record_dirs=$(printf '%s\n' "$record_dirs" | sort -u)
    record_count=$(printf '%s' "$record_dirs" | grep -c . || true)
  fi
}
# Whether a record changes and no code does. By hand that is asked of the
# working tree, whatever is staged.
only_a_record() {
  local line IFS=$NL
  if [ "$mode" = byhand ]; then
    quiet_diff . "$EXCLUDE" || return 1
    quiet_diff 'docs/sdlc/changes/*/review.yaml'
    [ "$?" -eq 1 ] && return 0
    quiet_diff 'docs/sdlc/changes/*/verification.yaml'
    [ "$?" -eq 1 ]
    return
  fi
  [ -z "$changed" ] || return 1
  # git quotes a name holding a quote or a control character.
  while IFS= read -r line; do
    line=${line#\"}
    case "${line%\"}" in
      docs/sdlc/changes/*/review.yaml | docs/sdlc/changes/*/verification.yaml) return 0 ;;
    esac
  done <<<"$record_paths"
  return 1
}
list_changes
# Only a commit inside one change directory: a scrub edits several closed
# records at once and keeps its own judgement below.
if only_a_record; then
  was=$base
  [ "$record_count" -eq 1 ] \
    && git rev-parse --verify --quiet 'refs/heads/main^{commit}' >/dev/null 2>&1 \
    && base=refs/heads/main
  # Once landed, main moves on and the stop gate still re-judges this commit:
  # against today's main its diff carries the next changes' code (change
  # 213). Main's own line names where it landed: the first commit on it the
  # record does not contain, whose parent is the main the record was
  # reviewed against. A record at main's tip has none, `^1` alone names no
  # commit, and it keeps main.
  # While main is being moved to it (`--main`, from the hook in the
  # `prepared` state), refs/heads/main still names the main before the pull,
  # which does not contain the commit, and the diff against it undoes every
  # change the pull brings in besides this one (change 360). The landing is
  # read off where main is going.
  main_tip=refs/heads/main
  [ -n "$landing_main" ] && main_tip=$landing_main
  if [ "$mode" = commit ] && [ "$base" = refs/heads/main ] \
    && git merge-base --is-ancestor "$commit" "$main_tip" 2>/dev/null; then
    landing=$(git rev-list --first-parent "$main_tip" "^$commit" 2>/dev/null | tail -n 1)
    landed_on=$(git rev-parse --verify --quiet "${landing}^1" 2>/dev/null) && base=$landed_on
    # Asked about the landings of one push (`--landed`), the hook's `--main` is
    # the commit itself and refs/heads/main is past it: main's tip was this
    # commit, as it is when it lands alone (change 388).
    [ -z "$landing" ] && [ -n "$landing_main" ] \
      && git merge-base --is-ancestor "$commit" refs/heads/main 2>/dev/null \
      && base=$landing_main
  fi
  # Another diff, so what was read off the first one is read again.
  if [ "$base" != "$was" ]; then
    asked=0
    list_changes
  fi
fi
# git's own failure has to be visible before the hash is taken: `shasum` hashes
# empty input as readily as a diff, so a git that could not run would otherwise
# yield a digest — of nothing — and the gate would go on to judge it.
# The same read answers what the diff adds.
#
# The subprocess reviewer's subject is not a directory. Seven `Command::new` call
# sites live outside the `subprocess` surface's paths — in the drawing module,
# the history reader, the language detector — so a diff is also read for what it
# adds: a new child, a raw `.output()`, or an `unsafe` block pulls the reviewer
# in whatever file it lands in.
#
#   $@ the command that prints the diff
#
# GNU grep ends at its first match when its output is /dev/null, and git, cut off
# in the middle of a diff longer than a pipe holds, then ends with 141. Under
# `pipefail` that read as no match, so CI on Linux let such an addition through
# (change 388). A grep that failed is no answer either.
adds_child_or_unsafe() {
  "$@" | grep -a -E '^\+.*(Command::new|\.spawn\(|\.output\(|\bunsafe\b)' >/dev/null
  case "${PIPESTATUS[*]}" in
    "0 0" | "141 0") return 0 ;;
    "0 1") return 1 ;;
    *) echo "the current diff could not be read; is this a git repository?"; exit 2 ;;
  esac
}
spawns_or_unsafe=0
[ -z "$changed" ] || ! adds_child_or_unsafe run_diff || spawns_or_unsafe=1
# The digest is about the change, not about the rest of the file it sits in
# (change 162). Two things in a diff describe the rest of the file: the line
# numbers in a hunk header, and the whole-file blob ids on an `index` line.
# Both move whenever another session lands anything else in that file, and a
# branch that takes main in — as it must before landing — then held a verdict
# about a diff it no longer had, with no commit able to bring it up to date.
# Every added, removed, and context line, the function text after `@@`, file
# names, and modes are still hashed. A content line begins with a space, `+`,
# `-`, or `\`, so only git's own header lines begin with `@@` or `index`.
# `LC_ALL=C`: under a UTF-8 locale BSD sed stops at the first byte sequence
# that is not UTF-8 and prints only what came before it, and its status is
# lost in the pipe — everything after such a line would stop counting.
# The `|| exit 2` is change 169: under `pipefail` the substitution's status is
# the pipeline's, so a `sed` that is missing or fails stops the gate instead of
# leaving the digest of empty input — which a record could carry and stay
# fresh for every diff. Capturing the text first would strip its trailing
# newlines and move every digest already recorded.
digest=$(run_diff | LC_ALL=C sed -E -e 's/^@@ -[0-9]+(,[0-9]+)? \+[0-9]+(,[0-9]+)? @@/@@/' -e 's/^index [0-9a-f]+\.\.[0-9a-f]+/index/' | shasum -a 256 | cut -c1-16) || { echo "the current diff could not be normalized; is sed working?"; exit 2; }
# The digest as it was taken before change 162: the diff byte for byte. A
# record holding it was written about this exact diff, which is the strictest
# match there is, so it still counts — sessions mid-review elsewhere when this
# landed are not sent back. Only the comparison below reads it.
# It is a second read of the whole diff, so it is taken when a record needs it.
take_legacy_digest() {
  legacy_digest=$(run_diff | shasum -a 256 | cut -c1-16) || { echo "the current diff could not be hashed"; exit 2; }
}
# A normaliser that exits 0 having printed nothing is the same failure: the
# sha256 of empty input, for a diff that is not empty.
empty_digest=e3b0c44298fc1c14
if [ -n "$changed" ]; then
  [ "$digest" != "$empty_digest" ] || take_legacy_digest
  if [ "$digest" = "$empty_digest" ] && [ "$legacy_digest" != "$empty_digest" ]; then
    echo "the current diff could not be normalized; is sed working?"
    exit 2
  fi
fi

# Change 346 (#6): on a multi-commit branch, the merge into main (and CI's
# scripts/check-landing.sh) judges the cumulative diff from the merge-base
# with main rather than the last commit against its parent alone. Compute that
# cumulative digest with the exact same EXCLUDE and normalisation so a second
# commit can either record the branch-wide digest directly (checked against
# the whole branch's surfaces) or be told the exact branch-wide digest needed
# before merging.
fork_ref=""
branch_digest=""
if [ "$asked" -eq 0 ] && [ -n "$changed" ]; then
  merge=0
  base_sha=""
  fork_sha=""
  if [ "$mode" = commit ] && git rev-parse --verify --quiet "${commit}^2" >/dev/null 2>&1; then
    merge=1
  elif git rev-parse --verify --quiet 'refs/heads/main^{commit}' >/dev/null 2>&1; then
    base_sha=$(git rev-parse --verify --quiet "${base}^{commit}" 2>/dev/null || true)
    fork_sha=$(git merge-base refs/heads/main "${base_sha:-HEAD}" 2>/dev/null || true)
  fi
fi
if [ -n "$changed" ] && [ "$merge" -eq 0 ] \
  && [ -n "$fork_sha" ] && [ -n "$base_sha" ] && [ "$fork_sha" != "$base_sha" ]; then
  fork_ref=$fork_sha
fi
run_branch_diff() {
  case "$diff_mode" in
    cached) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text --cached "$fork_ref" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
    commit) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text "$fork_ref" "$commit" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
    *) git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text "$fork_ref" "$@" -- . "$EXCLUDE" 2>/dev/null ;;
  esac
}
if [ -n "$fork_ref" ]; then
  branch_digest=$(run_branch_diff | LC_ALL=C sed -E -e 's/^@@ -[0-9]+(,[0-9]+)? \+[0-9]+(,[0-9]+)? @@/@@/' -e 's/^index [0-9a-f]+\.\.[0-9a-f]+/index/' | shasum -a 256 | cut -c1-16) || { echo "the branch diff could not be normalized; is sed working?"; exit 2; }
fi

# Whether `$recorded_digest` is about some other diff. One comparison decides
# freshness for both rules — verdicts and evidence — and it accepts the
# single-commit digest, the legacy digest, or (on a multi-commit branch) the
# cumulative branch digest from main's merge-base, and nothing else.
digest_is_stale() {
  [ "${recorded_digest-$digest}" = "$digest" ] || [ -n "${legacy_digest+set}" ] || take_legacy_digest
  if [ -n "${recorded_digest+set}" ] \
    && [ "$recorded_digest" != "$digest" ] && [ "$recorded_digest" != "$legacy_digest" ] && { [ -z "$branch_digest" ] || [ "$recorded_digest" != "$branch_digest" ]; }; then
    return 0
  fi
  return 1
}

# --- which surfaces the diff is on -------------------------------------------
#
# Surface → reviewer. No reviewer signs a change since 242, and their definitions
# went with 332. What the names still do: a surface that has one is not edited
# without a change directory, and a change from before 242 is judged by the
# verdicts in its review.yaml. The surface names are risk.yaml's:
# `the_review_gate_names_surfaces_that_risk_yaml_still_has` in src/tests.rs fails
# when an arm here names one risk.yaml no longer has.
reviewer_for_surface() {
  case "$1" in
    store | bundle-swap) REPLY=rust-reviewer ;;
    unsafe-and-path | subprocess | gate-configuration) REPLY=subprocess-safety-reviewer ;;
    dependencies) REPLY=rust-reviewer ;;
    *) REPLY="" ;;
  esac
}

# The risk.yaml rows the diff touches, as they are written, in `$touched_rows`,
# and their surfaces in `$touched_names`. Both sides of the diff supply rows, so
# a surface removed by this very diff still classifies it. `$touched_guarded` is
# 0 when each is a tier other than `high` with no reviewer, which is most rows.
risk_rows=0
touched_surfaces() {
  local IFS=$NL line name paths candidate rows=$risk_tables list="$NL$changed$NL"
  touched_rows=""
  touched_names=""
  touched_guarded=0
  if ! whole "$rows"; then
    rows=$(printf '%s\n' "$rows" | grep -E '^  [a-z-]+: "')
    [ -n "$rows" ] && risk_rows=1
    rows=$(printf '%s\n' "$rows" | sort -u)
  fi
  set -f
  for line in $rows; do
    name=${line%%:*}
    name=${name#"  "}
    case "$name" in "" | *[!$LOWER-]*) continue ;; esac
    case "$line" in "  $name: \""*) risk_rows=1 ;; *) continue ;; esac
    row_values "$line"
    IFS=$' \t\n'
    set -f
    set -- $REPLY
    set +f
    [ "$#" -eq 4 ] || continue
    paths="$4,"
    while [ -n "$paths" ]; do
      candidate=${paths%%,*}
      paths=${paths#*,}
      [ -n "$candidate" ] || continue
      case "$list" in *"$NL$candidate$NL"* | *"$NL$candidate/"*) ;; *) continue ;; esac
      case "$touched_rows" in *"$NL$line$NL"*) break ;; esac
      touched_rows="${touched_rows:-$NL}$line$NL"
      touched_names="$touched_names$name "
      reviewer_for_surface "$name"
      [ -z "$REPLY" ] || touched_guarded=1
      case "$1" in high | *[!$LOWER]*) touched_guarded=1 ;; esac
      break
    done
  done
  set +f
}
# What stands between the last two quotes of a row.
row_values() {
  if ! whole "$1"; then
    REPLY=$(printf '%s' "$1" | sed -n 's/.*"\(.*\)".*/\1/p')
    return
  fi
  REPLY=${1%\"*}
  case "$REPLY" in *\"*) REPLY=${REPLY##*\"} ;; *) REPLY="" ;; esac
}
# One line per touched row, `<surface> <tier> <reviewer>`, reviewer `-` when the
# surface has none, in the order a refusal has always named them.
ordered_surfaces() {
  local line surface tier
  [ -n "$touched_rows" ] || return
  printf '%s' "${touched_rows#"$NL"}" | sort -u | while IFS= read -r line; do
    surface=${line%%:*}
    surface=${surface#"  "}
    row_values "$line"
    read -r tier _ <<<"$REPLY"
    reviewer_for_surface "$surface"
    printf '%s %s %s\n' "$surface" "$tier" "${REPLY:--}"
  done
}

# What the rest of the run will ask for, in one read. The change is the one the
# diff names; if it turns out to be another, its files are read one by one.
read_ahead() {
  local dir=$target path names=("${base}:docs/sdlc/risk.yaml")
  [ -n "$dir" ] || [ "$record_count" -ne 1 ] || dir="docs/sdlc/changes/$record_dirs"
  [ -z "$changed" ] || names[1]="${base}:docs/sdlc/verification-methods.yaml"
  set -- docs/sdlc/risk.yaml
  [ -z "$dir" ] || set -- "$@" "$dir/state.yaml" "$dir/review.yaml"
  [ -z "$dir" ] || [ -z "$changed" ] \
    || set -- "$@" "$dir/verification.yaml" "$dir/spec.md" "$dir/mutations.py" docs/sdlc/verification-methods.yaml
  for path in "$@"; do
    landing_name "$path"
    [ -z "$REPLY" ] || names[${#names[@]}]=$REPLY
  done
  read_once "${names[@]}"
}
{ read_ahead; } 2>/dev/null

# A risk table that does not land — removed or renamed in the index — would
# classify nothing and let every surface through. That is not "no surfaces
# touched"; it is a gate that cannot tell, and it says so.
landing_text docs/sdlc/risk.yaml
risk_tables=$REPLY
before_text docs/sdlc/risk.yaml
[ "$REPLY" = "$risk_tables" ] || risk_tables="$risk_tables$NL$REPLY"
touched_surfaces
[ "$risk_rows" -eq 1 ] \
  || { echo "docs/sdlc/risk.yaml has no surfaces in what this commit lands, so nothing can be classified"; exit 2; }

# --- which change is being judged --------------------------------------------
#
# Not "the first one with an in-flight status". That is what guard-stage.sh does
# and it did not survive contact with this repository: 23 changes sat at
# `reviewing` because that is where a change stops when nobody gets to it, which
# is the exact failure this gate exists for. Selecting by status would have made
# every commit answer for change 008. Change 202 closed them and the merge gate
# keeps main closed, but two branches in flight still both read as open.
#
# The diff says which change it is. A session working on a change edits that
# change's own directory, so the change directory the tree touches is the one
# being committed. Staged first — a commit stages the change it is committing,
# and two sessions working in one tree both have dirty change directories while
# only one of them is being committed — then dirty or untracked, which is the
# session that wrote its verdict and forgot to stage it. Falling back to a status
# scan would re-introduce the guess, so it does not.

named=$target
if [ -z "$target" ]; then
  # Against the same base as the digest: an amend's change directory may be
  # identical to HEAD's and still be the one the amended commit records. A
  # commit object is judged from its own diff alone — nothing outside it is
  # part of what it records.
  touched=$record_dirs
  count=$record_count
  if [ -z "$touched" ] && [ "$mode" != commit ]; then
    touched=$(git status --porcelain -- docs/sdlc/changes 2>/dev/null |
      sed -n 's|^...docs/sdlc/changes/\([^/]*\).*|\1|p' | sort -u)
    count=$(printf '%s' "$touched" | grep -c . || true)
  fi
  # A scrub. Removing a name from the repository means editing the records of
  # changes that are already closed, and those cannot be committed one at a
  # time: a review.yaml may not land without code, and a directory may not be
  # deleted. So one change may own the scrub, by adding a `scrub-names` file in
  # this very diff, and the other directories it touches are judged by two
  # questions only — does anything they add, or any path they add, still carry a
  # listed name, and did they lose one. That lets a record lose a name and
  # nothing else this gate protects: the owner's own review.yaml is still read
  # below, and still bound to the digest. By hand there is no commit to judge,
  # so a scrub is not recognised there.
  # A merge is judged by the exemption below it, as before; a merge cannot be
  # split, so the scrub block must not turn it into a refusal.
  scrub_merge=0
  if [ "$count" -gt 1 ] && [ "$mode" = commit ] && git rev-parse --verify --quiet "${commit}^2" >/dev/null 2>&1; then scrub_merge=1; fi
  if [ "$count" -gt 1 ] && [ "$mode" != byhand ] && [ "$scrub_merge" -eq 0 ]; then
    if [ "$mode" = commit ]; then scrub_range=("$base" "$commit"); else scrub_range=(--cached "$base"); fi
    scrub_diff() {
      git -c core.quotePath=false -c color.ui=false diff --no-ext-diff --no-textconv --text "${scrub_range[@]}" "$@"
    }
    scrub_added=$(scrub_diff -M --diff-filter=A --name-only -- docs/sdlc/changes) || { echo "the diff could not be read"; exit 2; }
    owners=$(printf '%s\n' "$scrub_added" | sed -n 's|^docs/sdlc/changes/\([^/]*\)/scrub-names$|\1|p')
    if [ -n "$owners" ] && [ "$(printf '%s\n' "$owners" | wc -l | tr -d ' ')" -eq 1 ]; then
      scrub_owner=$owners
      scrub_list=$(landing "docs/sdlc/changes/$scrub_owner/scrub-names" |
        sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' | grep -v -e '^#' -e '^$')
      scrub_all=$(scrub_diff -M --name-status -- docs/sdlc/changes) || { echo "the diff could not be read"; exit 2; }
      scrub_bad=""
      if [ -n "$scrub_list" ]; then
        while IFS= read -r scrub_dir; do
          [ "$scrub_dir" = "$scrub_owner" ] && continue
          scrub_content=$(scrub_diff -M -U0 -- "docs/sdlc/changes/$scrub_dir") || { echo "the diff could not be read"; exit 2; }
          # Statuses come from the whole tree so a directory rename reads as a
          # rename, not as a deletion here and an addition there.
          scrub_paths=$(printf '%s\n' "$scrub_all" | SCRUB_PREFIX="docs/sdlc/changes/$scrub_dir/" LC_ALL=C awk -F'\t' \
            'index($2, ENVIRON["SCRUB_PREFIX"]) == 1 || ($1 ~ /^R/ && index($3, ENVIRON["SCRUB_PREFIX"]) == 1)')
          scrub_gained=$(
            printf '%s\n' "$scrub_content" | LC_ALL=C awk '/^diff --git /{h=1;next} /^@@/{h=0;next} h==0 && /^\+/{print substr($0,2)}'
            printf '%s\n' "$scrub_paths" | LC_ALL=C awk -F'\t' '$1 ~ /^[AMR]/ {print $NF}'
          )
          scrub_lost=$(
            printf '%s\n' "$scrub_content" | LC_ALL=C awk '/^diff --git /{h=1;next} /^@@/{h=0;next} h==0 && /^-/{print substr($0,2)}'
            printf '%s\n' "$scrub_paths" | LC_ALL=C awk -F'\t' '$1 ~ /^[DR]/ {print $2}'
          )
          # A deletion, or a move into the owner's directory, which is one.
          scrub_gone=$(SCRUB_PREFIX="docs/sdlc/changes/$scrub_dir/" SCRUB_OWNER="docs/sdlc/changes/$scrub_owner/" LC_ALL=C awk -F'\t' \
            '$1 == "D" || ($1 ~ /^R/ && index($2, ENVIRON["SCRUB_PREFIX"]) == 1 && index($3, ENVIRON["SCRUB_OWNER"]) == 1) {print "x"}' <<<"$scrub_paths")
          if [ -n "$scrub_gone" ]; then
            scrub_bad="${scrub_bad}${scrub_dir}: ファイルを削除しています
"
          elif LC_ALL=C grep -q -i -F -f <(printf '%s\n' "$scrub_list") <<<"$scrub_gained"; then
            scrub_bad="${scrub_bad}${scrub_dir}: 名前を足しています
"
          elif ! LC_ALL=C grep -q -i -F -f <(printf '%s\n' "$scrub_list") <<<"$scrub_lost"; then
            scrub_bad="${scrub_bad}${scrub_dir}: 名前を 1 つも消していません
"
          fi
        done <<<"$touched"
        if [ -z "$scrub_bad" ]; then
          touched=$scrub_owner
          count=1
        else
          echo "❌ BLOCK — ${scrub_owner} の scrub は、他の変更ディレクトリを名前の削除以外に使っています
$(printf '%s' "$scrub_bad" | sed 's/^/    /')"
          exit 1
        fi
      fi
    fi
  fi
  if [ "$count" -gt 1 ]; then
    if [ "$mode" = commit ] && git rev-parse --verify --quiet "${commit}^2" >/dev/null 2>&1; then
      exit 0
    fi
    echo "この diff は複数の変更ディレクトリに触れています。1 コミットに 2 つの変更は、このゲートが解く問題ではありません:
$(printf '%s\n' "$touched" | sed 's/^/    /')"
    exit 2
  fi
  [ -n "$touched" ] && target="docs/sdlc/changes/$touched"
fi

# No change directory anywhere in the tree. A one-line fix is meant to look like
# this, and gating every small edit is how a gate gets switched off — but the
# surfaces where a mistake is unrecoverable, and the ones with a reviewer above,
# may not be edited under that cover. Their diffs need a change and its evidence,
# so a commit that carries neither is refused rather than passed.
if [ -z "$target" ] && [ "$mode" != byhand ] && [ -n "$changed" ]; then
  guarded=""
  [ "$touched_guarded" -eq 0 ] || guarded=$(ordered_surfaces | awk '$2 == "high" || $3 != "-" { print $1 }' | paste -sd, -)
  [ "$spawns_or_unsafe" -eq 1 ] && guarded="${guarded:+$guarded,}Command::new/unsafe"
  if [ -n "$guarded" ]; then
    echo "❌ BLOCK — 変更ディレクトリのない commit が ${guarded} に触れています
一行の修正でも、この面は検証の記録なしには着地しません。
  python3 scripts/change.py new <slug> --route <route> --features <id>"
    exit 1
  fi
fi
[ -z "$target" ] && exit 0
if [ "$mode" = commit ]; then
  lands "$target/state.yaml" || { echo "no such change directory in $commit: $target"; exit 2; }
else
  [ -d "$target" ] || { echo "no such change directory: $target"; exit 2; }
fi

landing_text "$target/state.yaml"
state_text=$REPLY
[ -n "$state_text" ] || { echo "$target has no state.yaml, so its route cannot be read"; exit 2; }
field "$state_text" route
route=$REPLY
# The route is spliced into the patterns below; a route that is not a plain
# word is not a route, whatever it would match.
case "$route" in
  "" | *[!a-z]*) echo "$target/state.yaml: route \`$route\` is not a plain lowercase word"; exit 2 ;;
esac
base_name "$target"
change=$REPLY
review="$target/review.yaml"

# Change 346 (#3): a change from 346 onward must record whether remaining
# follow-up work was filed to the backlog (`none` or `filed`) before closing
# as `done`, checked on both code commits and paper-trail-only close commits.
field "$state_text" status
state_status=$REPLY
change_number=""
numbered='^([0123456789]+)-'
[[ $change =~ $numbered ]] && change_number=${BASH_REMATCH[1]}
if [ "$state_status" = done ] && [ -n "$change_number" ] && [ "$((10#$change_number))" -ge 346 ]; then
  field "$state_text" remaining
  state_remaining=$REPLY
  case "$state_remaining" in
    none | filed) ;;
    *)
      echo "❌ BLOCK — ${change} · 残り作業の記録（remaining）が未記入です
変更を done にする前に、残り作業をバックログへ登録して state.yaml の remaining に \"filed\"、
残り作業がなければ \"none\" を記録してください（現在の値: ${state_remaining:-未記入}）。"
      exit 1
      ;;
  esac
fi

# --- the record, read from where the commit reads it --------------------------
#
# A verdict written to the working tree and never staged would let this gate say
# SHIP while HEAD received the old record, or none — the verdict outliving the
# code it judged, one file over. So a working-tree copy that differs from what
# lands is a refusal, not a source.
review_text=""
review_present=0
review_unstaged=0
review_landing_changed=0
# Read from the record below when there is one. Declared here because `set -u`
# is on and the first-view block prints it on a path that does not go through
# every branch that sets it.
rounds=1
carried=""
# Whether the record is changing in what lands — including being deleted, which
# is why this is asked before asking whether the record lands at all.
# The diff's own list says so for a change it named; for a directory the caller
# named, however it is spelled, git does.
case "$mode${named:+ named}" in
  "index named") git diff --no-ext-diff --no-textconv --cached --quiet "$base" -- "$review" 2>/dev/null || review_landing_changed=1 ;;
  "commit named") git diff --no-ext-diff --no-textconv --quiet "$base" "$commit" -- "$review" 2>/dev/null || review_landing_changed=1 ;;
  index | commit)
    case "$NL$record_paths$NL" in *"$NL$review$NL"*) review_landing_changed=1 ;; esac ;;
esac
if lands "$review"; then
  landing_text "$review"
  review_text=$REPLY
  review_present=1
  if [ "$mode" = index ]; then
    git diff --no-ext-diff --no-textconv --quiet -- "$review" 2>/dev/null || review_unstaged=1
  fi
elif [ -f "$review" ] && [ "$mode" = index ]; then
  review_unstaged=1
fi

# --- nothing outside the paper trail -----------------------------------------
#
# A commit that lands only the change's own documents — the intent, the spec,
# the plan, a state.yaml moving to done — has no code for a reviewer to judge,
# and asking for a verdict on an empty diff would make every stage 1 commit
# carry an approval of nothing. One exception, and it is the whole point: a
# review.yaml may not land on its own. A verdict committed apart from the code it
# judged is a record in HEAD describing code that is not there — so a record
# alone is judged against main instead (change 190, where the base is chosen).
if [ -z "$changed" ]; then
  if [ "$review_landing_changed" -eq 1 ]; then
    echo "❌ BLOCK — ${change} · 判定だけが commit されようとしています
${review} が変わる（または消える）のに、この commit にはコードの差分がありません。
判定は判断したコードと同じ commit に載せてください。"
    exit 1
  fi
  echo "review gate: ${change} の paper trail のみ。コードの差分がないので判定は不要です。"
  exit 0
fi

# --- the switch: evidence once the method table exists (change 242) ----------
#
# Read from the first parent, never from what lands: a commit is the one place
# that can edit its own judge, so the commit that adds the table is still judged
# by verdicts, and a commit cannot switch the evidence rule off by deleting the
# table — its parent still has it. History made before the table keeps the rule
# it was made under, which is what a re-judge past the reflog needs.
before_text docs/sdlc/verification-methods.yaml
methods_before=$REPLY
if names_methods "$methods_before"; then
  verification="$target/verification.yaml"
  # Both sides, the stricter wins: a table that drops a requirement in this very
  # diff is still judged by the requirement it dropped.
  landing_text docs/sdlc/verification-methods.yaml
  methods_now=$REPLY
  methods_union=$methods_before
  [ "$methods_now" = "$methods_before" ] || methods_union="$methods_before$NL$methods_now"
  require_methods() {
    required_methods "$route" "$methods_before" "$touched_names" "$spawns_or_unsafe"
    required_pairs=$REPLY
    [ "$methods_now" != "$methods_before" ] || return
    required_methods "$route" "$methods_now" "$touched_names" "$spawns_or_unsafe"
    required_pairs="$required_pairs$REPLY"
  }
  require_methods
  # The rule cannot be switched off: the parent has the table, so what lands
  # must too, or the next commit would be judged by verdicts again.
  if ! names_methods "$methods_now"; then
    echo "❌ BLOCK — ${change} · docs/sdlc/verification-methods.yaml を消すか、methods: を外しています
親の commit は検証の方式で判定されています。表が無くなると次の commit から判定の方式に戻るので、この commit は通しません。"
    exit 1
  fi
  # A route the table does not know asks for nothing, which would land a
  # mistyped route on no evidence. The verdict rule refused it too.
  section "$methods_union" routes
  field "$REPLY" "$route"
  if [ -z "$REPLY" ]; then
    echo "❌ BLOCK — ${change} · route \`${route}\` が docs/sdlc/verification-methods.yaml の routes: にありません
どの検証が要るかが決まらないので、この変更は判定できません。"
    exit 1
  fi
  landing_text "$target/spec.md"
  requirement_numbers "$REPLY"
  requirements=$REPLY
  if [ -z "$required_pairs" ] && [ -z "$requirements" ] && ! lands "$verification"; then
    evidence_line="検証 0 件 · diff ${digest}"
    evidence_note="route ${route} は決定的な検査のみを要求します"
  else
    if [ "$mode" = index ] && [ -f "$verification" ] && ! git diff --no-ext-diff --no-textconv --quiet -- "$verification" 2>/dev/null; then
      note "❌ BLOCK — ${change} · verification.yaml が stage されていません
検証記録は、それが検証するコードと同じ commit に載せてください: git add ${verification}"
    elif ! lands "$verification"; then
      branch_hint=""
      if [ -n "$branch_digest" ] && [ "$branch_digest" != "$digest" ]; then
        branch_hint="（ブランチ全体は ${branch_digest}）"
      fi
      note "❌ BLOCK — ${change} · 検証記録がありません
${verification} に、変更の主張ごとに検証（経験的・形式的）を 1 行ずつ書いてください。
形は docs/sdlc/templates/verification.yaml、diff は ${digest}${branch_hint} です。"
    else
      landing_text "$verification"
      record=$REPLY
      quoted "$record" digest
      recorded_digest=$REPLY
      # If this multi-commit branch records the cumulative branch digest, widen
      # surface and subprocess checks to the whole branch diff too so earlier
      # commits' high-risk surfaces are never skipped.
      if [ -n "$branch_digest" ] && [ "$recorded_digest" = "$branch_digest" ]; then
        changed="$changed$NL$(run_branch_diff --name-only)"
        touched_surfaces
        ! adds_child_or_unsafe run_branch_diff || spawns_or_unsafe=1
        require_methods
      fi
      if digest_is_stale; then
        branch_hint=""
        if [ -n "$branch_digest" ] && [ "$branch_digest" != "$digest" ]; then
          branch_hint="（ブランチ全体の diff は ${branch_digest}）"
        fi
        note "❌ BLOCK — ${change} · 検証記録が古い diff のものです
記録は diff ${recorded_digest:-（記録なし）} のもの、現在の diff は ${digest}${branch_hint}。
コードが変わったので、検証を走らせ直してください: python3 scripts/change.py verify"
      fi
      verification_check "$record" "$methods_union" "$requirements" "$change"
      note_missing_methods "$change" "$required_pairs" in-order
    fi
    if [ "${#problems[@]}" -gt 0 ]; then
      if [ "$show_all" -eq 1 ]; then printf '%s\n\n' "${problems[@]}"; else printf '%s\n' "${problems[0]}"; fi
      exit 1
    fi
    evidence_note="CI が branch の先頭で確かめます。変わっていない検証には、前の緑の run の結果を使います（scripts/run-obligations.sh）"
    if [ -n "$branch_digest" ] && [ "$recorded_digest" = "$branch_digest" ] && [ "$branch_digest" != "$digest" ]; then
      evidence_line="検証 $((verified_empirical + verified_formal)) 件（経験的 ${verified_empirical} · 形式的 ${verified_formal}）· diff ${branch_digest}（ブランチ全体）"
    else
      evidence_line="検証 $((verified_empirical + verified_formal)) 件（経験的 ${verified_empirical} · 形式的 ${verified_formal}）· diff ${digest}"
      if [ -n "$branch_digest" ] && [ "$branch_digest" != "$digest" ]; then
        evidence_note="$evidence_note
注意: 複数コミットの変更です。マージ時はブランチ全体（main との分岐点から）の diff ${branch_digest} が判定されます。マージ前に python3 scripts/change.py verify を実行してください。"
      fi
    fi
  fi
  printf '✅ SHIP  —  %s\n' "$change"
  printf '%s\n\n%s\n' "$evidence_line" "$evidence_note"
  exit 0
fi

# --- which reviewers this diff needs -----------------------------------------
#
# The route says the floor; the surfaces widen it. A route may ask for more than
# the files touched; it may never ask for less, which is why the two are unioned
# rather than one overriding the other.

# The route's reviewer set, from whichever side of the diff asks for more.
# Before change 035 the column said whether a person had to sign off, `yes` or
# `no`; the first commit judged by this gate found that spelling on both sides
# of its diff — the table that renames it was not landed yet — and was refused
# for a route the table did have. The old words are read as the reviewer sets
# they meant: `yes`, a person must look, is `full`; `no` is `none`, and the
# surfaces the diff touches still widen it. A value in neither vocabulary is
# passed over; a route readable on neither side is exit 2.
as_set() { case "$1" in yes) REPLY=full ;; no) REPLY=none ;; *) REPLY=$1 ;; esac; }
rank() { case "$1" in full) REPLY=2 ;; craft) REPLY=1 ;; none) REPLY=0 ;; *) REPLY=-1 ;; esac; }
read_rules() {
  local path names=()
  for path in docs/sdlc/routes.yaml docs/sdlc/review-rounds.yaml; do
    names[${#names[@]}]="${base}:$path"
    landing_name "$path"
    [ -z "$REPLY" ] || names[${#names[@]}]=$REPLY
  done
  read_once "${names[@]}"
}
{ read_rules; } 2>/dev/null
reviewer_set=""
widest=-1
for side in landing_text before_text; do
  "$side" docs/sdlc/routes.yaml
  first_of "$REPLY" "  $route: \"([^$NL]*)\"" "s/^  $route: \"\(.*\)\"$/\1/p"
  set -f
  set -- $REPLY
  set +f
  # Exactly five, and not "at least five". The copy of this script that judges a
  # commit is `refs/heads/main:scripts/check-review.sh`, which
  # .githooks/reference-transaction runs instead of the tree's own — a commit is
  # the one place that can edit its own judge. That copy requires exactly five,
  # so a tolerant parser here would only hide a route table the real judge
  # cannot read. Measured: change 064 added a sixth column, this script accepted
  # it, and every commit with a code diff on that branch was refused for a route
  # the table plainly had.
  [ "$#" -eq 5 ] || continue
  as_set "$5"
  candidate=$REPLY
  rank "$candidate"
  if [ "$REPLY" -gt "$widest" ]; then
    reviewer_set=$candidate
    widest=$REPLY
  fi
done
if [ -z "$reviewer_set" ]; then
  echo "route \`$route\` is not in docs/sdlc/routes.yaml on either side of this diff, or is not the 5 positional values with a reviewer set of full/craft/none"
  exit 2
fi

# The review-round ceiling, from docs/sdlc/review-rounds.yaml — its own file
# rather than a sixth column, for the reason just above. Read from the same two
# sides and the STRICTER, the smaller number, wins, for the mirror of the reason
# the reviewer set takes the wider one: raising your own ceiling inside the diff
# being judged is the move this has to be closed against. A route with no row on
# either side is 2, because a table that refuses to load must not be able to
# block every commit in the repository.
round_ceiling=""
for side in landing_text before_text; do
  "$side" docs/sdlc/review-rounds.yaml
  first_of "$REPLY" "  $route: \"([0-9][0-9]*)\" *(#[^$NL]*)?" "s/^  $route: \"\([0-9][0-9]*\)\" *\(#.*\)\{0,1\}$/\1/p"
  candidate=$REPLY
  [ -n "$candidate" ] || continue
  if [ -z "$round_ceiling" ] || [ "$candidate" -lt "$round_ceiling" ]; then
    round_ceiling=$candidate
  fi
done
[ -n "$round_ceiling" ] || round_ceiling=2

required=""
need() { case " $required " in *" $1 "*) ;; *) required="$required $1" ;; esac; }

case "$reviewer_set" in
  full) need rust-reviewer; need subprocess-safety-reviewer ;;
  craft) need rust-reviewer ;;
  none) ;;
  *) echo "route \`$route\` names reviewer set \`$reviewer_set\`, which is not full/craft/none"; exit 2 ;;
esac

surfaces=$(ordered_surfaces)
while read -r _ _ reviewer; do
  [ -n "$reviewer" ] && [ "$reviewer" != "-" ] && need "$reviewer"
done <<<"$surfaces"
[ "$spawns_or_unsafe" -eq 1 ] && need subprocess-safety-reviewer

required=${required# }

# --- the refusals, cheapest first --------------------------------------------
#
# Ordered so that fixing the reason that is named makes the next one answerable
# rather than merely revealing it: an unstaged or absent review.yaml makes the
# rest unanswerable, a missing reviewer makes its verdict unanswerable, and so
# on. The sequence terminates instead of ping-ponging.

problems=()
note() { problems+=("$1"); }

if [ -n "$required" ] && [ "$review_unstaged" -eq 1 ]; then
  note "❌ BLOCK — ${change} · review.yaml が stage されていません
${review} の working tree の内容と、この commit が記録する内容が違います。
判定は判断したコードと同じ commit に載せてください: git add ${review}"
fi

if [ -n "$required" ] && [ "$review_present" -eq 0 ] && [ "$review_unstaged" -eq 0 ]; then
  note "❌ BLOCK — ${change} · レビュー記録がありません
${review} が必要です。必要なレビュアー: ${required}
それぞれを走らせ、判定と diff の digest (${digest}) を書いてください。"
fi

if [ "$review_present" -eq 1 ]; then
  quoted "$review_text" digest
  recorded_digest=$REPLY
  recorded_rows=$(printf '%s\n' "$review_text" | grep -E '^  [a-z-]+: "')

  # Every recorded line is judged, not only the required ones. A verdict
  # attributed to a reviewer that does not exist is the shape a fabricated
  # approval takes, and a do-not-approve from a reviewer the route did not ask
  # for is still a do-not-approve: it was run, it found something, and a gate
  # that shipped over it while printing its Important count would be lying in
  # its own first line.
  seen=""
  while IFS= read -r recorded; do
    reviewer=${recorded%%:*}
    reviewer=${reviewer// /}
    [ -z "$reviewer" ] && continue
    # One line per reviewer. `field` reads the first, so a second line for the
    # same name — an approve above a do-not-approve — would be the one nobody
    # reads, and the display would show the reviewer twice as passing.
    case " $seen " in
      *" $reviewer "*)
        note "❌ BLOCK — ${change} · ${reviewer} の判定が 2 行あります
review.yaml はレビュアーごとに 1 行です。どちらが本当の判定か、記録からは読めません。"
        continue ;;
    esac
    seen="$seen $reviewer"
    if ! lands ".claude/agents/${reviewer}.md"; then
      note "❌ BLOCK — ${change} · ${reviewer} は定義されていないレビュアーです
.claude/agents/${reviewer}.md がありません。判定は実在するレビュアーのものでなければ、
記録されていることが担保にならなくなります。"
      continue
    fi
    field "$review_text" "$reviewer"
    line=$REPLY
    set -f
    set -- $line
    set +f
    if [ "$#" -ne 3 ]; then
      note "❌ BLOCK — ${change} · ${reviewer} の判定が <verdict> <important> <nits> の 3 値ではありません
読めた値: ${line}"
      continue
    fi
    case "$2$3" in
      *[!0-9]*)
        note "❌ BLOCK — ${change} · ${reviewer} の Important と nits が数字ではありません
読めた値: ${line}"
        continue
        ;;
    esac
    case "$1" in
      approve | approve-with-nits) ;;
      do-not-approve)
        note "❌ BLOCK — ${change} · ${reviewer} が do-not-approve を出しています
Important ${2} 件。判定を出した根拠を直してから再レビューしてください。"
        continue
        ;;
      *)
        note "❌ BLOCK — ${change} · ${reviewer} の判定 \`${1}\` は approve / approve-with-nits / do-not-approve のいずれでもありません"
        continue
        ;;
    esac
    if [ "$2" != "0" ]; then
      note "❌ BLOCK — ${change} · ${reviewer} が Important を ${2} 件出しています
REVIEW.md の Important は「間違っている、危険、文書化された保証を壊す」です。
nit は blocking しませんが、Important は直してから commit してください。"
      continue
    fi
  done <<<"$recorded_rows"

  for reviewer in $required; do
    field "$review_text" "$reviewer"
    if [ -z "$REPLY" ]; then
      note "❌ BLOCK — ${change} · ${reviewer} の判定がありません
このルート (${route}) と変更されたファイルは ${reviewer} を必要とします。
必要なレビュアー: ${required}"
    fi
  done

  # A record that is required, or one that is being written in this commit,
  # has to be about this diff. A record nobody asked for and nobody touched —
  # a docs commit on a change reviewed earlier — is left alone and not shown.
  if { [ -n "$required" ] || [ "$review_landing_changed" -eq 1 ]; } && digest_is_stale; then
    note "❌ BLOCK — ${change} · 判定が古い diff のものです
判定は diff ${recorded_digest:-（記録なし）} のもの、現在の diff は ${digest}。
古い承認は無い承認より悪いので、再レビューしてから commit してください。
main の取り込みでこの diff になったのなら、再判定は review.yaml だけの commit で branch に載せられます。digest は branch で bash scripts/check-review.sh --against main が示す現在の diff です。"
  fi

  # --- and how many times has this gone back? ---------------------------------
  #
  # The refusal above is the one that loops. It is correct — a verdict about
  # another diff is not a verdict — but combined with taking a nit it does not
  # terminate: the edit that satisfies a nit moves the digest, the digest voids
  # both approvals, the next round produces another nit. Change 060 spent
  # nineteen rounds there and its last behaviour change was round 17.
  #
  # So `rounds:` is counted against the route's ceiling, and past it there is
  # exactly one way on that is not another round: move the open nits into
  # `carried:` and land. That makes this a forcing function toward shipping
  # rather than one more obstacle — which matters, because the change it stops
  # is by definition one that has already been approved several times.
  #
  # `rounds:` is self-reported, like `attempts` in state.yaml. There is no way
  # to derive it: every round of the loop happens before any commit, so this
  # script sees only the last one. What it can do is be impossible to miss
  # while the loop is running — the count prints on every run, and this script
  # is run by hand every round. That is the design: the number is a mirror
  # first and a gate second.
  first_of "$review_text" "rounds: ([0-9]*) *(#[^$NL]*)?" 's/^rounds: \([0-9]*\) *\(#.*\)\{0,1\}$/\1/p'
  rounds=$REPLY
  [ -n "$rounds" ] || rounds=1
  list_items "$review_text" carried
  carried=$REPLY
  if [ "$rounds" -gt "$round_ceiling" ] && [ -z "$carried" ]; then
    note "❌ BLOCK — ${change} · レビューが ${rounds} 巡目です（route ${route} の上限は ${round_ceiling}）
ここから先、もう一巡しても終わりません。nit を取り込むと digest が動き、
その nit に付いてきた承認が消えて、次の巡回が買われるだけです。

出口は 1 つだけで、それは「もう一度レビューする」ではありません:
review.yaml に carried: を書き、未処理の nit をそこへ移して着地させてください。
本当に Important が残っているなら、それは nit ではないので直してください。
どちらでもないなら handoff.md を書いて人に渡してください。"
  fi

  # --- and can a person read what was left? ----------------------------------
  #
  # A carried finding is the reviewer's shorthand, kept verbatim for the change
  # that takes it up. It is not something a person can act on, and it was the
  # only text there was: closing change 083, a session reported "carry した nit
  # が7件" and a list of English file-and-line notes (sdlc 085). So each one
  # carries a `person:` line — plain Japanese, what goes wrong and whether the
  # person has to act — and that is the line a report is written from. Judged
  # when the record is judged at all, like the digest above.
  if { [ -n "$required" ] || [ "$review_landing_changed" -eq 1 ]; } && [ -n "$carried" ]; then
    while IFS=$'\037' read -r id person _; do
      [ -n "$id" ] || continue
      problem=""
      if [ -z "$person" ]; then
        problem="人が読む説明がありません"
      # Kana or kanji, by their UTF-8 lead bytes — not "any non-ASCII byte",
      # which the ` · ` in every carried id and an em dash both satisfy, so a
      # reviewer's English line pasted here would pass as the person's.
      elif ! printf '%s' "$person" | LC_ALL=C grep -E "$JAPANESE_LEAD_BYTES" >/dev/null; then
        problem="説明に日本語がありません"
      else
        jargon=$(printf '%s' "$person" | LC_ALL=C grep -i -o -w -E "$HARNESS_WORDS" | head -1)
        [ -n "$jargon" ] && problem="説明に、レビューの仕組みの中でしか通じない言葉 \`${jargon}\` が入っています"
      fi
      [ -n "$problem" ] || continue
      note "❌ BLOCK — ${change} · 残した指摘 ${id}: ${problem}
review.yaml の carried: の各項目のすぐ下に、4 字下げで書いてください:
    person: \"<何が・どんな時に起きるか。対応が要るか>\"
レビュアーの原文は、それを直す後の変更のための記録です。人への報告はこの行から書きます。"
    done < <(carried_items)
  fi
fi

if [ "${#problems[@]}" -gt 0 ]; then
  if [ "$show_all" -eq 1 ]; then
    printf '%s\n\n' "${problems[@]}"
  else
    printf '%s\n' "${problems[0]}"
  fi
  exit 1
fi

# --- the first-view block ----------------------------------------------------
#
# A verdict line, then what was checked, then findings only if there are any.
# Whether it shipped is the first thing on the first line, because that is the
# question, and everything after it is the evidence for the answer.

important_total=0
nit_total=0
passes=""
if [ "$review_present" -eq 1 ] && [ -n "$required" ]; then
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    reviewer=${line%%:*}
    reviewer=${reviewer// /}
    field "$review_text" "$reviewer"
    set -f
    set -- $REPLY
    set +f
    [ "$#" -eq 3 ] || continue
    important_total=$((important_total + $2))
    nit_total=$((nit_total + $3))
    mark="✓"
    [ "$3" != "0" ] && mark="⚠"
    passes="$passes  ${reviewer%%-*} $mark"
  done <<<"$recorded_rows"
fi

printf '✅ SHIP  —  %s\n' "$change"
if [ -n "$required" ]; then
  printf '%s Important · %s Nits · reviewed at diff %s\n' "$important_total" "$nit_total" "$digest"
  # The round count prints even when it is 1 of 2. A number that only appears
  # once it is a problem is a number nobody has a baseline for, and this one's
  # whole job is to be noticed two rounds before it refuses.
  printf 'round %s of %s\n' "$rounds" "$round_ceiling"
  printf '\npasses %s\n' "$passes"
else
  printf '%s Important · %s Nits · diff %s\n' "$important_total" "$nit_total" "$digest"
  printf '\npasses  route %s は決定的な検査のみを要求します\n' "$route"
fi

findings=""
[ -n "$required" ] && [ -n "$carried" ] && findings=$(carried_items | head -n "$MAX_FINDINGS")
if [ -n "$findings" ]; then
  # The person's line where there is one. A record written before 085 has
  # only the reviewer's, and showing that is better than showing nothing.
  printf '\n直さずに残した点（どれも着地は止めない）\n'
  while IFS=$'\037' read -r _ person raw; do
    shown=${person:-$raw}
    printf '  · %s\n' "$(printf '%s' "$shown" | cut -c1-"$FINDING_CHARS")"
  done <<<"$findings"
fi
# operon: end of scripts/check-review.sh
