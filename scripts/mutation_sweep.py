"""The runner of every change's mutation sweep. `python3 scripts/change.py new`
copies docs/sdlc/templates/mutations.py into the change's directory, the change
fills in its blocks, and that file ends by calling `main` here.

ONE RUNNER, NOT ONE PER CHANGE. Until change 197 the template carried all of
this, so each change directory held its own 350-line copy beside the 20 lines
it filled in, and a fix to the runner reached no sweep already written.
Closed changes keep their copies: each is the record of the run its
`state.yaml` reports on.

WHAT A SWEEP IS FOR. A guard nobody has watched fail is a guess about what it
guards. The sweep is how that watching is done once per requirement and can be
re-done by anyone: break the thing a guard exists to catch, run the guard, and
require it to go red. docs/sdlc/verification-methods.yaml says which routes and
surfaces owe one; it is the `empirical-mutation` line of the change's
verification.yaml, and CI runs the sweep itself.

A SWEEP DELIBERATELY BREAKS TRACKED SOURCE AND PUTS IT BACK. That is the whole
technique and it is also the whole hazard: between the write and the restore,
the working tree holds a file somebody wrote to be wrong. Everything about the
restore below — atomic, signal-handled, verified afterwards — is there because
the window is real and the file in it is `src/history.rs`.

THIS CODE WAS FIRST A TEMPLATE BECAUSE THERE WAS NONE. Five sweeps were
written before it, each copied from whichever one was nearest, and all five
inherited the same unbounded `subprocess.run` — a mutation that makes a test
hang hangs the sweep, and the sweep is the evidence a change's guards work, so
the failure mode is "this change has no evidence", arriving as a terminal
nobody looks at for an hour. Change 067's review carried it as a nit; change
068 put the bound into the template rather than into five closed changes'
records of sweeps that were already run.

SEVEN RULES THE SWEEPS BEFORE THIS ONE LEARNED THE HARD WAY. They are in the code
below; they are restated here because a sweep that loses one looks fine.

1. **Assert the target is present before replacing it.** `str.replace` that
   matches nothing returns the string unchanged and the run then reports the
   unmutated tree as "caught". A sweep that cannot fail is worse than no sweep.
2. **Write the mutated file rather than `shutil.copy2`-ing it.** copy2 preserves
   mtime, cargo reuses the previous binary, and the unmutated result gets
   reported as the mutated one.
3. **Bound every run, and make the bound reach the whole tree.** Bounding the
   *wait* is not enough. `subprocess.run(timeout=…)` kills the process Python
   forked and nothing under it, and a sweep's check is `cargo test`, which runs
   the test binary as a grandchild. `run_checks` below therefore starts a
   session and kills the group; a copy that simplifies it back into
   `subprocess.run` finishes on time and leaves the hanging test running.
4. **Mutate the claim, not only the counter.** If the change added or altered a
   sentence a person reads, one mutation has to weaken that sentence — leave
   every count correct and make the words wrong.
5. **Restore through a signal, not only through a `finally`.** A `finally` runs
   on a normal exit and on Ctrl-C, and not on SIGTERM — so a sweep killed by an
   orchestrator, a logout, or a shutdown left the mutated file in the tree.
   Measured before this was written: SIGTERM mid-run, and the subject file still
   read `BROKEN` afterwards with the check still running beside it. The next
   `git add -A` would have committed it.
6. **Put the file back atomically, then check that you did.** A restore that
   truncates and rewrites can be interrupted halfway and leave half a file,
   which is worse than the mutation because it does not look deliberate. Write a
   sibling and rename; rename is the only step the filesystem promises is
   all-or-nothing. Then read every file back before exiting and say so loudly if
   one did not take. **A rename replaces the inode, so carry the mode across** —
   `mkstemp` creates at `0600`, and the first version of this file restored a
   755 script as a 600 one with its bytes intact, which no `git diff` and no
   read-back of the contents can see.

7. **Run the checks once on the unmutated tree, and stop if they are not
   green.** Otherwise a test that already fails makes every mutation read as
   caught. Change 213's first sweep reported 5 of 5 while its own test was red
   on the unmutated tree; nothing in the output said so.

A WEAK MUTATION PASSES FOR THE WRONG REASON. Two shapes to avoid, both met:
commenting a line out when a guard searches for a substring the comment still
contains — delete it instead; and a replacement that breaks the file's syntax,
so both directions are judged by a parse error rather than by the claim.

The second one fails the sweep when the check is `cargo test` (change 388): the
mutant is built first, and one that does not build is NOT COMPILED, not caught.
No test ran on it, so it says nothing about the test, and until then it counted
as caught. Read one by one, 18 of the 177 Rust mutations of changes 340 to 378
could not have compiled in CI, 17 of them only because a warning was an error
there and the mutation left something unused. So here a warning is not one. A
change whose claim IS that something must not compile names `cargo test --no-run`
as its check, and a failure is then a catch.

A MUTATION MAY NAME THE TEST THAT GUARDS IT, after the text that breaks it. Then
that test alone judges the mutant, and a failure of any other is no catch. It is
also what lets a change break many things: every test on every mutant is hours,
and CI stops a sweep after 15 minutes.
"""
import atexit
import itertools
import os
import signal
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

