#!/usr/bin/env python3
"""The record of a change, in five commands. Change 388.

    python3 scripts/change.py new reset-chip --route bugfix --features session-column
    python3 scripts/change.py approve --person "store を直して" --surface store
    python3 scripts/change.py verify
    python3 scripts/change.py close --remaining none
    python3 scripts/change.py check

new      opens docs/sdlc/changes/NNN-slug with the next free number and the
         files its route needs, from docs/sdlc/templates.
approve  appends one `approve` line, at the digest of what is approved.
verify   runs the change's obligations, then writes the digest they held on.
         Changed translations are then read back, as advice alone; with a key
         they go to the Decisions API (scripts/check-translations.py).
close    marks the change done, in the commit that carries its last work.
check    asks every gate that would refuse later and prints it all at once.

Why: nothing here was written by a command. In the seven weeks before this, the
gate refused at least 68 commits for a stale digest, 48 commits touched nothing
but a verification.yaml, and 36 only closed a record.

NO GATE LIVES HERE. The commit that would be made is written to the object
store, no ref moves, and main's own scripts/check-review.sh judges it, as
.githooks/reference-transaction will. The rest is asked of the script that asks
it later.

A DIGEST SAYS THE OBLIGATIONS RAN ON THAT DIFF. `verify` is the only writer of
one, it runs them every time, and no option skips them. A refusal leaves the
index and the record as they were. The digest is of the code alone: an obligation
or a mutant that is added after it is CI's to run.

Exit 0 done, 1 refused, 2 usage or a question that could not be asked.
"""

import argparse
import datetime
import fcntl
import hashlib
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHANGES = "docs/sdlc/changes"
CODE = ("--", ".", ":(exclude)" + CHANGES)
MAINS = ("refs/heads/main", "refs/remotes/origin/main")
TIERS = ("low", "medium", "high")
FETCH_SECONDS = "60"
RECORD_TEST_SECONDS = "1800"
TRANSLATIONS = "src/i18n_tables.rs"
SHOWN = 12

# git resolves what a hook exports before the directory it is run in. The other
# three are what .githooks/reference-transaction judges under.
POINTERS = ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_PREFIX", "GIT_OBJECT_DIRECTORY")
ENV = {name: value for name, value in os.environ.items() if name not in POINTERS}
ENV.update(GIT_NO_REPLACE_OBJECTS="1", GIT_GRAFT_FILE="/dev/null", GIT_ADVICE="0")
AUTHOR = dict(ENV, GIT_AUTHOR_NAME="operon-change", GIT_AUTHOR_EMAIL="change@operon.invalid",
              GIT_COMMITTER_NAME="operon-change", GIT_COMMITTER_EMAIL="change@operon.invalid")

# Record tests CI runs and .claude/hooks/gate-commit.sh does not, so a mistake
# they catch costs a push. The first failed nine of them.
CI_RECORD_TESTS = (
    "a_change_that_alters_a_feature_updates_its_spec",
    "every_change_from_313_names_features_that_exist",
    "every_change_from_346_records_remaining_work",
    "every_change_directory_carries_its_state",
    "feature_documents_are_in_their_language_and_name_real_code",
    "every_japanese_literal_is_a_message_or_named_data",
)

DIGEST = re.compile(r"\b[0-9a-f]{16}\b")
VERIFY = "python3 scripts/change.py verify"
NEW = "python3 scripts/change.py new <slug> --route <route> --features <id>"
APPROVE = 'python3 scripts/change.py approve --person "<その言葉>" --surface %s'
TAKE_MAIN_IN = """git merge --no-commit --no-ff origin/main   (競合は解決して git add)
%s
git commit --no-edit""" % VERIFY


class Refusal(Exception):
    """What the session has to read, with the exit code."""

    def __init__(self, text, code=1):
        super().__init__(text)
        self.code = code


def say(text):
    print(text, flush=True)


