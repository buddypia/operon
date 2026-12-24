#!/usr/bin/env python3
"""Does each changed translation say what its Japanese says? Change 388.

    python3 scripts/check-translations.py              rows changed since main
    python3 scripts/check-translations.py --base REF   rows changed since REF
    python3 scripts/check-translations.py --all        every row
    python3 scripts/check-translations.py --dry-run    print what would be sent, send nothing

Reads EN_TABLE and KO_TABLE in src/i18n_tables.rs and prints one line for each
row to read again, with the reason. Correct rows are only counted.

    誤りの疑い  the placeholders differ, or the model says it is a mistake
    要確認      undecided

Compared here, without a model: placeholders and their order, digits, and every
control a message names in 「」, which must have a row and appear under its own
translation. The meaning is one question per row through scripts/decisions.py.
Measured on 640 planted mistakes: 94.7% called a mistake, 5.2% left to read,
0.2% passed. On 1,574 rows in use: 0.8% called a mistake and 6.7% left to read,
most of them right: the model does not see the screen a short label is on.
Mistakes people really made are harder: of 7 corrected in the past the model
alone saw 3, with the comparisons 6. So it is advice for whoever edits the
table, not a gate.

The rows asked about leave this machine as they stand here, committed or not: a
mistake is to be found before it is pushed, and they are words of the screen on
their way to the public repository. Without a key nothing is sent.
`scripts/change.py verify` runs this by itself when the tables changed.

Exit 0 nothing to read again, 1 rows to read again, 2 usage or no table.
Without a key or an answer the last line says 判定なし: that is not a pass, and
it does not change the exit status.
"""

import argparse
import bisect
import collections
import json
import os
import re
import subprocess
import sys
import unicodedata

sys.dont_write_bytecode = True  # no import cache in the checkout
import decisions

TABLES = "src/i18n_tables.rs"
LANGUAGES = {"EN": "English", "KO": "Korean"}
MAIN = ("origin/main", "main")
SECONDS, ROWS_PER_SECOND = 60, 5  # a run's time limit: the larger of the two

LITERAL = re.compile(r'//[^\n]*|"((?:[^"\\]|\\.)*)"', re.S)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}
HOLE = re.compile(r"\{[^{}]*\}")
CONTROL = re.compile(r"「([^」{}]+)」")
NOT_JA = re.compile(r"ない|ません|なし|なく|ずに|せず|失敗|不能|不可|未|無効|拒否")
NOT = {
    "EN": re.compile(
        r"\b(not|no|cannot|without|never|nothing|none|nor|neither|unless|unable|fail\w*|declin\w*|refus\w*"
        r"|reject\w*|disabl\w*|invalid|missing|un\w+|in\w+able|until|yet)\b|n't",
        re.I,
    ),
    "KO": re.compile(r"않|못|없|아니|아닙|안 |실패|미|불가|무효|거부|비활성|말"),
}

Row = collections.namedtuple("Row", "language key text line")


def unescape(text):
    text = re.sub(r"\\\n\s*", "", text)
    return re.sub(
        r"\\u\{([0-9a-fA-F]+)\}|\\(.)",
        lambda m: chr(int(m.group(1), 16)) if m.group(1) else ESCAPES.get(m.group(2), m.group(2)),
        text,
    )


def rows(source):
    """Every row of both tables in file order. ValueError when they are not there."""
    ends = [m.start() for m in re.finditer("\n", source)]
    found = []
    for language in LANGUAGES:
        start = source.index("[", source.index("%s_TABLE: Table = " % language))
        strings = [m for m in LITERAL.finditer(source, start, source.index("\n];", start)) if m.group(1) is not None]
        if len(strings) % 2:
            raise ValueError("%s_TABLE: a row without two strings" % language)
        for key, text in zip(strings[::2], strings[1::2]):
            line = bisect.bisect_left(ends, key.start()) + 1
            found.append(Row(language, unescape(key.group(1)), unescape(text.group(1)), line))
    return found


