#!/usr/bin/env python3
"""Which files and functions does a change have to edit? Change 388.

    python3 scripts/find-code.py "what should change"
    python3 scripts/find-code.py --dry-run "..."     print what would be sent, send nothing

The request is a sentence or more in Japanese, Korean or English; the person's
own words do. Prints the files and the functions of src/ most likely to be
edited, as path:line, each with the probability a model gives it.

Two requests through scripts/decisions.py: every file by its path, header and
best matching functions, then the functions that share the most words with the
request (their text, and the translations of what they show) and those of the
likeliest files. About $0.004 and three seconds.

Measured on 51 past changes that were kept aside while this was written: the
first 20 functions hold 60% of those the change really edited, the first 5
files 72%. A search for the request's rarest words gives 30% and 59%. So it
says where to start reading, not where to stop.

The request leaves this machine: write what should change, nothing private. So
does text of src/, as the last commit that HEAD shares with origin/main has it.
What was written here since is not sent, and so it is not listed. The lines
printed are those of this checkout; a place that is gone from it says so.

Exit 0 printed, 2 usage. Without a key, that commit or an answer the order is by
shared words alone and the last line says 判定なし.
"""

import argparse
import collections
import functools
import io
import json
import math
import os
import re
import subprocess
import sys
import unicodedata

sys.dont_write_bytecode = True  # no import cache in the checkout
import decisions

TABLES = "src/i18n_tables.rs"
NOT_SEARCHED = {"src/tests.rs", TABLES}
BY_WORDS, FUNCTIONS, NEAR_FILES = 150, 300, 6  # candidates by words, in all, and the files the rest come from
REQUEST_CHARACTERS, SENT_CHARACTERS = 2500, 150000
LIKELY, FILES_SHOWN, FUNCTIONS_SHOWN, AT_LEAST = 0.2, 10, 25, 5
NOT_PUBLIC = (
    "判定なし: HEAD と origin/main に共通のコミットを読めず、どこまで公開済みか分からないため、何も送っていません。"
    "`git fetch origin` のあとにやり直してください"
)

ABOUT = "A developer is about to change a Rust macOS application (egui) that shows AI coding agents' terminals.\n\nTHE REQUEST:\n%s\n\n"
WHICH_FILE = (
    "Each question names one source file of the application. Answer yes when the developer will have to edit that "
    "file to carry out the request: the behaviour the request asks to change is written in it, or it has to change "
    "with it. Answer no when it is only related by topic, or is only read."
)
WHICH_FUNCTION = (
    "Each question names one function of the application. Answer yes when the developer will edit that function to "
    "carry out the request: it does the thing the request wants changed, or shows it on the screen. Answer no when "
    "it is only about a similar topic, or only calls or is called by what changes."
)

FN = re.compile(
    r"\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+\S*\s*)?fn\s+([A-Za-z_]\w*)"
)
NOT_CODE = re.compile(
    r'//[^\n]*|/\*.*?\*/|r(#+)".*?"\1|r"[^"]*"|"(?:\\.|[^"\\])*"|\'(?:\\.[^\']*|[^\\\'\n])\'', re.S
)
ROW = re.compile(r'\(\s*"((?:\\.|[^"\\])+)",\s*"((?:\\.|[^"\\])*)",?\s*\)')
LITERAL = re.compile(r'"((?:\\.|[^"\\\n])+)"')
WORD = re.compile(r"[A-Za-z][A-Za-z0-9_]*")
PART = re.compile(r"[A-Z]+(?=[A-Z][a-z]|\d|$)|[A-Z]?[a-z]+|[A-Z]+|\d+")
UNSPACED = re.compile(r"[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]+")  # kana, kanji, hangul: read in pairs
STOP = set(
    """the and for that this with from not are was were has have had but its into when then than there their they
    them which what who where how why can cannot could should would will does did done one two all any each only
    also more most some such other same new old use used uses using make makes made get set let fn pub mut self
    str string option result vec impl struct enum mod crate super true false ok err none some return if else match
    while loop in as of to is it be by on or an at no so we you he she operon person asked app code file files""".split()
)

Function = collections.namedtuple("Function", "path name line text")


