#!/usr/bin/env python3
"""Closed questions for the Gemini Decisions API (change 388).

    python3 scripts/decisions.py [--input FILE] [--dry-run] [--json] QUESTION...

Reads text from FILE or stdin and prints one line per question: yes, no or
unknown, the probability, the question. Other scripts import this file; the
URL, the model and the price are written here and nowhere else.

An answer is yes, no or unknown. Unknown is every failure, every malformed or
out-of-range answer and every probability in the middle band. It is never a
guess: the caller does what it did before this file existed. Answers are kept
by the content of the question under the git common directory, so an unchanged
question is paid for once.

The key is GEMINI_DECISION_API_KEY from the environment or, without it, from
an installed `secret` command. The text leaves this machine: send only what is
public, or is on its way there as a changed translation is. Text holding
something shaped like a key is not sent, and this machine's home directory is
written as `~`.

Exit 0 answered (unknown included), 2 the question cannot be asked,
3 no judgement: no key, or not one answer came back. 3 is not a pass.
"""

import argparse
import collections
import concurrent.futures
import hashlib
import http.client
import json
import os
import random
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.parse

URL = "https://generativelanguage.googleapis.com/v1beta/decisions"
MODEL = "gemini-decision-2"
USD_PER_MILLION_TOKENS = 0.10  # input; the API bills no output
KEY_NAME = "GEMINI_DECISION_API_KEY"

UNKNOWN = "unknown"
NO_JUDGEMENT = 3
LOW, HIGH = 0.2, 0.8  # between them a yes/no answer is unknown

QUESTIONS = 1000  # the API's own limit
CHARACTERS = 200000  # under the API's 262,144 tokens in any language
SHORT_SECONDS, LONG_SECONDS, LONG_CHARACTERS = 10, 30, 40000
RETRIES = 2
WORKERS = 8
GIVE_UP = 3  # failures in a row after which nothing more is sent
IDLE_SECONDS = 20  # a connection unused this long may be closed at the far end
ANSWER_BYTES = 4 * 1024 * 1024
CACHE_BYTES = 8 * 1024 * 1024

QUESTION_ID = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
KEY_SHAPE = re.compile(r"[\x21-\x7e]{8,512}\Z")
SECRET = re.compile(
    r"AIza[0-9A-Za-z_-]{30}|-----BEGIN [A-Z ]*PRIVATE KEY"
    # Not `\b`: a Japanese letter before the key would count as part of its word.
    r"|(?<![0-9A-Za-z_])(?:sk-[0-9A-Za-z_-]{20}|gh[a-z]_[0-9A-Za-z]{20}|github_pat_[0-9A-Za-z_]{20}"
    r"|AKIA[0-9A-Z]{16}|xox[a-z]-[0-9A-Za-z-]{10})"
)

Answer = collections.namedtuple("Answer", "verdict value")
NOTHING = Answer(UNKNOWN, None)


class Refused(ValueError):
    """A question the API would reject, caught before it is sent."""


def number(value, low, high):
    """`value` as a float, None outside the range. That leaves out NaN, and an integer no float can hold."""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return float(value) if low <= value <= high else None


def filled(text, what):
    if not isinstance(text, str) or not text.strip():
        raise Refused("%s が空です" % what)
    return text


def outgoing(text):
    """The text as it is sent: without the name of this machine's home directory."""
    home = os.path.expanduser("~")
    return text.replace(home, "~") if len(home) > 1 else text


class YesNo:
    """A yes/no question. `yes` and `no` say what each answer means."""

    def __init__(self, text, yes, no, low=LOW, high=HIGH):
        if not 0 <= low < high <= 1:
            raise Refused("しきい値は 0 <= low < high <= 1 です: %s, %s" % (low, high))
        self.low, self.high = low, high
        self.wire = {
            "type": "noul",
            "instructions": outgoing(filled(text, "質問")),
            "criteria": {
                "true_description": outgoing(filled(yes, "はいの説明")),
                "false_description": outgoing(filled(no, "いいえの説明")),
            },
        }

    def words(self):
        return [self.wire["instructions"], *self.wire["criteria"].values()]

    def read(self, answer):
        value = number(answer.get("noul"), 0, 1)
        if value is None:
            return NOTHING
        verdict = "yes" if value >= self.high else "no" if value <= self.low else UNKNOWN
        return Answer(verdict, value)