def run(*command):
    """One of the repository's own scripts: its status, and all it said."""
    child = subprocess.run(command, cwd=ROOT, env=ENV, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return child.returncode, child.stdout.decode("utf-8", "replace").strip()


def git(*arguments, data=b"", env=ENV, raw=False, missing=False):
    """What git prints. A failure is a refusal, or "" where `missing` allows it."""
    child = subprocess.run(["git", "-c", "core.quotePath=false", "-c", "color.ui=false", *arguments],
                           cwd=ROOT, env=env, input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if child.returncode:
        if missing:
            return ""
        raise Refusal("git %s: %s" % (arguments[0], child.stderr.decode("utf-8", "replace").strip()), 2)
    return child.stdout if raw else child.stdout.decode("utf-8", "surrogateescape").rstrip("\n")


def read(path):
    try:
        return (ROOT / path).read_text(encoding="utf-8")
    except FileNotFoundError:
        return ""
    except UnicodeDecodeError:
        raise Refusal("%s に UTF-8 として読めない文字があります。" % path, 2)


def write(path, text):
    (ROOT / path).write_text(text, encoding="utf-8")


def held(path):
    return (ROOT / path).read_bytes() if (ROOT / path).exists() else None


def put_back(path, before):
    if before is None:
        (ROOT / path).unlink(missing_ok=True)
    else:
        (ROOT / path).write_bytes(before)


def staged(folder, texts):
    """Writes them and stages the record. When that fails, they are as before."""
    before = {path: held(path) for path in texts}
    try:
        for path, text in texts.items():
            write(path, text)
        git("add", "--", folder)
    except BaseException:
        for path, old in before.items():
            put_back(path, old)
        raise


def field(text, key):
    found = re.search(r'(?m)^  %s: "([^"]*)"' % key, text)
    return found[1] if found else ""


def with_field(text, key, value):
    text, count = re.subn(r'(?m)^(  %s: )"[^"]*"' % key, lambda at: '%s"%s"' % (at[1], value), text, count=1)
    if not count:
        raise Refusal("state.yaml に `%s:` の行がありません。docs/sdlc/templates/state.yaml と比べてください。" % key)
    return text


def with_digest(text, value):
    text, count = re.subn(r'(?m)^digest: *"[^"]*"', 'digest: "%s"' % value, text, count=1)
    return text if count else 'digest: "%s"\n%s' % (value, text)


# --- what the branch is ------------------------------------------------------


def on_branch():
    return git("symbolic-ref", "-q", "--short", "HEAD", missing=True)


def heads():
    """HEAD, and the side a merge that is open takes in."""
    found = (git("rev-parse", "-q", "--verify", name, missing=True) for name in ("HEAD", "MERGE_HEAD"))
    return [sha for sha in found if sha]


def fork():
    """Where the branch left main. The gate asks the local main alone; origin's
    is asked too, so a local main that is behind shows here and not in CI."""
    bases = {git("merge-base", main, head, missing=True) for main in MAINS for head in heads()} - {""}
    if not bases:
        raise Refusal("main との分岐点が分かりません。`git fetch origin main` してください。", 2)
    return git("merge-base", "--independent", *sorted(bases)).split("\n")[0]


def paths_in(*outputs):
    return sorted(set("\0".join(outputs).split("\0")) - {""})


def touched(*under):
    """Every file the branch changes, committed or not."""
    return paths_in(git("diff", "--name-only", "--no-renames", "-z", fork(), "--", *under),
                    git("ls-files", "--others", "--exclude-standard", "-z", "--", *under))


def loose(change):
    """What a commit would leave behind, the record's own files aside."""
    left = paths_in(git("diff", "--name-only", "-z"), git("ls-files", "--others", "--exclude-standard", "-z"))
    return [path for path in left if not change or not path.startswith("%s/%s/" % (CHANGES, change))]


def find(wanted=None):
    """The change this branch works on, or None when it has no record."""
    names = {entry.name for entry in (ROOT / CHANGES).iterdir() if entry.is_dir()}
    if wanted:
        wanted = Path(wanted).name
        found = sorted(name for name in names if wanted in (name, name[:3], name[4:]))
        if not found:
            raise Refusal("%s/ に %s がありません。" % (CHANGES, wanted), 2)
    else:
        found = sorted({path.split("/")[3] for path in touched(CHANGES)} & names)
        # A record main already had is another change's, unless the branch is named for it.
        found = [name for name in found if on_branch().endswith("/" + name)] or [
            name for name in found if not git("ls-tree", fork(), "--", "%s/%s" % (CHANGES, name))]
    if len(found) > 1:
        raise Refusal("どの変更か決められません。番号を渡してください: " + ", ".join(found), 2)
    return found[0] if found else None


def surfaces(paths):
    """The rows of docs/sdlc/risk.yaml those paths fall under."""
    rows = re.findall(r'(?m)^  ([a-z-]+): "(\w+) (\w+) (\w+) (\S+)"', read("docs/sdlc/risk.yaml"))
    return {name: (tier, autonomy, screen) for name, tier, autonomy, screen, listed in rows
            if any(path == one or path.startswith(one + "/") for one in listed.split(",") for path in paths)}


def standing(paths):
    """The risk and the autonomy of the highest of those rows."""
    rows = list(surfaces(paths).values()) or [("low", "full", "no")]
    return max(rows, key=lambda row: TIERS.index(row[0]))[:2]


def routes():
    """{route: (its stages, its attempt ceiling)}"""
    rows = re.findall(r'(?m)^  ([a-z]+): "(\S+) (\d+) ', read("docs/sdlc/routes.yaml"))
    return {name: (stages.split(","), ceiling) for name, stages, ceiling in rows}


# --- what the git hook will say ----------------------------------------------


def digest(tree):
    """The branch's whole diff, hashed as scripts/check-review.sh hashes it: the
    one digest it takes both on each commit of a branch and on the merge that
    lands them all."""
    diff = git("diff", "--no-ext-diff", "--no-textconv", "--text", fork(), tree, *CODE, raw=True)
    diff = re.sub(rb"(?m)^@@ -\d+(,\d+)? \+\d+(,\d+)? @@", b"@@", diff)
    diff = re.sub(rb"(?m)^index [0-9a-f]+\.\.[0-9a-f]+", b"index", diff)
    return hashlib.sha256(diff).hexdigest()[:16]


def tree_with(change=None, texts=None):
    """The tree `git commit` would record: the index, the change directory as it
    is on disk, and `texts` in place of what those paths hold. The index the
    session sees is not touched."""
    if git("ls-files", "--unmerged"):
        raise Refusal("競合が残っています。解決して `git add` してください。")
    tree = git("write-tree")
    if not change:
        return tree
    with tempfile.TemporaryDirectory() as scratch:
        env = dict(ENV, GIT_INDEX_FILE=os.path.join(scratch, "index"))
        git("read-tree", tree, env=env)
        git("add", "--", "%s/%s" % (CHANGES, change), env=env)
        for path, text in (texts or {}).items():
            blob = git("hash-object", "-w", "--stdin", data=text.encode("utf-8"))
            git("update-index", "--add", "--cacheinfo", "100644,%s,%s" % (blob, path), env=env)
        return git("write-tree", env=env)


def proposed(tree):
    """The commit that tree would become, in the object store alone."""
    parents = heads()
    if len(parents) == 1 and tree == git("rev-parse", "HEAD^{tree}"):
        return parents[0]
    named = [word for parent in parents for word in ("-p", parent)]
    return git("commit-tree", tree, *named, "-m", "what would be committed", env=AUTHOR)


def judge(commit):
    """What the git hook will say about it: main's gate, not this tree's."""
    for main in MAINS:
        gate = git("cat-file", "blob", main + ":scripts/check-review.sh", missing=True)
        if gate:
            break
    else:
        raise Refusal("main の scripts/check-review.sh を読めません。", 2)
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".sh") as copy:
        copy.write(gate + "\n")
        copy.flush()
        return run("bash", copy.name, "--commit", commit, "--all")


def code_is_staged():
    return bool(git("diff", "--cached", "--name-only", "HEAD", *CODE))


def way_out(change):
    """The three states in which the gate takes no digest, and what ends each. It
    measures against another commit than the fork in them, so nothing else it
    says there is worth showing."""
    if len(heads()) > 1:
        return ("取り込む main に変更記録が無いので、この記録は同じコミットに載せられません。",
                "git restore --staged %s/%s\ngit commit --no-edit\n%s" % (CHANGES, change, VERIFY))
    base = git("merge-base", MAINS[0], "HEAD", missing=True)
    if base and base != fork():
        held = re.search(r"(?m)^worktree (.*)\nHEAD .*\nbranch refs/heads/main$",
                         git("worktree", "list", "--porcelain"))
        return ("手元の main が、この branch の分岐点より古いままです。",
                "cd %s && git pull --ff-only origin main" % held[1] if held else "git fetch origin main:main")
    if not code_is_staged() and git("rev-list", "-1", MAINS[0], "^HEAD", missing=True):
        return ("記録だけのコミットは main の先端との差分で判定されますが、main は先に進んでいます。", TAKE_MAIN_IN)
    return None


def findings(said):
    """What a gate refuses, one by one. A refusal without a word is still one."""
    return [part.strip() for part in said.split("\n\n") if part.strip()] or ["ゲートが理由を言わずに拒否しました。"]


def objections(change, texts=None):
    """The commit that would be made with the right digest in its record, and
    what the hook would refuse in it: [(what, what ends it)]."""
    texts = dict(texts or {})
    path = "%s/%s/verification.yaml" % (CHANGES, change)
    if change and read(path):
        texts[path] = with_digest(read(path), digest(tree_with()))
    commit = proposed(tree_with(change, texts))
    status, said = judge(commit)
    if not status:
        return commit, []
    if not change:
        how = "%s\n(前の記録を続けるなら %s <番号>)" % (NEW, VERIFY)
        return commit, [(DIGEST.sub("…", part), how) for part in findings(said)]
    out = way_out(change)
    # A digest printed is a digest typed in.
    return commit, [out] if out else [
        (DIGEST.sub("…", part), "%s/%s の記録を直して %s" % (CHANGES, change, VERIFY)) for part in findings(said)]


def cannot_land(commit):
    """What CI's first step would refuse, or None. The caller has fetched."""
    status, said = run("bash", "scripts/check-landing.sh", commit)
    if status == 2:
        say("· 着地の判定はできませんでした: " + said.split("\n")[-1])
    if status != 1:
        return None
    # What it says about a digest is that overlap, and this branch's own is right.
    rest = [part for part in findings(said) if not DIGEST.search(part)]
    return "\n".join(["origin/main が先に進み、この branch と重なる変更があります。"] + rest)


# --- what the other scripts will say -----------------------------------------


def stale(change):
    """Whether the record is about another diff than the one that would land."""
    text = read("%s/%s/verification.yaml" % (CHANGES, change))
    recorded = re.search(r'(?m)^digest: *"([^"]*)"', text)
    return bool(text) and (not recorded or recorded[1] != digest(tree_with()))


def approved_by_a_person(folder):
    """Whether the last thing a person said of a surface, or of the plan, was yes."""
    said = re.findall(r"(?m)^[^#\s]\S* person (\S+) \S+ \S+ (\S+)", read(folder + "/approvals.log"))
    return lambda surface: [verdict for about, verdict in said if about in (surface, "plan")][-1:] == ["approve"]


def shortcomings(change):
    """What is missing in the record itself, and the readiness its plan earns."""
    folder = "%s/%s" % (CHANGES, change)
    state = read(folder + "/state.yaml")
    found = not_staged(loose(change))
    if stale(change):
        found.append(("verification.yaml の digest は今の diff のものではないか、ありません。", VERIFY))
    status, said = run("bash", "scripts/check-approvals.sh", folder)
    if status:
        found.append((said, APPROVE % "<面>"))
    # No gate asks this of a change without an approved plan, and one of the
    # fourteen that touched such a surface since 343 landed without a word.
    approved = approved_by_a_person(folder)
    for surface, row in surfaces(touched()).items():
        if row[1] == "paused" and not approved(surface):
            found.append(("%s は人が決める面ですが、人の承認の行がありません。" % surface, APPROVE % surface))
    verdict = "go"
    if "design" in routes().get(field(state, "route"), ([], ""))[0]:
        status, said = run("bash", "scripts/check-readiness.sh", folder)
        verdict = {0: "go", 2: "conditional"}.get(status, "no-go")
        if verdict == "no-go":
            found.append((said, "plan.md (か spec.md) を直す"))
    return found, verdict


def not_staged(left):
    if not left:
        return []
    more = " ほか %d 件" % (len(left) - SHOWN) if left[SHOWN:] else ""
    return [("ステージしていない変更があります: " + ", ".join(left[:SHOWN]) + more, "git add (コミットしないものは退ける)")]


def record_tests():
    """The tests that read the records: the commit gate's list, and CI's."""
    names = re.findall(r"\btests::([a-z0-9_]+)", read(".claude/hooks/gate-commit.sh"))
    names = list(dict.fromkeys(names + list(CI_RECORD_TESTS))) if names else []
    source = read("src/tests.rs")
    gone = [name for name in names if "fn %s(" % name not in source]
    if gone or not names:
        return [("記録テストの一覧が古くなっています: " + (", ".join(gone) or "gate-commit.sh から 1 件も読めません"),
                 ".claude/hooks/gate-commit.sh と scripts/change.py の一覧を直す")]
    say("記録テスト %d 件を実行しています (初回はビルドに数分かかります)。" % len(names))
    status, said = run("bash", "scripts/run-bounded.sh", RECORD_TEST_SECONDS, "cargo", "test", "--locked", "-q", "--",
                       "--exact", *("tests::" + name for name in names))
    failed = re.findall(r"(?ms)^---- tests::(\w+) stdout ----\n(.*?)(?=^---- tests::|^failures:$|\Z)", said)
    if failed:
        return [("%s\n%s" % (name, "\n".join(why.strip().split("\n")[:SHOWN])), "cargo test --locked " + name)
                for name, why in failed]
    passed = sum(int(count) for count in re.findall(r"(?m)^test result: ok\. (\d+) passed", said))
    if status or passed != len(names):
        tail = "\n".join(said.split("\n")[-SHOWN:])
        return [("記録テストは %d 件中 %d 件しか通っていません。\n%s" % (len(names), passed, tail), "cargo test --locked")]
    return []


def listed(problems):
    lines = []
    for number, (what, how) in enumerate(problems, 1):
        lines.append("%d. %s" % (number, what.replace("\n", "\n   ")))
        if how:
            lines.append("   → " + how.replace("\n", "\n     "))
    return "\n".join(lines)


# --- the commands ------------------------------------------------------------


def new(options):
    branch = on_branch()
    if not branch:
        raise Refusal("branch の上で実行してください。", 2)
    if find():
        raise Refusal("この branch の記録は %s/%s です。" % (CHANGES, find()))
    held = re.match(r"[a-z]+/(\d{3}-.+)$", branch)
    name = options.slug or (held[1] if held else "")
    if not re.fullmatch(r"[a-z0-9][a-z0-9._-]*", name):
        raise Refusal("slug を英小文字・数字・ハイフンで渡してください: " + NEW, 2)
    if held and name not in (held[1], held[1][4:]):
        raise Refusal("branch は %s です。slug を省くか、同じ名前にしてください。" % held[1])
    name = held[1] if held else name
    known = re.findall(r"(?m)^  - id: (\S+)", read("docs/features/index.yaml"))
    features = (options.features or "").split()
    if not features or features != ["none"] and set(features) - set(known):
        raise Refusal("--features に触れる機能の id を空白区切りで渡してください (無ければ none): " + " ".join(known), 2)
    if options.route not in routes():
        raise Refusal("--route は次のどれかです: " + " ".join(routes()), 2)
    numbered = re.match(r"\d{3}-", name)
    # Held until the directory exists, or two worktrees are told one number. The kernel drops it with the process.
    lock = open(ROOT / git("rev-parse", "--git-common-dir") / "operon-change-new.lock", "a")
    fcntl.flock(lock, fcntl.LOCK_EX)
    status, said = run("bash", "scripts/check-change-number.sh", "change/" + name if numbered else "--next")
    if status or (ROOT / CHANGES / name).exists():
        raise Refusal(said or "%s/%s は既にあります。" % (CHANGES, name))
    if not numbered:
        name = "%s-%s" % (said.split("\n")[-1], name)

    stages, ceiling = routes()[options.route]
    designed = "design" in stages
    planned = (options.files or "").split() or [path for path in touched() if not path.startswith(CHANGES)]
    risk, autonomy = standing(planned)
    paints = designed and any(row[2] == "yes" for row in surfaces(planned).values())
    title = options.about or name[4:].replace("-", " ")
    state = re.search(r"(?ms)^state:\n.*?\n\n", read("docs/sdlc/templates/state.yaml"))[0]
    for key, value in (
        ("route", options.route), ("stage", stages[0]), ("status", "planning" if designed else "in-progress"),
        ("attempts", "0 " + ceiling), ("questions", "0 7"), ("autonomy", autonomy), ("risk", risk),
        ("readiness", "pending" if designed else "go"), ("screen", "pending" if paints else "n/a"),
        ("features", " ".join(features)), ("remaining", "pending"),
    ):
        state = with_field(state, key, value)
    texts = {"state.yaml": '# Change %s. %s\n\n%sresume: "%s"\n\ncontract:\n' % (
        name[:3], title, state, "Fill in plan.md, record its readiness, then build it." if designed
        else "Make the change, verify it, and close it in the same commit.")}
    if not re.search(r'(?m)^  %s: "-"' % options.route, read("docs/sdlc/verification-methods.yaml")):
        for copied in ("verification.yaml", "mutations.py"):
            texts[copied] = read("docs/sdlc/templates/" + copied).replace("NNN-slug", name)
    if designed:
        specs = ["docs/features/%s/spec.md" % one for one in features if one != "none"]
        rows = [path for path in dict.fromkeys(planned + specs) if path != "src/tests.rs"]
        plan = read("docs/sdlc/templates/plan.md").replace("<what this change does>", title)
        texts["plan.md"] = plan.replace("| `src/tests.rs` |", "".join(
            "| `%s` | <what changes in it> |\n" % path for path in rows) + "| `src/tests.rs` |")
    (ROOT / CHANGES / name).mkdir()
    lock.close()
    for file, text in texts.items():
        write("%s/%s/%s" % (CHANGES, name, file), text)

    say("%s/%s を作りました: %s" % (CHANGES, name, " ".join(sorted(texts))))
    say("  route %s · risk %s · autonomy %s · screen %s · features %s" % (
        options.route, risk, autonomy, field(state, "screen"), " ".join(features)))
    for surface, row in surfaces(planned).items():
        if row[1] == "paused":
            say("%s は人が決める面です。編集の前に聞き、答えをそのまま渡す:\n    %s" % (surface, APPROVE % surface))
    if designed:
        say("plan.md を埋めたら:\n    bash scripts/check-readiness.sh --record %s/%s" % (CHANGES, name))
    if "verification.yaml" in texts:
        say("証拠は verification.yaml (テストの名前) と mutations.py (壊し方) に書く。")
    say("作業が終わったら git add して、記録も同じコミットに入れる:\n"
        "    %s && python3 scripts/change.py close --remaining none" % VERIFY)


def unquoted(words):
    """The words without the one pair of quotes around them: the line has its own."""
    words = words.strip()
    for pair in ("「」", '""', "''"):
        if len(words) > 1 and (words[0], words[-1]) == tuple(pair) and not set(pair) & set(words[1:-1]):
            return words[1:-1]
    return words


def approve(options):
    change = the_change(options)
    folder = "%s/%s" % (CHANGES, change)
    by = "auto" if options.person is None else "person"
    words = " ".join((options.auto if options.person is None else unquoted(options.person)).split())
    if not re.search(r"\w", words) or re.fullmatch(r"<.*>", words):
        raise Refusal("--%s が空です。言葉をここで作ることはしません。" % by, 2)
    own = options.surface + ".md" if options.surface in ("intent", "spec", "screen") else "plan.md"
    artifact = options.artifact or ("state.yaml" if own == "plan.md" and not read(folder + "/plan.md") else own)
    if not read("%s/%s" % (folder, artifact)):
        raise Refusal("%s/%s がありません。" % (folder, artifact))
    # A change with no plan has its diff approved, once there is one.
    tree = tree_with()
    if artifact == "state.yaml" and git("diff", "--name-only", fork(), tree, *CODE):
        approved = digest(tree)
    else:
        approved = run("bash", "scripts/check-approvals.sh", "--digest", "%s/%s" % (folder, artifact))[1]
    line = " ".join((datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"), by, options.surface,
                     artifact, approved, "approve", words if by == "auto" else "「%s」" % words))
    if options.note:
        line += ": " + " ".join(options.note.split())

    ledger = folder + "/approvals.log"
    text = read(ledger)
    texts = {ledger: text + ("" if not text or text.endswith("\n") else "\n") + line + "\n"}
    if options.surface == "screen":
        texts[folder + "/state.yaml"] = with_field(read(folder + "/state.yaml"), "screen", "approved")
    known = run("bash", "scripts/check-approvals.sh", folder)[1].split("\n")
    before = held(ledger)
    write(ledger, texts[ledger])
    refused = [said for said in run("bash", "scripts/check-approvals.sh", folder)[1].split("\n") if said not in known]
    put_back(ledger, before)
    if refused:
        raise Refusal("この承認は台帳に載せられません。\n" + "\n".join(refused))
    staged(folder, texts)
    say("%s に書いてステージしました。\n  %s" % (ledger, line))


def read_translations_back():
    if git("diff", "--name-only", fork(), tree_with(), "--", TRANSLATIONS):
        say("変わった翻訳を確かめます (助言です。検証の結果は変わりません)。")
        subprocess.run([sys.executable, "scripts/check-translations.py"], cwd=ROOT, env=ENV, stdin=subprocess.DEVNULL)


def verify(options):
    change = find(options.change)
    problems = not_staged(loose(change))
    if problems:
        raise Refusal(listed(problems))
    folder = "%s/%s" % (CHANGES, change)
    path = folder + "/verification.yaml"
    if not change or not read(path):
        refused = objections(change)[1]
        if refused:
            raise Refusal(listed(refused))
        say("この diff に検証の記録は要りません。")
        return read_translations_back()
    if not git("diff", "--name-only", fork(), tree_with(), *CODE):
        raise Refusal("main との差分がまだありません。変更を `git add` してください。")
    if git("remote", "get-url", "origin", missing=True):
        run("bash", "scripts/run-bounded.sh", FETCH_SECONDS, "git", "fetch", "--quiet", "origin")
    commit, refused = objections(change)
    if refused:
        raise Refusal("検証を走らせる前に直すところがあります。\n" + listed(refused))
    overlap = cannot_land(commit)
    if overlap and not code_is_staged() and len(heads()) == 1:
        raise Refusal(listed([(overlap, TAKE_MAIN_IN)]))

    # Read here and nowhere above: the fetch leaves others a minute to stage something.
    tree = tree_with(change)
    before = (heads(), tree, loose(change))
    ran = subprocess.run(["bash", "scripts/run-obligations.sh", "--dir", folder],
                         cwd=ROOT, env=ENV, stdin=subprocess.DEVNULL)
    if ran.returncode:
        raise Refusal("成立しない検証があるので、digest は書いていません。")
    if before != (heads(), tree_with(change), loose(change)):
        raise Refusal("検証の間にツリーが変わったので、digest は書いていません。もう一度実行してください。")
    staged(folder, {path: with_digest(read(path), digest(tree))})
    say("✅ 検証した diff の digest を %s に書き、ステージしました。" % path)
    if overlap:
        say("⚠ %s\n  コミットのあとに取り込む:\n    %s" % (overlap, TAKE_MAIN_IN.replace("\n", "\n    ")))
    if field(read(folder + "/state.yaml"), "status") not in ("done", "archived"):
        say("最後の作業なら同じコミットで閉じる: python3 scripts/change.py close --remaining none|filed")
    read_translations_back()


def close(options):
    change = the_change(options)
    path = "%s/%s/state.yaml" % (CHANGES, change)
    text = read(path)
    problems, verdict = shortcomings(change)
    waiting = re.findall(r'(?m)^  ([\w-]+): "machine pending', text)
    if waiting:
        problems.append(("contract の %s が pending のままです。" % ", ".join(waiting), "結果を %s に書く" % path))
    if field(text, "screen") == "pending":
        problems.append(("画面がまだ承認されていません。", "画面を screen.md に書く\n" + APPROVE % "screen"))
    stages = routes().get(field(text, "route"), (["test"], ""))[0]
    for key, value in (("stage", [stage for stage in stages if stage != "deploy"][-1]), ("status", "done"),
                       ("readiness", verdict), ("remaining", options.remaining)):
        text = with_field(text, key, value)
    # The quoted value alone, over as many lines as it has, and the rest of its closing line.
    text = re.sub(r'(?m)^resume: "(?:[^"\\]|\\(?s:.))*".*$', 'resume: "Nothing is left on the branch: land it through its '
                  'pull request once CI is green."', text, count=1)
    problems += objections(change, {path: text})[1]
    if problems:
        raise Refusal("まだ閉じられません。\n" + listed(problems))
    staged("%s/%s" % (CHANGES, change), {path: text})
    say("✅ %s を done にし、ステージしました。" % path)
    if not code_is_staged() and len(heads()) == 1:
        say("コードはコミット済みです。push の前なら git commit --amend --no-edit で 1 つにまとまります。")
    if any(re.match(r"src/(?!tests\.rs$)|Cargo\.", changed) for changed in touched()):
        say("着地したら main で bash scripts/package-macos.sh を実行すると、インストール済みのアプリが新しくなります。")


def check(options):
    change = find(options.change)
    if not touched():
        raise Refusal("main との差分がまだありません。")
    commit, refused = objections(change)
    if not change:
        problems = not_staged(loose(None)) + refused
        if not refused:
            say("この branch に変更記録は無く、今の diff には要りません。")
    else:
        folder = "%s/%s" % (CHANGES, change)
        state = read(folder + "/state.yaml")
        problems, verdict = shortcomings(change)
        problems += refused
        # Before the landing: this one fetches, and that one reads origin/main.
        status, said = run("bash", "scripts/check-change-number.sh", "change/" + change)
        if status:
            problems.append((said, "git mv %s %s/<空き番号>-%s (記録の中の番号も)" % (folder, CHANGES, change[4:])))
        overlap = None if refused else cannot_land(commit)
        if overlap:
            problems.append((overlap, TAKE_MAIN_IN))
        if verdict != "no-go" and field(state, "readiness") not in ("go", "conditional"):
            problems.append(("readiness が %s のままです。" % field(state, "readiness"),
                             "bash scripts/check-readiness.sh --record " + folder))
        risk, autonomy = standing(touched())
        if TIERS.index(risk) > TIERS.index(field(state, "risk") or "low"):
            problems.append(("触れた面は risk %s ですが、記録は %s です。" % (risk, field(state, "risk")),
                             '%s/state.yaml に risk: "%s" と autonomy: "%s" を書く' % (folder, risk, autonomy)))
    status, said = run(sys.executable, "scripts/check-public.py")
    if status:
        problems.append((said, "書かれたとおりに直す (このリポジトリは公開です)"))
    status, said = run("bash", "scripts/check-bands.sh")
    if status == 1:
        problems += [(line.strip(), "この変更で動いた数を戻すか、docs/sdlc/bands.yaml の帯を理由と一緒に直す")
                     for line in said.split("\n") if " propose " in line]
    elif status:
        problems.append(("帯を読めませんでした。\n" + said, "bash scripts/check-bands.sh"))
    problems += record_tests()
    if problems:
        raise Refusal("%d 件あります。\n%s" % (len(problems), listed(problems)))
    say("✅ 後で拒否されるものはありません。")
    if change and field(state, "status") not in ("done", "archived"):
        say("着地の前に閉じる: python3 scripts/change.py close --remaining none|filed")


def the_change(options):
    change = find(options.change)
    if not change:
        raise Refusal("この branch に変更記録がありません。前の記録を続けるなら番号を渡してください。\n  " + NEW)
    return change


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True, metavar="new|approve|verify|close|check")
    one = commands.add_parser("new", help="変更記録を作る")
    one.add_argument("slug", nargs="?", help="branch 名が feature/NNN-slug なら省ける")
    one.add_argument("--route", required=True, help="docs/sdlc/routes.yaml の種類")
    one.add_argument("--features", help="触れる機能の id (docs/features/index.yaml)。無ければ none")
    one.add_argument("--files", help="変えるファイル。省くと、branch が既に変えたもの")
    one.add_argument("--about", help="一行の題名")
    one = commands.add_parser("approve", help="承認を台帳に書く")
    who = one.add_mutually_exclusive_group(required=True)
    who.add_argument("--person", help="人が言った言葉そのもの")
    who.add_argument("--auto", help="書いた本人ではない評価者の理由。人に戻っている面には使えない")
    one.add_argument("--surface", required=True,
                     help="docs/sdlc/risk.yaml の paused の面か、intent spec plan screen contract")
    one.add_argument("--artifact", help="承認の対象。省くと plan.md、無ければ state.yaml")
    one.add_argument("--note", help="言葉のあとに添える説明")
    commands.add_parser("verify", help="検証を走らせ、成立したら digest を書く")
    one = commands.add_parser("close", help="最後の作業と同じコミットで done にする")
    one.add_argument("--remaining", required=True, choices=("none", "filed"), help="残り作業: 無い / バックログに登録した")
    commands.add_parser("check", help="後で拒否されるものを全部まとめて出す")
    for name in ("approve", "verify", "close", "check"):
        commands.choices[name].add_argument("change", nargs="?", help="番号。省くと、この branch の変更")
    options = parser.parse_args()
    try:
        if on_branch() == "main":
            raise Refusal("main では変更記録を扱いません。`make wt.new BR=feature/<slug>` の作業ツリーで実行してください。", 2)
        {"new": new, "approve": approve, "verify": verify, "close": close, "check": check}[options.command](options)
    except Refusal as refusal:
        print("❌ " + str(refusal).replace("❌ ", ""), file=sys.stderr, flush=True)
        return refusal.code
    return 0


if __name__ == "__main__":
    sys.exit(main())