@functools.lru_cache(maxsize=None)
def functions(path, source):
    """Every function with its doc comment and attributes. One inside another belongs to the outer one."""
    code = NOT_CODE.sub(lambda m: "\n" * m.group(0).count("\n"), source).split("\n")
    lines, found, free = source.split("\n"), [], 0
    for first, line in enumerate(code):
        named = FN.match(line)
        if first < free or not named:
            continue
        depth, opened, last = 0, False, first
        for last in range(first, len(code)):
            opened = opened or "{" in code[last]
            depth += code[last].count("{") - code[last].count("}")
            if opened and depth <= 0 or not opened and code[last].rstrip().endswith(";"):
                break
        top = first
        while top > free and lines[top - 1].lstrip().startswith(("///", "#[")):
            top -= 1
        found.append(Function(path, named.group(1), first + 1, "\n".join(lines[top : last + 1])))
        free = last + 1
    return found


@functools.lru_cache(maxsize=None)
def parts(word):
    pieces = [piece.lower() for piece in PART.findall(word) if len(piece) > 1]
    return tuple(p for p in pieces if p not in STOP) + ((word.lower(),) if len(pieces) > 1 else ())


def words(text):
    """How often each word is there: identifiers with their parts, and pairs of unspaced letters."""
    text = unicodedata.normalize("NFKC", text)
    counted = collections.Counter(part for word in WORD.findall(text) for part in parts(word))
    for run in UNSPACED.findall(text):
        counted.update(run[at : at + 2] for at in range(max(1, len(run) - 1)))
    return counted


def by_words(request, found, table):
    """The functions that share a word with the request, best first (BM25)."""
    documents = []
    for function in found:
        counted = words(function.text)
        counted.update(words(function.path[4:-3] + " " + function.name + " " + function.name))
        for shown in LITERAL.findall(function.text):
            counted.update(words(table.get(shown, "")))
        documents.append(counted)
    sizes = [sum(d.values()) for d in documents]
    usual = sum(sizes) / max(1, len(sizes)) or 1
    scores = collections.Counter()
    for word, asked in words(request).items():
        holders = [(at, d[word]) for at, d in enumerate(documents) if word in d]
        rarity = math.log(1 + (len(documents) - len(holders) + 0.5) / (len(holders) + 0.5))
        for at, times in holders:
            weight = times * 2.2 / (times + 1.2 * (0.25 + 0.75 * sizes[at] / usual))
            scores[at] += rarity * weight * min(asked, 3)
    return [found[at] for at, _ in scores.most_common()]