def check(text, questions):
    """Every rule of the API that one bad question would fail the whole request on."""
    filled(text, "入力")
    if not isinstance(questions, dict) or not 1 <= len(questions) <= QUESTIONS:
        raise Refused("質問は 1〜%d 個です" % QUESTIONS)
    for name, question in questions.items():
        if not isinstance(name, str) or not QUESTION_ID.match(name):
            raise Refused("質問の名前が使えません: %r" % (name,))
        if not isinstance(question, YesNo):
            raise Refused("質問の種類が分かりません: %s" % name)
    size = len(text) + sum(len(json.dumps(q.wire, ensure_ascii=False)) for q in questions.values())
    if size > CHARACTERS:
        raise Refused("入力が長すぎます: %d 文字 (上限 %d)" % (size, CHARACTERS))


class Cache:
    """Answers by question, one JSON line each. Losing it costs money, never an answer."""

    def __init__(self, path):
        self.path, self.rows = path, {}
        try:
            with open(path, encoding="utf-8", errors="replace") as handle:
                lines = handle.readlines()
        except OSError:
            return
        if sum(len(line) for line in lines) > CACHE_BYTES:
            lines = lines[len(lines) // 2 :]
            self.shrink(lines)
        for line in lines:
            try:
                row = json.loads(line)
                self.rows[row["question"]] = row["answer"]
            except (ValueError, KeyError, TypeError):
                continue

    def shrink(self, lines):
        scratch = "%s.%d" % (self.path, os.getpid())
        try:
            with open(scratch, "w", encoding="utf-8") as handle:
                handle.writelines(lines)
            os.replace(scratch, self.path)
        except OSError:
            pass

    def put(self, question, answer):
        self.rows[question] = answer
        line = json.dumps({"question": question, "answer": answer}, ensure_ascii=False) + "\n"
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            with open(self.path, "a", encoding="utf-8") as handle:
                handle.write(line)
        except OSError:
            pass


def cache_path():
    """One file for every worktree: under the git common directory, else in .tmp."""
    try:
        done = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"], capture_output=True, text=True, timeout=10
        )
        if done.returncode == 0 and done.stdout.strip():
            return os.path.join(os.path.abspath(done.stdout.strip()), "operon", "decisions.jsonl")
    except (OSError, subprocess.SubprocessError):
        pass
    return os.path.join(os.getcwd(), ".tmp", "decisions.jsonl")


def digest(text, wire):
    """The cache's name for a question. What a stand-in server says is never reused for the model."""
    whole = json.dumps([loopback_url() or MODEL, text, wire], ensure_ascii=False, sort_keys=True)
    return hashlib.sha256(whole.encode("utf-8", "replace")).hexdigest()


def loopback_url():
    """A test's stand-in server. Only this machine: the key goes where this says."""
    other = os.environ.get("OPERON_DECISIONS_URL", "")
    return other if re.match(r"http://127\.0\.0\.1:\d+/\Z", other) else None


