#!/usr/bin/env python3
"""Does a tracked file name a person, their machine or their accounts? Change 400.

    python3 scripts/check-public.py

Change 105 took one person's user name out of this public repository by hand,
and 46 later changes put it back: every sweep recorded the absolute path of the
worktree it was written in. So a machine asks now: CI on every push and every
outside pull request, .claude/hooks/gate-commit.sh before a commit, and
`python3 scripts/change.py check`.

What it refuses, in every tracked text file:

  home       /Users/<name> and /home/<name>, unless the name is a placeholder
  prompt     <name>@<somebody's mac>, as a terminal copied into a document has it
  mail       an address outside the domains reserved for examples
  relay      a workers.dev address that is not the documents' example
  team       an Apple Developer team written into the Xcode project
  private    a word this checkout was told to keep out, whoever wrote it:
                 git config --add operon.privateWord <word>
             It stays in .git/config, because a list of private names in a
             public file is that leak. CI has none, so only this machine asks.

It reads the working tree's copy of what git tracks. It is not a secret scanner:
GitHub's push protection is, and it is on for this repository.

Exit 0 nothing found, 1 something is, 2 the question could not be asked.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Names that belong to nobody. `Shared` and `linuxbrew` are directories a system
# has, and `runner` is GitHub's own machine.
PLACEHOLDERS = {
    "a", "alice", "b", "bob", "dev", "example", "linuxbrew", "me", "name", "person",
    "runner", "shared", "someone", "test", "tester", "user", "username", "x", "you",
}
# RFC 2606 and 6761 reserve these; the last two are GitHub's stand-ins for an address.
EXAMPLE_HOSTS = re.compile(
    r"(^|\.)(example(\.(com|net|org))?|test|invalid|localhost|noreply\.github\.com|github\.com)$", re.I)
# A licence keeps its author's address.
NOTICES = re.compile(r"(^|/)(LICENSE|NOTICE|COPYING)[^/]*$")
IMAGE = re.compile(r"\.(png|jpe?g|gif|svg|webp|pdf|icns)$", re.I)

HOME = re.compile(r"(?:/Users/|(?<![\w.~…}>)-])/home/)([A-Za-z0-9][\w.-]*)")
PROMPT = re.compile(r"(?<![\w.%+-])([A-Za-z0-9][\w.-]*)@(?:[\w-]*mac(?:book)?(?:-[\w-]+)?|[\w-]+\.local)(?![\w.-])", re.I)
MAIL = re.compile(r"(?<![\w.%+/-])[A-Za-z0-9][\w.%+-]*@((?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,})(?![\w-])")
RELAY = re.compile(r"([A-Za-z0-9-]+)\.workers\.dev", re.I)
TEAM = re.compile(r"\bDevelopment_?Team\b\"?\s*[:=]\s*\"?([A-Z0-9]{10})\b", re.I)

# What any of them needs, for git to leave out the lines that hold none.
CANDIDATE = r"/(Users|home)/[A-Za-z0-9]|@[A-Za-z0-9-]+\.|@[A-Za-z0-9-]*mac|\.workers\.dev|development_?team"


def git(*arguments):
    # What a hook exports would have git read another repository's index.
    env = {name: value for name, value in os.environ.items()
           if name not in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_PREFIX")}
    child = subprocess.run(["git", *arguments], cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    # `git grep` and `git config --get-all` exit 1 for "there is none".
    if child.returncode > 1:
        print("git %s: %s" % (arguments[0], child.stderr.decode("utf-8", "replace").strip()), file=sys.stderr)
        raise SystemExit(2)
    return child.stdout.decode("utf-8", "replace")


def lines(*pattern):
    """(path, line number, text) of every tracked line that matches."""
    for entry in git("grep", "-z", "-n", "-I", "-i", *pattern).split("\n"):
        if entry.count("\0") >= 2:
            yield entry.split("\0", 2)


def named(text, path):
    """What a line gives away: (what was found, what to write in its place)."""
    for found in HOME.finditer(text):
        if found[1].rstrip(".").lower() not in PLACEHOLDERS:
            yield found[0], "ROOT を __file__ から求めるか、~/… か /Users/me/… と書く"
    for found in PROMPT.finditer(text):
        if found[1].lower() not in PLACEHOLDERS:
            yield found[0], "person@mac と書く"
    for found in MAIL.finditer(text):
        if not (EXAMPLE_HOSTS.search(found[1]) or IMAGE.search(found[1]) or NOTICES.search(path)):
            yield found[0], "<名前>@example.com と書く"
    for found in RELAY.finditer(text):
        if found[1].lower() not in ("example", "subdomain", "your-subdomain"):
            yield found[0], "https://relay.example.workers.dev と書く"
    for found in TEAM.finditer(text):
        yield found[0], "ios/Config/Local.xcconfig に書く (git は追いません)"


def main():
    if sys.argv[1:]:
        print(__doc__.split("\n\n")[1].strip(), file=sys.stderr)
        return 2
    problems = ["%s:%s: %s → %s" % (path, number, found, instead)
                for path, number, text in lines("-E", "-e", CANDIDATE)
                for found, instead in named(text, path)]
    private = [word for word in git("config", "--get-all", "operon.privateWord").split("\n") if word.strip()]
    if private:
        words = [part for word in private for part in ("-e", word.strip())]
        problems += ["%s:%s: git config operon.privateWord の語があります → 別の名前にする" % (path, number)
                     for path, number, _ in lines("-F", *words)]
    if problems:
        print("公開リポジトリに、個人か個人の環境を示すものがあります (%d 件):" % len(problems))
        print("\n".join("  " + problem for problem in problems))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
# operon: end of scripts/check-public.py