def file_question(path, source, best):
    header = " ".join(line[3:].strip() for line in source.split("\n")[:40] if line.startswith("//!"))[:400]
    said = "%s (%d KB): %s" % (path, len(source) // 1000, header or "(no header)")
    if best:
        said += "\nFunctions in it that match best: " + ", ".join(best)
    return decisions.YesNo(said, "Edited.", "Not edited.")


def summary(function):
    """Its doc comment, signature and the text in it, each cut short."""
    lines = function.text.split("\n")
    doc = " ".join(line.strip()[3:].strip() for line in lines if line.strip().startswith("///"))
    body = [line for line in lines if not line.strip().startswith(("///", "#["))]
    signature = []
    for line in body:
        signature.append(line.strip())
        if "{" in line or line.rstrip().endswith(";"):
            break
    shown = dict.fromkeys(text for text in LITERAL.findall("\n".join(body)) if 3 <= len(text) <= 80)
    return doc[:260], " ".join(signature)[:240], " | ".join(shown)[:220]


def function_question(function):
    doc, signature, shown = summary(function)
    said = "`%s` in %s: %s" % (function.name, function.path, signature)
    if doc:
        said += "\nIt says: " + doc
    if shown:
        said += "\nText in it: " + shown
    return decisions.YesNo(said, "Edited.", "Not edited.")


def candidates(ranked, found, likely):
    """The best by words, then the other functions of the likeliest files."""
    rest = ranked[BY_WORDS:] + sorted(set(found) - set(ranked))
    return (ranked[:BY_WORDS] + [function for function in rest if function.path in likely])[:FUNCTIONS]


def judged(client, text, items, question):
    """[(probability or None, item)], likeliest first; the given order where there is no answer."""
    questions, size = {}, 0
    for at, item in enumerate(items):
        asked = question(item)
        size += len(json.dumps(asked.wire, ensure_ascii=False))
        if size > SENT_CHARACTERS:
            break
        questions["q%d" % at] = asked
    answers = client.ask(text, questions) if questions else {}
    rows = [(answers.get("q%d" % at, decisions.NOTHING).value, item) for at, item in enumerate(items)]
    return sorted(rows, key=lambda row: -1 if row[0] is None else row[0], reverse=True)


def search(request, sources, client):
    """(files, functions) of `sources`, a map of path to text, each as `judged` gives them."""
    found = [f for path in sorted(sources) if path not in NOT_SEARCHED for f in functions(path, sources[path])]
    table = collections.defaultdict(str)
    for shown, translated in ROW.findall(sources.get(TABLES, "")):
        table[shown] += " " + translated
    ranked = by_words(request, found, table)
    best = collections.defaultdict(list)
    for function in ranked:
        best[function.path].append(function.name)
    paths = list(best) + [path for path in sorted(sources) if path not in best and path not in NOT_SEARCHED]
    request = ABOUT % request[:REQUEST_CHARACTERS]
    files = judged(client, request + WHICH_FILE, paths, lambda path: file_question(path, sources[path], best[path][:10]))
    asked = candidates(ranked, found, {path for _, path in files[:NEAR_FILES]})
    return files, judged(client, request + WHICH_FUNCTION, asked, function_question)


class Unsent:
    """Stands in for the client in a dry run."""

    def __init__(self):
        self.requests = []

    def ask(self, text, questions):
        self.requests.append((text, questions))
        return {}


def git(*arguments, given=None):
    """What git prints, or None."""
    try:
        done = subprocess.run(["git", *arguments], input=given, capture_output=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    return done.stdout if done.returncode == 0 else None


def read_published():
    """(commit, sources): src/ in the last commit that HEAD shares with origin/main, or nothing."""
    commit = (git("merge-base", "HEAD", "refs/remotes/origin/main") or b"").decode().strip()
    listed = git("ls-tree", "-r", "-z", commit, "--", "src") if commit else None
    blobs = [entry.split(b"\t", 1) for entry in (listed or b"").split(b"\0") if entry.endswith(b".rs")]
    names = b"".join(about.split()[2] + b"\n" for about, _ in blobs)
    held, sources = io.BytesIO(git("cat-file", "--batch", given=names) or b""), {}
    for _, path in blobs:
        about = held.readline().split()  # the object, its type and its size; no size when it is missing
        if len(about) != 3:
            return commit, {}
        sources[path.decode("utf-8", "replace")] = held.read(int(about[2])).decode("utf-8", "replace")
        held.read(1)
    return commit, sources


def read_sources():
    """src/ as it stands here, by path."""
    sources = {}
    for directory, _, names in os.walk("src"):
        for name in names:
            if name.endswith(".rs"):
                path = os.path.join(directory, name)
                with open(path, encoding="utf-8", errors="replace") as handle:
                    sources[path] = handle.read()
    return sources


def as_here(function, sources):
    """The same function in `sources`, for its line there, or None when it is gone."""
    same = [here for here in functions(function.path, sources.get(function.path, "")) if here.name == function.name]
    return min(same, key=lambda here: (here.text != function.text, abs(here.line - function.line)), default=None)


def shown(rows, most):
    """The likely ones, a few at least, and never more than `most`."""
    likely = [row for row in rows if row[0] is None or row[0] >= LIKELY]
    return likely[:most] if len(likely) >= AT_LEAST else rows[:AT_LEAST]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("request", metavar="REQUEST")
    parser.add_argument("--dry-run", action="store_true", help="print what would be sent and send nothing")
    asked = parser.parse_args()
    if not asked.request.strip():
        parser.error("REQUEST is empty")
    client = None if asked.dry_run else decisions.client()  # first: it may start this script again
    here, unsent = read_sources(), Unsent()
    if not here:
        parser.error("no src/ here: run it from the checkout's root")
    commit, public = read_published() if client or asked.dry_run else ("", {})
    files, found = search(asked.request, public or here, client if client and public else unsent)
    if asked.dry_run:
        bodies, size = decisions.estimate(unsent.requests if public else [])
        print(json.dumps(bodies, ensure_ascii=False, indent=2))
        print(size if public else NOT_PUBLIC, file=sys.stderr)
        return 0
    gone = " (作業ツリーに無い。%s での場所)" % commit[:8]
    print("変える見込みの高い順 (数字は判定 AI の確率)。ここに無い場所を変えることもあります。")
    for probability, path in shown(files, FILES_SHOWN):
        print("%s  %s" % (" -- " if probability is None else "%.2f" % probability, path + ("" if path in here else gone)))
    print()
    for probability, function in shown(found, FUNCTIONS_SHOWN):
        now = as_here(function, here)
        doc = summary(now or function)[0]
        said = "%s  %s:%d %s" % (
            " -- " if probability is None else "%.2f" % probability, function.path, (now or function).line, function.name
        )
        print(said + ("" if now else gone) + (" — " + doc[:120] if doc else ""))
    print(decisions.NO_KEY if not client else client.bill() if public else NOT_PUBLIC)
    return 0


if __name__ == "__main__":
    sys.exit(main())