class Client:
    """Asks questions, several at a time, and counts what they cost."""

    def __init__(self, key, cache=None):
        self.key, self.cache = key, cache
        self.url = urllib.parse.urlsplit(loopback_url() or URL)
        self.lock, self.local = threading.Lock(), threading.local()
        self.sent = self.kept = self.tokens = self.in_a_row = 0
        self.failures = collections.Counter()

    def ask(self, text, questions, deadline=None):
        """{name: Answer} for every question. Never raises for the network or the service."""
        check(text, questions)
        text = outgoing(text)
        answers, open_questions = {}, {}
        for name, question in questions.items():
            held = self.cache.rows.get(digest(text, question.wire)) if self.cache else None
            answers[name] = question.read(held) if isinstance(held, dict) else NOTHING
            if answers[name].value is None:
                open_questions[name] = question
        with self.lock:
            self.kept += len(questions) - len(open_questions)
        if not open_questions:
            return answers
        given = self.post(text, open_questions, deadline)
        if given is None:
            return answers
        for name, question in open_questions.items():
            answer = given.get(name)
            if not isinstance(answer, dict):
                continue
            answers[name] = question.read(answer)
            if answers[name].value is not None and self.cache:
                with self.lock:
                    self.cache.put(digest(text, question.wire), answer)
        if any(answers[name].value is None for name in open_questions):
            self.fail("読めない答え", quiet=True)
        return answers

    def ask_all(self, requests, seconds=None):
        """`ask` for every (text, questions), in order, WORKERS at a time."""
        requests = list(requests)
        for text, questions in requests:
            check(text, questions)
        deadline = None if seconds is None else time.monotonic() + seconds
        with concurrent.futures.ThreadPoolExecutor(WORKERS) as pool:
            return list(pool.map(lambda request: self.ask(*request, deadline), requests))

    def post(self, text, questions, deadline):
        """The `answers` of one request, or None with the reason counted."""
        # Before it is JSON, where a key after a line break follows the `n` of its escape.
        if any(map(SECRET.search, [text] + [word for q in questions.values() for word in q.words()])):
            return self.fail("鍵らしい文字列を含むため送らず", quiet=True)
        body = {"model": MODEL, "input": text, "questions": {n: q.wire for n, q in questions.items()}}
        data = json.dumps(body, ensure_ascii=False).encode("utf-8", "replace")
        for attempt in range(RETRIES + 1):
            limit = LONG_SECONDS if len(data) > LONG_CHARACTERS else SHORT_SECONDS
            if deadline is not None:
                limit = min(limit, deadline - time.monotonic())
            with self.lock:
                stopped = self.in_a_row >= GIVE_UP
            if stopped or limit <= 0:
                return self.fail("続けて失敗したため送らず" if stopped else "時間切れ", quiet=True)
            status, answer = self.exchange(data, limit)
            if status == 200:
                return self.succeed(answer)
            if status != 429 and not 500 <= status <= 599:
                break
            if attempt < RETRIES:
                pause = (0.5 * 3**attempt) * (0.5 + random.random())
                if deadline is not None:
                    pause = max(0, min(pause, deadline - time.monotonic()))
                time.sleep(pause)
        return self.fail("HTTP %d" % status if status else answer)

    def succeed(self, answer):
        usage = answer.get("usage") if isinstance(answer.get("usage"), dict) else {}
        tokens = number(usage.get("total_input_tokens"), 0, 1e9)
        given = answer.get("answers")
        with self.lock:
            self.in_a_row = 0
            self.sent += 1
            self.tokens += int(tokens or 0)
        return given if isinstance(given, dict) else self.fail("答えの形が違う")

    def fail(self, reason, quiet=False):
        """Counts one request without a judgement. Returns None, for the caller to return."""
        with self.lock:
            self.failures[reason] += 1
            self.in_a_row += 0 if quiet else 1

    def exchange(self, data, limit):
        """One POST on this thread's connection: (status, parsed answer or reason)."""
        connection = getattr(self.local, "connection", None)
        if connection is not None and time.monotonic() - self.local.used > IDLE_SECONDS:
            connection.close()
            connection = None
        if connection is None:
            kind = http.client.HTTPSConnection if self.url.scheme == "https" else http.client.HTTPConnection
            connection = self.local.connection = kind(self.url.hostname, self.url.port, timeout=limit)
        connection.timeout = limit
        if connection.sock is not None:
            connection.sock.settimeout(limit)
        try:
            connection.request(
                "POST",
                self.url.path,
                data,
                {"Content-Type": "application/json", "x-goog-api-key": self.key},
            )
            response = connection.getresponse()
            body = response.read(ANSWER_BYTES + 1)
            self.local.used = time.monotonic()
            if response.status != 200 or len(body) > ANSWER_BYTES:
                connection.close()
                self.local.connection = None
            if len(body) > ANSWER_BYTES:
                return 0, "答えが大きすぎる"
            answer = json.loads(body.decode("utf-8", "replace")) if response.status == 200 else {}
            return (response.status, answer) if isinstance(answer, dict) else (0, "答えの形が違う")
        except (OSError, http.client.HTTPException, ValueError, RecursionError) as error:
            # The type alone: an error's own text can quote the header with the key.
            connection.close()
            self.local.connection = None
            return 0, "時間切れ" if isinstance(error, (TimeoutError, socket.timeout)) else type(error).__name__

    def bill(self):
        """What was asked and what it cost, for the end of a report."""
        said = "判定の費用: 送信 %d 回、入力 %s トークン、$%.4f、再利用した答え %d 件" % (
            self.sent,
            format(self.tokens, ","),
            self.tokens * USD_PER_MILLION_TOKENS / 1e6,
            self.kept,
        )
        if self.failures:
            said += "、判定なし: " + "、".join("%s %d" % row for row in self.failures.most_common())
        return said