def git(*arguments):
    try:
        done = subprocess.run(["git", *arguments], capture_output=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    return done.stdout.decode("utf-8", "replace") if done.returncode == 0 else None


def plain(text):
    return HOLE.sub(" ", unicodedata.normalize("NFKC", text))


def negations(row):
    """The negative word of each side, or None."""
    ja, other = NOT_JA.search(plain(row.key)), NOT[row.language].search(plain(row.text))
    return ja and ja.group(), other and other.group().strip()


def question(language):
    return decisions.YesNo(
        "The input holds one line of an app's screen in Japanese and its %s translation. Does the translation contain "
        "a mistake that changes what the user is told? Mistakes are: a lost or added 'not', success told as failure, "
        "something to do told as running or done, another object, button, screen, product or action, another number "
        "or unit, exchanged {placeholders}, a sentence or condition left out, or the text of some other line. "
        "Wording, politeness, word order and length are no mistakes." % LANGUAGES[language],
        "The translation has at least one such mistake.",
        "The translation says the same as the Japanese.",
    )


def request(row):
    """What is sent for a row: the two texts and, when only one side is negative, a note of that."""
    name = LANGUAGES[row.language]
    text = "Japanese: %s\n%s: %s" % (row.key, name, row.text)
    ja, other = negations(row)
    if ja and not other:
        text += "\nNote: the Japanese has a negative form (%s); no negative word was found in the %s." % (ja, name)
    if other and not ja:
        text += "\nNote: the %s has a negative word (%s); no negative form was found in the Japanese." % (name, other)
    return text, {"mistake": question(row.language)}


def compared(row):
    """What the two texts alone show: (sure of a mistake, reasons to read the row)."""
    ours, theirs = HOLE.findall(row.key), HOLE.findall(row.text)
    reasons = []
    if ours != theirs:
        reasons.append("差し込み %s → %s" % (" ".join(ours) or "なし", " ".join(theirs) or "なし"))
    digits = [re.findall(r"\d+", plain(text)) for text in (row.key, row.text)]
    if sorted(digits[0]) != sorted(digits[1]):
        reasons.append("数字 %s → %s" % tuple(" ".join(found) or "なし" for found in digits))
    return sorted(ours) != sorted(theirs), reasons


def controls(row, table):
    """The controls the message names that have no row, or appear under another translation."""
    reasons = []
    for name in CONTROL.findall(row.key):
        shown = next(filter(None, (table.get((row.language, name + end)) for end in ("", "…", "する"))), None)
        if shown is None:
            reasons.append("「%s」という操作の行がない" % name)
        elif shown.rstrip("….").strip().lower() not in row.text.lower():
            reasons.append("「%s」の訳は %s" % (name, json.dumps(shown, ensure_ascii=False)))
    return reasons


def changed(now, ref):
    """(rows to judge, unchanged rows that name a changed control, the commit compared with)."""
    commits = (git("merge-base", "HEAD", name) for name in ([ref] if ref else MAIN))
    commit = next((found.strip() for found in commits if found), None)
    if commit is None:
        raise LookupError("比べるコミットがありません: %s" % (ref or "、".join(MAIN)))
    before = git("show", "%s:%s" % (commit, TABLES))
    old = {(row.language, row.key): row.text for row in rows(before)} if before else {}
    judged = [row for row in now if old.get((row.language, row.key)) != row.text]
    moved = {(row.language, row.key.rstrip("…")) for row in judged}
    known = set(judged)
    naming = [
        row for row in now if row not in known and any((row.language, name) in moved for name in CONTROL.findall(row.key))
    ]
    return judged, naming, commit[:8]


def show(verdict, row, reasons):
    texts = " => ".join(json.dumps(text, ensure_ascii=False) for text in (row.key, row.text))
    print("%s %s %s:%d %s | %s" % (verdict, row.language, TABLES, row.line, "; ".join(reasons), texts))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    which = parser.add_mutually_exclusive_group()
    which.add_argument("--base", metavar="REF", help="compare with where HEAD left REF; origin/main without it")
    which.add_argument("--all", action="store_true", help="every row, not only the changed ones")
    parser.add_argument("--dry-run", action="store_true", help="print what would be sent and send nothing")
    asked = parser.parse_args()
    # Before anything is printed: this may start the script again, to be given the key.
    client = None if asked.dry_run else decisions.client()
    try:
        top = (git("rev-parse", "--show-toplevel") or os.getcwd()).strip()
        with open(os.path.join(top, TABLES), encoding="utf-8") as handle:
            now = rows(handle.read())
        judged, naming, since = (now, [], None) if asked.all else changed(now, asked.base)
    except (OSError, ValueError, LookupError) as error:
        print("翻訳を確かめられません: %s" % error, file=sys.stderr)
        return 2

    found = {row: compared(row) for row in judged}
    send = [row for row in judged if not found[row][0]]
    requests = [request(row) for row in send]
    if asked.dry_run:
        for language in sorted({row.language for row in send}):
            print(json.dumps(question(language).wire, ensure_ascii=False))
        for text, _ in requests:
            print(json.dumps(text, ensure_ascii=False))
        print(decisions.estimate(requests)[1])
        return 0
    limit = max(SECONDS, len(send) / ROWS_PER_SECOND)
    answers = dict(zip(send, client.ask_all(requests, limit))) if client else {}

    table = {(row.language, row.key): row.text for row in now}
    count = collections.Counter()
    for row in judged:
        sure, reasons = found[row]
        reasons = reasons + controls(row, table)
        doubt = bool(reasons)
        mistake, odds = answers[row]["mistake"] if row in answers else decisions.NOTHING
        if odds is not None:
            reasons.append("誤りの確率 %.2f" % odds)
            ja, other = negations(row)
            if bool(ja) != bool(other):
                reasons.append("否定の語は%sだけ (%s)" % ("日本語" if ja else "訳", ja or other))
        if sure or mistake == "yes":
            verdict = "誤りの疑い"
        elif doubt or (odds is not None and mistake != "no"):
            verdict = "要確認"
        else:
            verdict = "正しい" if mistake == "no" else "判定なし"
        count[verdict] += 1
        if verdict in ("誤りの疑い", "要確認"):
            show(verdict, row, reasons)
    for row in naming:
        reasons = controls(row, table)
        if reasons:
            count["操作名の変更で要確認"] += 1
            show("要確認", row, reasons)
    print(
        "翻訳 %d 行 (%s): %s"
        % (
            len(judged),
            "全行" if asked.all else "%s から変わった行" % since,
            "、".join("%s %d" % entry for entry in count.most_common()) or "確かめる行はありません",
        )
    )
    if send:
        print(client.bill() if client else decisions.NO_KEY)
    return 1 if set(count) - {"正しい", "判定なし"} else 0


if __name__ == "__main__":
    sys.exit(main())