# Set by `main` from the change's own mutations.py.
RUN_SECONDS = None
CHECKS = None
MUTATIONS = None

# The marker a timed-out run prints. A timeout IS a catch — a hanging suite is
# not a green one — but it is a catch for a different reason than an assertion,
# and a reader has to be able to tell them apart to know whether the mutation
# proved anything.
TIMED_OUT = "時間切れ"

# What the checks run with: a mutant that leaves something unused still compiles,
# and an error starts its line instead of a colour code, which CI asks cargo for.
# `main` adds CARGO_INCREMENTAL when there are builds to share.
ENVIRONMENT = {"CARGO_BUILD_WARNINGS": "warn", "CARGO_TERM_COLOR": "never"}

# What `run_checks` says of a tree: every check passed, one did not, or the tests
# could not be built and none of them ran.
GREEN, RED, NOT_BUILT = "green", "red", "not built"

# How long to wait for a killed group's pipes to close before giving up on them.
# SIGKILL is immediate, so this only matters for a process that left the group by
# calling `setsid` for itself, or one in uninterruptible state. Bounded so that
# the code which exists to stop a hang cannot become one.
KILL_GRACE_SECONDS = 10

# Every file this sweep touches and what it held before. Filled once, up front,
# so a restore never has to re-read a file that may already be mutated. The
# signal handlers and `atexit` both read it, which is why it is module-level.
originals = {}
# The check currently running, so an interrupt can take its whole group down
# with it instead of orphaning a `cargo test`.
running = None
# Set once a signal handler has started. A Python-level handler runs in the eval
# loop, so without this a second signal would run `on_signal` inside itself.
handling = False
# Sibling temporaries that exist right now. `on_signal` ends the process with
# `os._exit`, which runs no `except` and no `finally`, so a write interrupted
# mid-flight cannot clean up after itself and the handler does it instead.
temporaries = set()


def write_atomically(path, text):
    """Replace `path`'s contents with `text`, all-or-nothing.

    A sibling temporary file in the same directory, then `os.replace`, which is
    a rename and the only write step the filesystem promises is atomic. The
    `write_text` this replaces truncates first, so an interrupt in the middle of
    a restore left half a file — which reads as a compiler error nobody can
    place rather than as a mutation somebody wrote.

    The name is registered before the write and dropped after it, so that a
    signal landing in the middle does not leave a `.<name>.XXXXXXXX` behind. One
    window stays open and is named rather than papered over: a signal delivered
    between `mkstemp` returning and the `add` below leaks that one file. It is
    prefixed with the target's own name, so a reader can see what it was.

    THE MODE IS CARRIED ACROSS. `mkstemp` creates at `0600` and `os.replace`
    swaps the whole inode, so a rename-based write silently replaces the target's
    permissions with the temporary's — the `write_text` this replaces wrote
    through the existing inode and could not. Measured while this file was being
    reviewed: the sweep mutated `scripts/check-installed-build.sh`, restored its
    bytes exactly, and left it `600` with no executable bit. The tree looked
    restored, `git diff` was empty, and the only trace was a mode change in
    `git diff --cached --summary`. A sweep over a hook would have disarmed it.
    """
    try:
        mode = stat.S_IMODE(os.stat(path).st_mode)
    except OSError:
        mode = None
    handle, temporary = tempfile.mkstemp(dir=str(path.parent), prefix=f".{path.name}.")
    temporaries.add(temporary)
    try:
        with os.fdopen(handle, "w", encoding="utf-8", newline="") as file:
            file.write(text)
            file.flush()
            os.fsync(file.fileno())
        if mode is not None:
            os.chmod(temporary, mode)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise
    finally:
        temporaries.discard(temporary)