def key():
    """The key, or None. Runs the script again under `secret run` when only that has it."""
    held = os.environ.get(KEY_NAME, "").strip()
    if held:
        return held if KEY_SHAPE.match(held) else None
    keeper = shutil.which("secret")
    if keeper is None or os.environ.get("OPERON_DECISIONS_KEYED") or not os.path.isfile(sys.argv[0]):
        return None
    try:
        # `which` answers by its status and prints no value.
        found = subprocess.run(
            [keeper, "which", KEY_NAME],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=30,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if found.returncode != 0:
        return None
    os.environ["OPERON_DECISIONS_KEYED"] = "1"  # one try: without the key it comes back here
    sys.stdout.flush()
    sys.stderr.flush()
    os.execv(keeper, [keeper, "run", KEY_NAME, "--", sys.executable, *sys.argv])


NO_KEY = "判定なし: %s がありません。登録は `secret set %s`、または環境変数で渡してください" % (KEY_NAME, KEY_NAME)


def client():
    """A client with the shared cache, or None when there is no key."""
    held = key()
    return Client(held, Cache(cache_path())) if held else None


def estimate(requests):
    """What a dry run prints: the bodies, and their size as an upper guess of the cost."""
    bodies = [
        {"model": MODEL, "input": outgoing(text), "questions": {name: q.wire for name, q in questions.items()}}
        for text, questions in requests
    ]
    characters = sum(len(json.dumps(body, ensure_ascii=False)) for body in bodies)
    return bodies, "送信しません: %d 回分、%s 文字 (1 文字 1 トークンとして最大 $%.4f)" % (
        len(bodies),
        format(characters, ","),
        characters * USD_PER_MILLION_TOKENS / 1e6,
    )


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("questions", nargs="+", metavar="QUESTION")
    parser.add_argument("--input", metavar="FILE", help="the text to judge; stdin without it")
    parser.add_argument("--dry-run", action="store_true", help="print what would be sent and send nothing")
    parser.add_argument("--json", action="store_true")
    asked = parser.parse_args(arguments)
    try:
        held = None if asked.dry_run else client()  # before stdin is read: it may start again
        if held is None and not asked.dry_run:
            print(NO_KEY, file=sys.stderr)
            return NO_JUDGEMENT
        if asked.input:
            with open(asked.input, encoding="utf-8", errors="replace") as handle:
                text = handle.read()
        else:
            text = sys.stdin.read()
        questions = {
            "q%d" % at: YesNo(question, "The text shows that the answer is yes.", "The text shows that the answer is no.")
            for at, question in enumerate(asked.questions)
        }
        check(text, questions)
    except (OSError, Refused) as error:
        print(error, file=sys.stderr)
        return 2
    if asked.dry_run:
        bodies, size = estimate([(text, questions)])
        print(json.dumps(bodies, ensure_ascii=False, indent=2))
        print(size, file=sys.stderr)
        return 0
    answers = held.ask(text, questions)
    if asked.json:
        rows = [
            {"question": q, "verdict": answers["q%d" % at].verdict, "probability": answers["q%d" % at].value}
            for at, q in enumerate(asked.questions)
        ]
        print(json.dumps(rows, ensure_ascii=False, indent=2))
    else:
        for at, question in enumerate(asked.questions):
            verdict, value = answers["q%d" % at]
            print("%-7s %s  %s" % (verdict, "  - " if value is None else "%.2f" % value, question))
    print(held.bill(), file=sys.stderr)
    return 0 if any(a.value is not None for a in answers.values()) else NO_JUDGEMENT


if __name__ == "__main__":
    sys.exit(main())