def restore_all():
    """Put every mutated file back. Returns the paths that are still wrong.

    Idempotent, and cheap when there is nothing to do: a file already holding
    its original bytes is not rewritten, so `finally`, `atexit` and a signal
    handler may all run this in sequence without three writes and three mtimes.
    """
    still_wrong = []
    for path, text in originals.items():
        try:
            if path.read_text(encoding="utf-8") == text:
                continue
        except OSError:
            pass
        try:
            write_atomically(path, text)
        except OSError:
            still_wrong.append(path)
    return still_wrong


def kill_running_check():
    """Take the running check's whole process group down, if there is one."""
    child = running
    if child is None or child.poll() is not None:
        return
    try:
        os.killpg(child.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass
    try:
        child.communicate(timeout=KILL_GRACE_SECONDS)
    except subprocess.TimeoutExpired:
        pass


def on_signal(number, _frame):
    """Restore, stop the check, and leave — for the signals a `finally` misses.

    SIGTERM raises nothing in Python: the interpreter dies where it stands and no
    `finally` runs, so before this handler existed a sweep killed by an
    orchestrator or a logout left the mutated file in the working tree. SIGINT
    does raise, and is handled here too, so that both interrupts leave the tree
    in one state rather than in two a reader has to tell apart.

    THE FIRST THING IT DOES IS STOP LISTENING. This runs in the eval loop like
    any other Python code, and `kill_running_check` below blocks for up to
    `KILL_GRACE_SECONDS`, so a second interrupt — a second Ctrl-C, or the
    SIGKILL-after-SIGTERM an impatient orchestrator sends — would run this
    function again inside itself. The inner call would `os._exit` out of the
    outer one, abandoning a half-written temporary and calling `communicate()`
    twice on one `Popen`. `SIG_IGN` refuses the second signal, and `handling`
    covers the case of one already flagged before the handler was replaced.
    """
    global handling
    for interrupt in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(interrupt, signal.SIG_IGN)
    if handling:
        return
    handling = True
    kill_running_check()
    still_wrong = restore_all()
    for leftover in list(temporaries):
        # Whatever `write_atomically` was in the middle of when the signal
        # arrived. Its `except` will never run — see `os._exit` below.
        try:
            Path(leftover).unlink(missing_ok=True)
        except OSError:
            pass
    print(f"\nシグナル {number} を受け取りました。変異は戻してあります。")
    for path in still_wrong:
        print(f"!! 戻せませんでした: {path}")
    # `os._exit` because the work is done and `atexit` would only repeat it. It
    # runs no `except` and no `finally` on the way out, which is why the
    # temporaries above are unlinked here by hand rather than left to the
    # `write_atomically` call that created them.
    os._exit(1 if still_wrong else 130)




def build_of(command):
    """The build a `cargo test` starts with, as a command of its own; None for any
    other check, and for one that already is only the build."""
    for at in range(len(command) - 1):
        if list(command[at:at + 2]) == ["cargo", "test"] and "--no-run" not in command:
            end = command.index("--") if "--" in command else len(command)
            return [*command[:at + 2], "--no-run", *command[at + 2:end]]
    return None


def checks_for(tests):
    """What judges a mutant: CHECKS, or, for a mutation that names its tests, each
    check that runs them, with the other tests left out."""
    if not tests:
        return CHECKS
    narrowed = []
    for command in CHECKS:
        at = command.index("--") + 1 if "--" in command else len(command)
        named = list(itertools.takewhile(lambda word: not word.startswith("-"), command[at:]))
        if set(tests) <= set(named):
            narrowed.append([*command[:at], *tests, *command[at + len(named):]])
    return narrowed


def run_checks(checks):
    """Every one of `checks`, in order: `(GREEN, RED or NOT_BUILT, output)`.

    A `cargo test` is built before it is run, because its exit status is the same
    for a test that failed and for a mutant that did not compile.
    """
    built = []
    for command in checks:
        build = build_of(command)
        if build and build not in built:
            code, output = run_one(build)
            if code != 0:
                return NOT_BUILT, output
            built.append(build)
        code, output = run_one(command)
        if code is None:
            output += (
                "変異がチェックをハングさせています。catch ではありますが、"
                "主張が守られた証拠ではありません。"
            )
        if code != 0:
            return RED, output
    return GREEN, ""


def run_one(command):
    """One command, bounded: `(exit status, output)`, and None for the status of
    one that had to be stopped.

    `start_new_session=True` puts the check in a process group of its own, and
    the bound kills the GROUP. `subprocess.run(timeout=…)` kills only the
    process Python forked, and the check a sweep actually runs is `cargo test` —
    which runs the test binary as a grandchild. Bounding the wait without
    killing the group is true and useless: the sweep finishes and reports, and
    the hanging test binary stays on the machine until somebody notices. Found
    in review, reproduced twice, and the reason this is Popen rather than the
    one-liner it looks like it should be.

    A grandchild that calls `setsid` for itself leaves the group and outlives
    this, which nothing here can prevent. No check named above does — and the
    wait for a killed group's pipes is bounded anyway, so even that cannot turn
    the code which exists to stop a hang into one.
    """
    global running
    running = subprocess.Popen(
        command,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
        env={**os.environ, **ENVIRONMENT},
    )
    child = running
    try:
        out, err = child.communicate(timeout=RUN_SECONDS)
    except subprocess.TimeoutExpired:
        kill_running_check()
        return None, f"{TIMED_OUT} — {RUN_SECONDS} 秒で終わりませんでした: {' '.join(command)}\n"
    finally:
        if running is child:
            running = None
    return child.returncode, out + err


def reason_from(output):
    """The one line worth printing beside a catch."""
    lines = [line.strip() for line in output.splitlines()]
    for line in lines:
        if TIMED_OUT in line or "panicked at" in line or "guard" in line.lower():
            return line
    return build_error(lines) or "(理由行が読めません)"


def build_error(lines):
    """The first error cargo or rustc printed, which is the one that says why."""
    return next((line for line in lines if line.startswith("error")), None)


def main(run_seconds, checks, mutations):
    """Run the sweep a change's mutations.py describes, and exit with its result."""
    global RUN_SECONDS, CHECKS, MUTATIONS
    RUN_SECONDS, CHECKS, MUTATIONS = run_seconds, checks, mutations
    for _number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(_number, on_signal)
    atexit.register(restore_all)

    judges = {}
    for name, (path, _old, _new, *tests) in MUTATIONS.items():
        originals[path] = path.read_text(encoding="utf-8")
        judges[name] = checks_for(tests)
        if not judges[name]:
            print(f"{name}: SETUP FAILED — CHECKS に、この変異が挙げたテストを実行するものがありません: {' '.join(tests)}")
            sys.exit(1)
    # In CI rust-cache turns incremental builds off, which is right for a build
    # nobody repeats. A mutant repeats the last one but for a few lines: on a
    # made-up crate of this size it went from 59 CPU seconds to 10, after a first
    # build of 72. Two mutants pay for that one.
    if sum(path.suffix == ".rs" for path, *_rest in MUTATIONS.values()) > 1:
        ENVIRONMENT["CARGO_INCREMENTAL"] = "1"

    failures = []
    try:
        # Rule 7: a catch means something only against a green start.
        verdict, output = run_checks(CHECKS)
        if verdict != GREEN:
            print("SETUP FAILED — 変異の前からチェックが通りません。どの変異も catch に見えるので、掃引は何も示しません:")
            print(reason_from(output))
            sys.exit(1)
        for name, (path, old, new, *_tests) in MUTATIONS.items():
            text = originals[path]
            hits = text.count(old)
            if hits == 0:
                print(f"{name}: SETUP FAILED — 置換対象が見つかりません:\n{old}")
                sys.exit(1)
            if hits > 1:
                # Not an error — `str.replace` taking every occurrence is the
                # documented behaviour — but a mutation that moved four call sites
                # when its name says one is a different experiment from the one the
                # change directory will claim was run.
                print(f"{name}: 注意 — 置換対象が {hits} 箇所にあり、そのすべてが変異します")
            write_atomically(path, text.replace(old, new))
            verdict, output = run_checks(judges[name])
            write_atomically(path, text)
            if verdict == RED:
                print(f"{name}: caught — {reason_from(output)}")
                continue
            failures.append(name)
            if verdict == GREEN:
                print(f"{name}: NOT CAUGHT — 変異したのにチェックが通りました")
            else:
                why = build_error(output.splitlines()) or reason_from(output)
                print(f"{name}: NOT COMPILED — 変異した木をビルドできず、テストは 1 件も動いていません。"
                      f"証拠にならないので、コンパイルできる変異に書き直してください: {why}")
    finally:
        kill_running_check()
        unrestored = restore_all()

    # Said out loud rather than assumed. A restore that did not take leaves broken
    # source in a tracked file and the next `git add -A` commits it, so this is the
    # one outcome that must not be mistaken for a sweep that merely found something.
    if unrestored:
        print()
        for path in unrestored:
            print(f"!! 変異を戻せませんでした: {path}")
        print("作業ツリーに壊れたファイルが残っています。commit する前に git diff を読んでください。")
        sys.exit(1)

    print()
    print(f"{len(MUTATIONS) - len(failures)} of {len(MUTATIONS)} caught")
    sys.exit(1 if failures else 0)
