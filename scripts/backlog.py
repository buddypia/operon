#!/usr/bin/env python3
"""The backlog: work a session left undone, kept as GitHub issues (change 323, 428).

    python3 scripts/backlog.py add --title T --kind remaining|improvement|problem \\
            --impact N --confidence N --ease N [--urgency N] \\
            [--moscow must|should|could|wont] [--body TEXT] [--source TEXT]
    python3 scripts/backlog.py list [--by hybrid|wsjf|ice|quadrant] \\
            [--moscow LEVEL] [--kind KIND] [--unclaimed] [--json]
    python3 scripts/backlog.py board [--view moscow|matrix|status] \\
            [--by hybrid|wsjf|ice|quadrant] [--kind KIND] [--unclaimed] \\
            [--width N] [--no-color] [--json]
    python3 scripts/backlog.py show NUMBER [--json]
    python3 scripts/backlog.py decide NUMBER --moscow must|should|could|wont|auto \\
            [--reason TEXT]
    python3 scripts/backlog.py claim [NUMBER] [--by hybrid|wsjf|ice|quadrant] [--json]
    python3 scripts/backlog.py release NUMBER [--reason TEXT]
    python3 scripts/backlog.py score NUMBER --impact N --confidence N --ease N \\
            [--urgency N] [--moscow must|should|could|wont|auto]
    python3 scripts/backlog.py done NUMBER [--ref TEXT]

No file is kept here. Every fact is on the repository's issues, reached through
`gh api`, so the main checkout and every worktree read one list.

Prioritization uses a Hybrid Decision Framework (change 428):
- Weighted Scoring (default rank): Impact 35% + Urgency 30% + Confidence 15% + Ease 20%
  (10..100 integer; legacy ICE-only issues use neutral urgency U_eff=5).
- Cost of Delay / WSJF: ((Impact + U_eff) * Confidence) / Effort, Effort = 11 - Ease.
- MoSCoW: MUST / SHOULD / COULD / WON'T (auto-derived or explicitly overridden via decide).
- 2x2 Impact-Effort Matrix: Quick Win / Major Bet / Fill-in / Defer.
- ICE: Impact * Confidence * Ease (preserved for backward compatibility and --by ice).

An item is held while it carries a claim comment; of several claims the one
GitHub numbered first wins and the others remove themselves.

A claim at least STALE_HOURS old whose holder left neither a linked working
copy of that name nor a commit naming the item as `(#N)` is given back by the
next `claim` that reaches it (change 324). A claim made on the main copy moves
into the working copy that names it with `claim NUMBER`, if that copy was
created after the claim. When git cannot answer, nothing is given back.

Exit 0 done (including "nothing to claim"), 2 refused or GitHub unreachable,
3 the named item is already held.

The main checkout's allowlist admits this file by name
(.claude/config/worktree-policy.json), which is why docs/sdlc/risk.yaml lists
it as gate configuration.
"""

import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import unicodedata

LABEL = "backlog"
KINDS = {"remaining": "残り作業", "improvement": "改善", "problem": "問題"}
LABEL_COLOURS = {LABEL: "5319e7", "remaining": "fbca04", "improvement": "a2eeef", "problem": "d73a4a"}
SCORES = ("impact", "confidence", "ease")

DEFAULT_URGENCY = 5
WEIGHTS = (35, 30, 15, 20)  # impact, urgency, confidence, ease (sums to 100)
MOSCOW_LEVELS = ("must", "should", "could", "wont")
MOSCOW_RANK = {"must": 0, "should": 1, "could": 2, "wont": 3}
MOSCOW_SHORT = {"must": "MUST", "should": "SHOULD", "could": "COULD", "wont": "WON'T"}
MOSCOW_LABELS = {
    "must": "MUST · 今すぐ対応",
    "should": "SHOULD · 次に優先",
    "could": "COULD · 余裕があれば",
    "wont": "WON'T · 保留/スコープ外",
}
QUADRANT_LEVELS = ("quick_win", "major_bet", "fill_in", "defer")
QUADRANT_RANK = {"quick_win": 0, "major_bet": 1, "fill_in": 2, "defer": 3}
QUADRANT_SHORT = {"quick_win": "QW", "major_bet": "MB", "fill_in": "FI", "defer": "DF"}
QUADRANT_LABELS = {
    "quick_win": "Quick Win (高価値×低工数)",
    "major_bet": "Major Bet (高価値×高工数)",
    "fill_in": "Fill-in (低価値×低工数)",
    "defer": "Defer (低価値×高工数)",
}
SORT_MODES = ("hybrid", "wsjf", "ice", "quadrant")
SORT_LABELS = {
    "hybrid": "Hybrid: I35% + U30% + C15% + E20%",
    "wsjf": "WSJF: ((I + U) × C) ÷ Effort",
    "ice": "ICE: I × C × E",
    "quadrant": "2×2 Matrix: QW → MB → FI → DF",
}
BOARD_VIEWS = ("moscow", "matrix", "status")

REPOSITORY = "repos/{owner}/{repo}/"  # gh fills both in from the directory it runs in
PAGE = 100
PAGES = 10
COMMENT_READS = 100
ANSWER_BYTES = 32 * 1024 * 1024
PRINTED_BODY_BYTES = 16 * 1024
TITLE_CHARACTERS = 256
BODY_CHARACTERS = 60000
TIMEOUT_SECONDS = 60
STALE_HOURS = 24
GIT_ANSWER_BYTES = 1024 * 1024
# A git hook exports these to its children; left in, git would read the hook's
# repository instead of the one this command runs in.
REPOSITORY_POINTERS = ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR")

ICE_LINE = re.compile(r"<!-- backlog ice: impact=(\d+) confidence=(\d+) ease=(\d+) -->")
PRIORITY_LINE = re.compile(r"<!-- backlog priority: ([^\n]*?) -->")
URGENCY_FIELD = re.compile(r"\burgency=(\d+)\b")
MOSCOW_FIELD = re.compile(r"\bmoscow=(must|should|could|wont|auto)\b")
OWNED_LINES = re.compile(
    r"\n*^(?:ICE \d+ = [^\n]*|Priority \d+ [^\n]*)\n"
    r"<!-- backlog ice: [^\n]*-->[ \t]*"
    r"(?:\n<!-- backlog priority: [^\n]*-->[ \t]*)?$"
    r"|\n*^<!-- backlog priority: [^\n]*-->[ \t]*$",
    re.M,
)
# The whole comment, so text that only quotes the line holds nothing.
CLAIM_COMMENT = re.compile(r"\A着手しました: [^\n]*\n<!-- backlog claim: by=([^\n]*?) -->\s*\Z")
# The repository is public and anyone may comment; only these may hold an item.
CLAIMANTS = ("OWNER", "MEMBER", "COLLABORATOR")

ANSI_ESCAPE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
CONTROL_CHAR = re.compile(r"[\x00-\x1f\x7f-\x9f]")


class Refused(Exception):
    """Something the person or the session reads, with the exit code."""

    def __init__(self, text, code=2):
        super().__init__(text)
        self.code = code


timeout_seconds = TIMEOUT_SECONDS


def gh(method, path, payload=None):
    """One `gh api` call: parsed JSON, or None for an empty answer."""
    command = ["gh", "api", "-X", method]
    if payload is not None:
        command += ["--input", "-"]
    command.append(REPOSITORY + path)
    with tempfile.TemporaryFile() as errors:
        try:
            child = subprocess.Popen(
                command,
                stdin=subprocess.PIPE if payload is not None else subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=errors,
            )
        except FileNotFoundError:
            raise Refused("gh が見つかりません") from None
        timed_out = threading.Event()

        def stop():
            timed_out.set()
            child.kill()

        timer = threading.Timer(timeout_seconds, stop)
        timer.start()
        try:
            if payload is not None:
                try:
                    child.stdin.write(json.dumps(payload).encode())
                    child.stdin.close()
                except BrokenPipeError:
                    pass
            answer = child.stdout.read(ANSWER_BYTES + 1)
            if len(answer) > ANSWER_BYTES:
                child.kill()
            code = child.wait()
        finally:
            timer.cancel()
        if timed_out.is_set():
            raise Refused("GitHub の応答がありません (%d 秒)" % timeout_seconds)
        if len(answer) > ANSWER_BYTES:
            raise Refused("GitHub の応答が大きすぎます")
        errors.seek(0)
        said = errors.read(64 * 1024).decode("utf-8", "replace").strip()
    text = answer.decode("utf-8", "replace")
    if code != 0:
        first = said.splitlines()[0] if said else "gh が %d で終わりました" % code
        failure = Refused("GitHub に届きません: " + first)
        failure.answer = text
        raise failure
    if not text.strip():
        return None
    try:
        return json.loads(text)
    except ValueError:
        raise Refused("GitHub の応答を読めません") from None


def git(*arguments):
    """One git child in this directory: its output, or None on any failure."""
    environment = {name: value for name, value in os.environ.items() if name not in REPOSITORY_POINTERS}
    try:
        child = subprocess.Popen(
            ["git", *arguments],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=environment,
        )
    except OSError:
        return None
    timer = threading.Timer(timeout_seconds, child.kill)
    timer.start()
    try:
        answer = child.stdout.read(GIT_ANSWER_BYTES + 1)
        if len(answer) > GIT_ANSWER_BYTES:
            child.kill()
        code = child.wait()
    finally:
        timer.cancel()
        child.stdout.close()
    if code != 0 or len(answer) > GIT_ANSWER_BYTES:
        return None
    return answer.decode("utf-8", "replace")


def working_copies():
    """(the main copy's name, the names of linked copies that exist), or None."""
    text = git("worktree", "list", "--porcelain")
    if text is None:
        return None
    entries = []
    for block in text.split("\n\n"):
        lines = block.splitlines()
        paths = [line[len("worktree "):] for line in lines if line.startswith("worktree ")]
        if paths:
            locked = any(line == "locked" or line.startswith("locked ") for line in lines)
            entries.append((paths[0], locked))
    if not entries:
        return None
    main = name_of(os.path.basename(entries[0][0]))
    linked = {name_of(os.path.basename(path)) for path, locked in entries[1:] if locked or os.path.isdir(path)}
    return main, linked


def left_behind(number, held, copies):
    """True only when the claim is old, its holder has no working copy, and
    no commit names the item. Anything git cannot answer keeps the item."""
    then = moment(held["since"])
    if then is None or datetime.datetime.now(datetime.timezone.utc).timestamp() - then < STALE_HOURS * 3600:
        return False
    if copies is None or held["by"] in copies[1]:
        return False
    named = git("log", "--branches", "--remotes", "-F", "--grep", "(#%d)" % number, "-1", "--format=%H")
    return named is not None and not named.strip()


def born_after(stamp):
    """Whether this working copy was created at or after the claim's time."""
    then = moment(stamp)
    directory = git("rev-parse", "--absolute-git-dir")
    if then is None or directory is None:
        return False
    try:
        born = os.stat(directory.strip()).st_birthtime
    except (OSError, AttributeError):
        return False
    return born >= then


def pages(path):
    """Every row of a listing, up to PAGES pages, and whether more were left."""
    rows = []
    for number in range(1, PAGES + 2):
        joiner = "&" if "?" in path else "?"
        got = gh("GET", "%s%sper_page=%d&page=%d" % (path, joiner, PAGE, number)) or []
        if number > PAGES:
            # One page past the ceiling, read only to learn whether it exists.
            return rows, bool(got)
        rows += got
        if len(got) < PAGE:
            break
    return rows, False


def scores_of(body):
    found = ICE_LINE.findall(body or "")
    if not found:
        return None
    values = tuple(int(value) for value in found[-1])
    return values if all(1 <= value <= 10 for value in values) else None


def priority_meta_of(body):
    found = PRIORITY_LINE.findall(body or "")
    if not found:
        return None, None
    raw = found[-1]
    u_match = URGENCY_FIELD.search(raw)
    urgency = int(u_match.group(1)) if u_match and 1 <= int(u_match.group(1)) <= 10 else None
    m_match = MOSCOW_FIELD.search(raw)
    explicit_moscow = None if not m_match or m_match.group(1) == "auto" else m_match.group(1)
    return urgency, explicit_moscow


def compute_metrics(impact, confidence, ease, urgency=None, explicit_moscow=None):
    u_eff = urgency if urgency is not None else DEFAULT_URGENCY
    effort = 11 - ease
    ice = impact * confidence * ease
    priority = (WEIGHTS[0] * impact + WEIGHTS[1] * u_eff + WEIGHTS[2] * confidence + WEIGHTS[3] * ease + 5) // 10
    wsjf = round(((impact + u_eff) * confidence) / effort, 1)
    if priority >= 75 or (u_eff >= 8 and impact >= 7):
        auto_moscow = "must"
    elif priority >= 58:
        auto_moscow = "should"
    elif priority >= 40:
        auto_moscow = "could"
    else:
        auto_moscow = "wont"
    moscow = explicit_moscow if explicit_moscow is not None else auto_moscow
    moscow_source = "explicit" if explicit_moscow is not None else "auto"
    high_value = (impact + u_eff >= 12) or (impact >= 7) or (u_eff >= 8)
    low_effort = ease >= 6
    if high_value and low_effort:
        quadrant = "quick_win"
    elif high_value:
        quadrant = "major_bet"
    elif low_effort:
        quadrant = "fill_in"
    else:
        quadrant = "defer"
    return {
        "urgency": urgency,
        "urgency_effective": u_eff,
        "effort": effort,
        "score": ice,
        "priority": priority,
        "wsjf": wsjf,
        "moscow": moscow,
        "moscow_source": moscow_source,
        "quadrant": quadrant,
    }


def action_hint(item):
    if item["held_by"]:
        return "作業中 (進捗確認)"
    if item["score"] is None:
        return "未評価 (score で評価)"
    if item["moscow"] == "wont":
        return "スコープ外 (保留)"
    hints = {
        ("must", "quick_win"): "即着手 (Quick Win)",
        ("must", "major_bet"): "最優先・設計して着手",
        ("must", "fill_in"): "即着手 (小修正)",
        ("must", "defer"): "最優先・範囲を絞って着手",
        ("should", "quick_win"): "次点・すぐ片付く",
        ("should", "major_bet"): "次点・計画して着手",
        ("should", "fill_in"): "次点・すぐ片付く",
        ("should", "defer"): "次点・後続で対応",
        ("could", "quick_win"): "空き時間で対応",
        ("could", "major_bet"): "再評価・保留候補",
        ("could", "fill_in"): "空き時間で対応",
        ("could", "defer"): "再評価・保留候補",
    }
    return hints.get((item["moscow"], item["quadrant"]), "確認待ち")


def is_explicit_wont(item):
    return item["moscow"] == "wont" and item["moscow_source"] == "explicit"


def item_of(issue):
    body = issue.get("body") or ""
    scores = scores_of(body)
    urgency, explicit_moscow = priority_meta_of(body)
    kinds = [
        label["name"].split(":", 1)[1]
        for label in issue.get("labels", [])
        if label.get("name", "").startswith(LABEL + ":")
    ]
    item = {
        "number": issue["number"],
        "title": issue.get("title", ""),
        "kind": kinds[0] if kinds else None,
        "impact": None,
        "confidence": None,
        "ease": None,
        "urgency": None,
        "urgency_effective": None,
        "effort": None,
        "score": None,
        "priority": None,
        "wsjf": None,
        "moscow": None,
        "moscow_source": None,
        "quadrant": None,
        "recommended_action": None,
        "url": issue.get("html_url", ""),
        "body": body,
        "commented": issue.get("comments", 0) > 0,
        "held_by": None,
        "held_since": None,
        "held_known": True,
    }
    if scores:
        item.update(zip(SCORES, scores))
        item.update(compute_metrics(*scores, urgency=urgency, explicit_moscow=explicit_moscow))
    item["recommended_action"] = action_hint(item)
    return item


def sort_key(item, by="hybrid"):
    if item["score"] is None:
        return (1, 0, 0, 0, 0, item["number"])
    if by == "wsjf":
        return (0, -item["wsjf"], -item["priority"], -item["score"], 0, item["number"])
    if by == "ice":
        return (0, -item["score"], 0, 0, 0, item["number"])
    if by == "quadrant":
        return (0, QUADRANT_RANK[item["quadrant"]], MOSCOW_RANK[item["moscow"]], -item["priority"], 0, item["number"])
    return (0, MOSCOW_RANK[item["moscow"]], -item["priority"], -item["wsjf"], -item["score"], item["number"])


def open_items(by="hybrid"):
    """Open items ordered by the chosen lens; unscored items always last."""
    issues, more = pages("issues?labels=%s&state=open" % LABEL)
    items = [item_of(issue) for issue in issues if "pull_request" not in issue]
    items.sort(key=lambda item: sort_key(item, by))
    return items, more


def one_item(number):
    issue = gh("GET", "issues/%d" % number)
    names = [label.get("name") for label in (issue or {}).get("labels", [])]
    if not issue or "pull_request" in issue or LABEL not in names:
        raise Refused("#%d は backlog の項目ではありません" % number)
    if issue.get("state") != "open":
        raise Refused("#%d は閉じています" % number)
    return issue


def claims_on(number):
    """The claim comments on an issue, earliest first."""
    comments, _ = pages("issues/%d/comments" % number)
    claims = []
    for comment in comments:
        found = CLAIM_COMMENT.match(comment.get("body") or "")
        if found and comment.get("author_association") in CLAIMANTS:
            claims.append({"id": comment["id"], "by": found.group(1), "since": comment.get("created_at")})
    claims.sort(key=lambda claim: claim["id"])
    return claims


def name_of(text):
    """A directory name as a claim carries it; written and compared alike."""
    return re.sub(r"\s+|--+", "-", text)


def who():
    # The working copy's directory only: a host name is the person's, and an
    # issue is not the place for it. The copy's root, not the directory the
    # command runs in, so a session in a subdirectory is still known by the
    # working copy `left_behind` looks for.
    top = git("rev-parse", "--show-toplevel")
    here = top.strip() if top and top.strip() else os.getcwd()
    return name_of(os.path.basename(here)) or "session"


def moment(stamp):
    """GitHub's UTC time as seconds since the epoch, or None."""
    try:
        then = datetime.datetime.strptime(stamp, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)
    except (TypeError, ValueError):
        return None
    return then.timestamp()


def ago(stamp):
    then = moment(stamp)
    if then is None:
        return ""
    minutes = int((datetime.datetime.now(datetime.timezone.utc).timestamp() - then) // 60)
    if minutes < 60:
        return "%d分前" % max(minutes, 0)
    if minutes < 60 * 24:
        return "%d時間前" % (minutes // 60)
    return "%d日前" % (minutes // (60 * 24))


def badge_of(item):
    star = "*" if item["moscow_source"] == "explicit" else ""
    return "[%s%s·%s]" % (MOSCOW_SHORT[item["moscow"]], star, QUADRANT_SHORT[item["quadrant"]])


def line_of(item):
    if item["score"] is None:
        scored = "スコアを読めません"
    else:
        u_str = str(item["urgency"]) if item["urgency"] is not None else "-"
        scored = "P%d %s  WSJF %.1f  ICE %d (I%d U%s C%d E%d)" % (
            item["priority"],
            badge_of(item),
            item["wsjf"],
            item["score"],
            item["impact"],
            u_str,
            item["confidence"],
            item["ease"],
        )
    text = "#%d  %s  %s  %s" % (item["number"], scored, KINDS.get(item["kind"], "種類なし"), item["title"])
    if item["held_by"]:
        text += "  着手中: %s %s" % (item["held_by"], ago(item["held_since"]))
    elif not item["held_known"]:
        text += "  着手状況は未確認"
    return text


def public(item):
    return {key: value for key, value in item.items() if key not in ("commented", "held_known")}


def owned_lines(scores, urgency=None, explicit_moscow=None):
    impact, confidence, ease = scores
    metrics = compute_metrics(impact, confidence, ease, urgency=urgency, explicit_moscow=explicit_moscow)
    star = "*" if explicit_moscow is not None else ""
    u_str = str(urgency) if urgency is not None else "-"
    summary = "Priority %d [%s%s · %s] | WSJF %.1f | ICE %d (I%d U%s C%d E%d)" % (
        metrics["priority"],
        MOSCOW_SHORT[metrics["moscow"]],
        star,
        QUADRANT_SHORT[metrics["quadrant"]],
        metrics["wsjf"],
        metrics["score"],
        impact,
        u_str,
        confidence,
        ease,
    )
    lines = [
        summary,
        "<!-- backlog ice: impact=%d confidence=%d ease=%d -->" % (impact, confidence, ease),
    ]
    meta_parts = []
    if urgency is not None:
        meta_parts.append("urgency=%d" % urgency)
    if explicit_moscow is not None:
        meta_parts.append("moscow=%s" % explicit_moscow)
    if meta_parts:
        lines.append("<!-- backlog priority: %s -->" % " ".join(meta_parts))
    return "\n".join(lines)


def read_scores(arguments):
    values = []
    for name in SCORES:
        raw = getattr(arguments, name)
        if raw is None or not re.fullmatch(r"\d{1,2}", raw) or not 1 <= int(raw) <= 10:
            raise Refused("%s は 1 から 10 の整数です" % name)
        values.append(int(raw))
    return tuple(values)


def read_optional_urgency(raw):
    if raw is None:
        return None
    if not re.fullmatch(r"\d{1,2}", raw) or not 1 <= int(raw) <= 10:
        raise Refused("urgency は 1 から 10 の整数です")
    return int(raw)


def read_moscow(raw, allow_auto=False, optional=False):
    if raw is None:
        if optional:
            return None
        allowed = (*MOSCOW_LEVELS, "auto") if allow_auto else MOSCOW_LEVELS
        raise Refused("moscow は %s のいずれかです" % ", ".join(allowed))
    allowed = (*MOSCOW_LEVELS, "auto") if allow_auto else MOSCOW_LEVELS
    if raw not in allowed:
        raise Refused("moscow は %s のいずれかです" % ", ".join(allowed))
    return raw


def check_sort_mode(by):
    if by not in SORT_MODES:
        raise Refused("by は %s のいずれかです" % ", ".join(SORT_MODES))
    return by


def check_kind_filter(kind):
    if kind is not None and kind not in KINDS:
        raise Refused("kind は %s のいずれかです" % ", ".join(KINDS))
    return kind


def same_title(text):
    return " ".join(text.split()).casefold()


def ensure_labels(kind):
    existing, _ = pages("labels")
    names = {label.get("name") for label in existing}
    for name, colour in ((LABEL, LABEL_COLOURS[LABEL]), ("%s:%s" % (LABEL, kind), LABEL_COLOURS[kind])):
        if name in names:
            continue
        try:
            gh("POST", "labels", {"name": name, "color": colour})
        except Refused as failure:
            # Another session created it between the read and the write.
            if "already_exists" not in getattr(failure, "answer", ""):
                raise


def hydrate_items(by="hybrid", kind=None, moscow=None, unclaimed=False):
    items, more = open_items(by=by)
    items = dedupe_open_items(items)
    reads = 0
    for item in items:
        if item["commented"]:
            if reads >= COMMENT_READS:
                item["held_known"] = False
            else:
                reads += 1
                claims = claims_on(item["number"])
                if claims:
                    item["held_by"], item["held_since"] = claims[0]["by"], claims[0]["since"]
        item["recommended_action"] = action_hint(item)
    if kind is not None:
        items = [item for item in items if item["kind"] == kind]
    if moscow is not None:
        items = [item for item in items if item["moscow"] == moscow]
    if unclaimed:
        items = [item for item in items if not item["held_by"]]
    return items, more


def add(arguments):
    title = " ".join((arguments.title or "").split())
    if not title:
        raise Refused("タイトルが空です")
    if len(title) > TITLE_CHARACTERS:
        raise Refused("タイトルが長すぎます (%d 文字まで)" % TITLE_CHARACTERS)
    if arguments.kind not in KINDS:
        raise Refused("kind は %s のいずれかです" % ", ".join(KINDS))
    scores = read_scores(arguments)
    urgency = read_optional_urgency(arguments.urgency)
    explicit_moscow = read_moscow(arguments.moscow, allow_auto=False, optional=True)
    parts = [arguments.body.strip()] if arguments.body and arguments.body.strip() else []
    if arguments.source:
        parts.append("発見元: " + arguments.source.strip())
    parts.append(owned_lines(scores, urgency=urgency, explicit_moscow=explicit_moscow))
    body = "\n\n".join(parts)
    if len(body) > BODY_CHARACTERS:
        raise Refused("本文が長すぎます (%d 文字まで)" % BODY_CHARACTERS)

    def earliest_same():
        items, _ = open_items()
        same = [item["number"] for item in items if same_title(item["title"]) == same_title(title)]
        return min(same) if same else None

    existing = earliest_same()
    if existing is not None:
        print("既に登録されています: #%d" % existing)
        return 0
    ensure_labels(arguments.kind)
    issue = gh("POST", "issues", {"title": title, "body": body, "labels": [LABEL, "%s:%s" % (LABEL, arguments.kind)]})
    number = issue["number"]
    earlier = earliest_same()
    if earlier is not None and earlier < number:
        gh("POST", "issues/%d/comments" % number, {"body": "重複: #%d" % earlier})
        gh("PATCH", "issues/%d" % number, {"state": "closed", "state_reason": "not_planned"})
        print("既に登録されています: #%d" % earlier)
        return 0
    metrics = compute_metrics(*scores, urgency=urgency, explicit_moscow=explicit_moscow)
    star = "*" if explicit_moscow is not None else ""
    print(
        "#%d P%d [%s%s·%s] ICE %d %s %s"
        % (
            number,
            metrics["priority"],
            MOSCOW_SHORT[metrics["moscow"]],
            star,
            QUADRANT_SHORT[metrics["quadrant"]],
            metrics["score"],
            KINDS[arguments.kind],
            title,
        )
    )
    if issue.get("html_url"):
        print(issue["html_url"])
    return 0


def dedupe_open_items(items):
    """Close unclaimed higher-numbered open duplicates with the same normalized title.

    GitHub's issue listing is eventually consistent right after a write, so two
    concurrent `add` calls with the same title can both survive their own check.
    Closing unclaimed later duplicates on `list` and `claim` converges the list
    back to the earliest issue without disturbing an already-claimed item.
    """
    earliest = {}
    for item in items:
        key = same_title(item["title"])
        if key not in earliest or item["number"] < earliest[key]:
            earliest[key] = item["number"]
    kept = []
    for item in items:
        keeper = earliest[same_title(item["title"])]
        if item["number"] == keeper:
            kept.append(item)
            continue
        if item["commented"] and claims_on(item["number"]):
            kept.append(item)
            continue
        try:
            gh("POST", "issues/%d/comments" % item["number"], {"body": "重複: #%d" % keeper})
            gh("PATCH", "issues/%d" % item["number"], {"state": "closed", "state_reason": "not_planned"})
        except Refused:
            kept.append(item)
    return kept


def list_items(arguments):
    by = check_sort_mode(arguments.by)
    kind = check_kind_filter(arguments.kind)
    moscow = read_moscow(arguments.moscow, allow_auto=False, optional=True)
    items, more = hydrate_items(by=by, kind=kind, moscow=moscow, unclaimed=arguments.unclaimed)
    if arguments.json:
        print(json.dumps([public(item) for item in items], ensure_ascii=False))
        return 0
    if not items:
        print("backlog は空です")
    for item in items:
        print(line_of(item))
    if more:
        print("%d 件を超える項目は読んでいません" % (PAGE * PAGES))
    return 0


def claim_body(by):
    return "着手しました: %s\n<!-- backlog claim: by=%s -->" % (by, by)


def claim(arguments):
    by_mode = check_sort_mode(arguments.by)
    if arguments.number is not None:
        candidates, named = [item_of(one_item(arguments.number))], True
    else:
        items, _ = open_items(by=by_mode)
        items = dedupe_open_items(items)
        candidates = [item for item in items if item["score"] is not None and not is_explicit_wont(item)]
        named = False
    tried = 0
    copies = False  # read once, when the first held item needs it
    for item in candidates:
        number = item["number"]
        if tried >= COMMENT_READS:
            break
        tried += 1
        holder = None
        if item["commented"]:
            claims = claims_on(number)
            holder = claims[0]["by"] if claims else None
        if holder is not None:
            here = who()
            if copies is False:
                copies = working_copies()
            # Every session on the main copy shares its name, so only a linked
            # copy can tell that a claim under its name is its own.
            linked_here = copies is not None and here in copies[1] and here != copies[0]
            if named and linked_here and holder == here:
                item["held_by"], item["held_since"] = holder, claims[0]["since"]
                item["recommended_action"] = action_hint(item)
                show_claimed(item, arguments.json)
                return 0
            if named and linked_here and holder == copies[0] and born_after(claims[0]["since"]):
                move_here(item, claims, arguments.json)
                return 0
            if left_behind(number, claims[0], copies):
                give_back(number, holder)
                holder = None
        if holder is None:
            by = who()
            mine = gh("POST", "issues/%d/comments" % number, {"body": claim_body(by)})
            try:
                claims = claims_on(number)
            except Refused:
                withdraw(mine["id"])
                raise
            if claims and claims[0]["id"] == mine["id"]:
                item["held_by"], item["held_since"] = by, claims[0]["since"]
                item["recommended_action"] = action_hint(item)
                show_claimed(item, arguments.json)
                return 0
            withdraw(mine["id"])
            holder = claims[0]["by"] if claims else "不明"
        if named:
            raise Refused("#%d は既に着手されています: %s" % (number, holder), 3)
    if arguments.json:
        print("null")
    else:
        print("着手できる項目はありません")
    return 0


def give_back(number, holder):
    """Delete every claim on an item whose holder is gone, and say why."""
    for held in claims_on(number):
        try:
            gh("DELETE", "issues/comments/%d" % held["id"])
        except Refused as failure:
            # Another session giving it back at the same moment deleted it.
            if "404" not in str(failure):
                raise
    gh(
        "POST",
        "issues/%d/comments" % number,
        {"body": "戻しました: 着手から 1 日以上たち、作業ツリーもこの項目のコミットもありません (着手: %s)" % holder},
    )


def move_here(item, claims, as_json):
    """Hold the item under this working copy's name instead of the main copy's.

    Verifies after posting that this working copy's claim is the earliest among
    the contenders before removing the main copy's claim; if another working
    copy won the race, removes our own comment and refuses with exit 3.

    A contender is every claim not under the main copy's name, including one
    already there when `claims` was read: a rival that posted before that read
    but had not yet withdrawn main's claim is still ahead of us (change 380).
    """
    number = item["number"]
    by = who()
    main = claims[0]["by"]
    mine = gh("POST", "issues/%d/comments" % number, {"body": claim_body(by)})
    try:
        after = claims_on(number)
    except Refused:
        withdraw(mine["id"])
        raise
    contenders = [held for held in after if held["by"] != main]
    if not contenders or contenders[0]["id"] != mine["id"]:
        withdraw(mine["id"])
        holder = contenders[0]["by"] if contenders else (after[0]["by"] if after else "不明")
        raise Refused("#%d は既に着手されています: %s" % (number, holder), 3)
    for held in claims:
        withdraw(held["id"])
    item["held_by"], item["held_since"] = by, contenders[0]["since"]
    item["recommended_action"] = action_hint(item)
    print("#%d の着手をこの作業ツリーに移しました" % number, file=sys.stderr if as_json else sys.stdout)
    show_claimed(item, as_json)


def withdraw(comment_id):
    """Remove our own claim; a failure here must not hide the one that led to it."""
    try:
        gh("DELETE", "issues/comments/%d" % comment_id)
    except Refused:
        pass


def cleaned_body(body):
    text = OWNED_LINES.sub("", body or "").strip()
    encoded = text.encode("utf-8", "ignore")
    if len(encoded) > PRINTED_BODY_BYTES:
        text = encoded[:PRINTED_BODY_BYTES].decode("utf-8", "ignore") + "\n… (以下省略)"
    return text


def show_claimed(item, as_json):
    if as_json:
        print(json.dumps(public(item), ensure_ascii=False))
        return
    print(line_of(item))
    if item["url"]:
        print(item["url"])
    body = cleaned_body(item["body"])
    if body:
        print()
        print(body)


def drop_claims(number):
    claims = claims_on(number)
    for held in claims:
        gh("DELETE", "issues/comments/%d" % held["id"])
    return len(claims)


def release(arguments):
    one_item(arguments.number)
    if drop_claims(arguments.number) == 0:
        print("#%d は着手されていません" % arguments.number)
        return 0
    if arguments.reason:
        gh("POST", "issues/%d/comments" % arguments.number, {"body": "戻しました: " + arguments.reason})
    print("#%d を戻しました" % arguments.number)
    return 0


def score(arguments):
    scores = read_scores(arguments)
    passed_urgency = read_optional_urgency(arguments.urgency)
    passed_moscow = read_moscow(arguments.moscow, allow_auto=True, optional=True)
    issue = one_item(arguments.number)
    existing_body = issue.get("body") or ""
    existing_urgency, existing_moscow = priority_meta_of(existing_body)
    urgency = passed_urgency if passed_urgency is not None else existing_urgency
    if passed_moscow == "auto":
        explicit_moscow = None
    elif passed_moscow is not None:
        explicit_moscow = passed_moscow
    else:
        explicit_moscow = existing_moscow
    body = OWNED_LINES.sub("", existing_body).rstrip()
    body = (body + "\n\n" if body else "") + owned_lines(scores, urgency=urgency, explicit_moscow=explicit_moscow)
    issue = gh("PATCH", "issues/%d" % arguments.number, {"body": body})
    print(line_of(item_of(issue)))
    return 0


def decide(arguments):
    moscow = read_moscow(arguments.moscow, allow_auto=True, optional=False)
    issue = one_item(arguments.number)
    existing_body = issue.get("body") or ""
    scores = scores_of(existing_body)
    if scores is None:
        raise Refused("#%d にはスコアがないため判定できません。先に score を実行してください" % arguments.number)
    urgency, _ = priority_meta_of(existing_body)
    explicit_moscow = None if moscow == "auto" else moscow
    body = OWNED_LINES.sub("", existing_body).rstrip()
    body = (body + "\n\n" if body else "") + owned_lines(scores, urgency=urgency, explicit_moscow=explicit_moscow)
    patched = gh("PATCH", "issues/%d" % arguments.number, {"body": body})
    reason = (arguments.reason or "").strip()
    if reason:
        gh("POST", "issues/%d/comments" % arguments.number, {"body": "優先度判定を変更しました (%s): %s" % (moscow.upper(), reason)})
    print(line_of(item_of(patched)))
    return 0


# ---- CJK-safe console rendering --------------------------------------------


def clean_inline(text):
    stripped = ANSI_ESCAPE.sub("", str(text or ""))
    stripped = CONTROL_CHAR.sub(" ", stripped)
    return " ".join(stripped.split())


def clean_segment(text):
    stripped = ANSI_ESCAPE.sub("", str(text or ""))
    stripped = CONTROL_CHAR.sub(" ", stripped)
    return re.sub(r"\s+", " ", stripped)


def wrap_line(text, max_width):
    clean = clean_inline(text)
    if not clean or max_width <= 0:
        return [clean] if clean else [""]
    lines = []
    cur = []
    used = 0
    for ch in clean:
        cw = 0 if (unicodedata.combining(ch) or unicodedata.category(ch) in ("Cc", "Cf", "Mn", "Me")) else (
            2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1
        )
        if cur and used + cw > max_width:
            lines.append("".join(cur).rstrip())
            if ch == " ":
                cur = []
                used = 0
                continue
            cur = [ch]
            used = cw
        else:
            cur.append(ch)
            used += cw
    if cur:
        lines.append("".join(cur).rstrip())
    return lines or [""]


def display_width(text):
    width = 0
    for ch in text:
        if unicodedata.combining(ch) or unicodedata.category(ch) in ("Cc", "Cf", "Mn", "Me"):
            continue
        width += 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1
    return width


def clip(text, max_width):
    if max_width <= 0:
        return ""
    if display_width(text) <= max_width:
        return text
    if max_width == 1:
        return "…"
    out = []
    used = 0
    for ch in text:
        if unicodedata.combining(ch) or unicodedata.category(ch) in ("Cc", "Cf", "Mn", "Me"):
            out.append(ch)
            continue
        cw = 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1
        if used + cw > max_width - 1:
            break
        out.append(ch)
        used += cw
    return "".join(out) + "…"


def pad(text, width):
    clipped = clip(text, width)
    return clipped + (" " * max(0, width - display_width(clipped)))


def colorize(text, code, use_color):
    return "\x1b[%sm%s\x1b[0m" % (code, text) if use_color and code else text


def box_top(title, width):
    label = " " + clip(clean_inline(title), max(0, width - 5)) + " "
    fill = max(0, width - 3 - display_width(label))
    return "┌─" + label + ("─" * fill) + "┐"


def box_mid(width):
    return "├" + ("─" * max(0, width - 2)) + "┤"


def box_bottom(width):
    return "└" + ("─" * max(0, width - 2)) + "┘"


def styled_row(segments, width, use_color):
    inner = max(0, width - 4)
    left = inner
    parts = []
    for text, code in segments:
        if left <= 0:
            break
        piece = clip(clean_segment(text), left)
        left -= display_width(piece)
        parts.append(colorize(piece, code, use_color))
    if left > 0:
        parts.append(" " * left)
    return "│ " + "".join(parts) + " │"


def plain_row(text, width, use_color=False, code=None):
    return styled_row([(clean_inline(text), code)], width, use_color)


def moscow_color(moscow):
    return {"must": "1;31", "should": "1;33", "could": "36", "wont": "2"}.get(moscow, "")


def resolve_width(requested):
    if requested is not None:
        return max(60, min(200, requested))
    columns = shutil.get_terminal_size((100, 30)).columns
    return max(72, min(140, columns))


def first_excerpt(body):
    text = cleaned_body(body)
    for line in text.splitlines():
        clean = clean_inline(line)
        if clean:
            return clean
    return ""


def item_card_segments(item, compact=False):
    num = "#%d" % item["number"]
    kind = KINDS.get(item["kind"], "種類なし")
    if item["score"] is None:
        return [
            (num + " ", "1"),
            ("未評価 ", "33"),
            (kind + "  ", "2"),
            (item["title"], ""),
        ]
    u_str = str(item["urgency"]) if item["urgency"] is not None else "-"
    held_tag = " [着手]" if item["held_by"] else ""
    if compact:
        return [
            (num + " ", "1"),
            ("P%d " % item["priority"], moscow_color(item["moscow"])),
            ("[%s] " % MOSCOW_SHORT[item["moscow"]], moscow_color(item["moscow"])),
            (item["title"], ""),
            (held_tag, "35"),
        ]
    star = "*" if item["moscow_source"] == "explicit" else ""
    meta = "P%d %s  WSJF %.1f  ICE %d (I%d U%s C%d E%d)  %s  " % (
        item["priority"],
        "[%s%s·%s]" % (MOSCOW_SHORT[item["moscow"]], star, QUADRANT_SHORT[item["quadrant"]]),
        item["wsjf"],
        item["score"],
        item["impact"],
        u_str,
        item["confidence"],
        item["ease"],
        kind,
    )
    if item["held_by"]:
        return [
            (num + "  ", "1"),
            (meta, "35"),
            (item["title"], ""),
            ("  着手中: %s %s" % (item["held_by"], ago(item["held_since"])), "35"),
        ]
    return [
        (num + "  ", "1"),
        (meta, moscow_color(item["moscow"])),
        (item["title"], ""),
    ]


def show_item(arguments):
    issue = one_item(arguments.number)
    item = item_of(issue)
    if item["commented"]:
        claims = claims_on(item["number"])
        if claims:
            item["held_by"], item["held_since"] = claims[0]["by"], claims[0]["since"]
    item["recommended_action"] = action_hint(item)
    if arguments.json:
        print(json.dumps(public(item), ensure_ascii=False))
        return 0
    use_color = sys.stdout.isatty() and not os.environ.get("NO_COLOR")
    width = resolve_width(None)
    kind = KINDS.get(item["kind"], "種類なし")
    status = "着手中: %s (%s)" % (item["held_by"], ago(item["held_since"])) if item["held_by"] else "未着手"
    lines = [
        box_top("#%d · %s · %s" % (item["number"], kind, status), width),
        plain_row(item["title"], width, use_color, "1"),
    ]
    if item["url"]:
        lines.append(plain_row(item["url"], width, use_color, "2"))
    lines.append(box_mid(width))
    if item["score"] is None:
        lines.append(plain_row("スコア未評価 — `score %d --impact N --confidence N --ease N` で評価してください" % item["number"], width, use_color, "33"))
    else:
        src = "確定" if item["moscow_source"] == "explicit" else "自動"
        u_disp = str(item["urgency"]) if item["urgency"] is not None else "-(%d)" % item["urgency_effective"]
        lines.append(plain_row("Hybrid Priority: P%d/100 (I35%% + U30%% + C15%% + E20%%)" % item["priority"], width, use_color, moscow_color(item["moscow"])))
        lines.append(plain_row("MoSCoW: %s (%s)" % (MOSCOW_SHORT[item["moscow"]], src), width, use_color, moscow_color(item["moscow"])))
        lines.append(plain_row("2×2 Quadrant: %s" % QUADRANT_LABELS[item["quadrant"]], width))
        lines.append(plain_row("WSJF: %.1f  |  ICE: %d  |  Factors: I%d U%s C%d E%d (Effort %d)" % (item["wsjf"], item["score"], item["impact"], u_disp, item["confidence"], item["ease"], item["effort"]), width))
        lines.append(plain_row("推奨アクション: %s" % item["recommended_action"], width, use_color, "1"))
    body = cleaned_body(item["body"])
    if body:
        lines.append(box_mid(width))
        for raw in body.splitlines():
            clean = clean_inline(raw)
            if not clean:
                lines.append(plain_row("", width))
                continue
            for wrapped in wrap_line(clean, max(1, width - 4)):
                lines.append(plain_row(wrapped, width))
    lines.append(box_mid(width))
    lines.append(
        plain_row(
            "claim %d | decide %d --moscow must|should|could|wont|auto" % (item["number"], item["number"]),
            width,
            use_color,
            "2",
        )
    )
    lines.append(
        plain_row(
            "score %d --impact N --urgency N --confidence N --ease N | done %d --ref <sha>"
            % (item["number"], item["number"]),
            width,
            use_color,
            "2",
        )
    )
    lines.append(box_bottom(width))
    print("\n".join(lines))
    return 0


def board_summary(items):
    moscow_counts = {level: 0 for level in MOSCOW_LEVELS}
    quadrant_counts = {quad: 0 for quad in QUADRANT_LEVELS}
    held = 0
    unscored = 0
    for item in items:
        if item["held_by"]:
            held += 1
        if item["score"] is None:
            unscored += 1
        else:
            moscow_counts[item["moscow"]] += 1
            quadrant_counts[item["quadrant"]] += 1
    return {
        "total": len(items),
        "held": held,
        "unscored": unscored,
        "moscow": moscow_counts,
        "quadrant": quadrant_counts,
    }


def board_lanes(items, view):
    if view == "matrix":
        lanes = [
            {"id": quad, "title": QUADRANT_LABELS[quad], "items": [i for i in items if i["quadrant"] == quad]}
            for quad in QUADRANT_LEVELS
        ]
        unscored = [i for i in items if i["score"] is None]
        if unscored:
            lanes.append({"id": "unscored", "title": "UNSCORED · 未評価", "items": unscored})
        return lanes
    if view == "status":
        ready = [i for i in items if not i["held_by"] and i["score"] is not None and not is_explicit_wont(i)]
        held = [i for i in items if i["held_by"]]
        parked = [i for i in items if not i["held_by"] and (i["score"] is None or is_explicit_wont(i))]
        return [
            {"id": "ready", "title": "READY · 未着手 (優先順)", "items": ready},
            {"id": "held", "title": "IN PROGRESS · 着手中", "items": held},
            {"id": "parked", "title": "PARKED · 保留/未評価", "items": parked},
        ]
    # Default: moscow
    lanes = []
    held = [i for i in items if i["held_by"]]
    if held:
        lanes.append({"id": "held", "title": "IN PROGRESS · 着手中", "items": held})
    for level in ("must", "should", "could"):
        lanes.append({
            "id": level,
            "title": MOSCOW_LABELS[level],
            "items": [i for i in items if not i["held_by"] and i["moscow"] == level],
        })
    wont = [i for i in items if not i["held_by"] and i["moscow"] == "wont"]
    if wont:
        lanes.append({"id": "wont", "title": MOSCOW_LABELS["wont"], "items": wont})
    unscored = [i for i in items if not i["held_by"] and i["score"] is None]
    if unscored:
        lanes.append({"id": "unscored", "title": "UNSCORED · 未評価", "items": unscored})
    return lanes


def recommended_next(items):
    for item in items:
        if item["score"] is not None and not item["held_by"] and not is_explicit_wont(item):
            return item
    return None


def render_lane_box(title, lane_items, width, use_color, compact=False):
    header = "%s (%d)" % (title, len(lane_items))
    lines = [box_top(header, width)]
    if not lane_items:
        lines.append(plain_row("(なし)", width, use_color, "2"))
    else:
        for item in lane_items:
            lines.append(styled_row(item_card_segments(item, compact=compact), width, use_color))
    lines.append(box_bottom(width))
    return lines


def render_side_by_side(left_lines, right_lines, left_w, right_w):
    height = max(len(left_lines), len(right_lines))
    empty_l = "│" + (" " * (left_w - 2)) + "│"
    empty_r = "│" + (" " * (right_w - 2)) + "│"
    left_pad = left_lines[:-1] + [empty_l] * (height - len(left_lines)) + [left_lines[-1]]
    right_pad = right_lines[:-1] + [empty_r] * (height - len(right_lines)) + [right_lines[-1]]
    return [l + "  " + r for l, r in zip(left_pad, right_pad)]


def board(arguments):
    view = arguments.view
    if view not in BOARD_VIEWS:
        raise Refused("view は %s のいずれかです" % ", ".join(BOARD_VIEWS))
    by = check_sort_mode(arguments.by)
    kind = check_kind_filter(arguments.kind)
    items, more = hydrate_items(by=by, kind=kind, unclaimed=arguments.unclaimed)
    summary = board_summary(items)
    rec = recommended_next(items)
    lanes = board_lanes(items, view)

    if arguments.json:
        payload = {
            "view": view,
            "by": by,
            "summary": summary,
            "recommended": public(rec) if rec is not None else None,
            "lanes": [
                {"id": lane["id"], "title": lane["title"], "items": [public(i) for i in lane["items"]]}
                for lane in lanes
            ],
        }
        print(json.dumps(payload, ensure_ascii=False))
        return 0

    width = resolve_width(arguments.width)
    use_color = sys.stdout.isatty() and not arguments.no_color and not os.environ.get("NO_COLOR")

    out = [
        box_top("OPERON BACKLOG DECISION BOARD", width),
        plain_row(
            "View: %s  |  Lens: %s  |  Total %d (着手中 %d / 未評価 %d)"
            % (view, SORT_LABELS[by], summary["total"], summary["held"], summary["unscored"]),
            width,
            use_color,
            "1",
        ),
        plain_row(
            "MUST %d · SHOULD %d · COULD %d · WON'T %d  |  QW %d · MB %d · FI %d · DF %d"
            % (
                summary["moscow"]["must"],
                summary["moscow"]["should"],
                summary["moscow"]["could"],
                summary["moscow"]["wont"],
                summary["quadrant"]["quick_win"],
                summary["quadrant"]["major_bet"],
                summary["quadrant"]["fill_in"],
                summary["quadrant"]["defer"],
            ),
            width,
            use_color,
            "2",
        ),
        box_bottom(width),
    ]

    if not items:
        out.append("")
        out.append(box_top("EMPTY", width))
        out.append(plain_row("backlog は空です", width))
        out.append(box_bottom(width))
    else:
        if rec is not None:
            out.append("")
            out.append(box_top("▶ 次の推奨 (Recommended Next)", width))
            out.append(styled_row(item_card_segments(rec), width, use_color))
            excerpt = first_excerpt(rec["body"])
            if excerpt:
                out.append(plain_row(excerpt, width, use_color, "2"))
            out.append(
                plain_row(
                    "次の一手: %s  |  python3 scripts/backlog.py claim %d  |  show %d"
                    % (rec["recommended_action"], rec["number"], rec["number"]),
                    width,
                    use_color,
                    "32",
                )
            )
            out.append(box_bottom(width))

        if view == "matrix" and width >= 100:
            col_w = (width - 2) // 2
            lane_map = {lane["id"]: lane for lane in lanes}
            qw_box = render_lane_box(lane_map["quick_win"]["title"], lane_map["quick_win"]["items"], col_w, use_color, compact=True)
            mb_box = render_lane_box(lane_map["major_bet"]["title"], lane_map["major_bet"]["items"], col_w, use_color, compact=True)
            fi_box = render_lane_box(lane_map["fill_in"]["title"], lane_map["fill_in"]["items"], col_w, use_color, compact=True)
            df_box = render_lane_box(lane_map["defer"]["title"], lane_map["defer"]["items"], col_w, use_color, compact=True)
            out.append("")
            out.extend(render_side_by_side(qw_box, mb_box, col_w, col_w))
            out.append("")
            out.extend(render_side_by_side(fi_box, df_box, col_w, col_w))
            if "unscored" in lane_map:
                out.append("")
                out.extend(render_lane_box(lane_map["unscored"]["title"], lane_map["unscored"]["items"], width, use_color))
        else:
            for lane in lanes:
                out.append("")
                out.extend(render_lane_box(lane["title"], lane["items"], width, use_color, compact=(view == "matrix")))

    out.append("")
    out.append(plain_row("show <N>  |  claim [N]  |  decide <N> --moscow ...  |  board --view matrix|status --by wsjf|ice", width, use_color, "2"))
    if more:
        out.append("%d 件を超える項目は読んでいません" % (PAGE * PAGES))
    print("\n".join(out))
    return 0


def done(arguments):
    one_item(arguments.number)
    drop_claims(arguments.number)
    gh("POST", "issues/%d/comments" % arguments.number, {"body": "完了: " + (arguments.ref or "参照なし")})
    gh("PATCH", "issues/%d" % arguments.number, {"state": "closed", "state_reason": "completed"})
    print("#%d を閉じました" % arguments.number)
    return 0


def main():
    global timeout_seconds
    parser = argparse.ArgumentParser(description="The backlog, kept as GitHub issues.")
    parser.add_argument("--timeout", type=int, default=TIMEOUT_SECONDS, help="seconds to wait for each gh call")
    commands = parser.add_subparsers(dest="command", required=True)

    def with_scores(sub):
        for name in SCORES:
            sub.add_argument("--" + name, help="1 to 10")
        sub.add_argument("--urgency", help="1 to 10 (cost of delay / time sensitivity)")

    sub = commands.add_parser("add", help="file one item")
    sub.add_argument("--title")
    sub.add_argument("--kind", help=" | ".join(KINDS))
    sub.add_argument("--body")
    sub.add_argument("--source", help="where it was found, for example the change's name")
    sub.add_argument("--moscow", help=" | ".join(MOSCOW_LEVELS))
    with_scores(sub)
    sub.set_defaults(run=add)

    sub = commands.add_parser("list", help="open items ordered by priority lens")
    sub.add_argument("--by", default="hybrid", help=" | ".join(SORT_MODES))
    sub.add_argument("--moscow", help=" | ".join(MOSCOW_LEVELS))
    sub.add_argument("--kind", help=" | ".join(KINDS))
    sub.add_argument("--unclaimed", action="store_true")
    sub.add_argument("--json", action="store_true")
    sub.set_defaults(run=list_items)

    sub = commands.add_parser("board", help="console decision board")
    sub.add_argument("--view", default="moscow", help=" | ".join(BOARD_VIEWS))
    sub.add_argument("--by", default="hybrid", help=" | ".join(SORT_MODES))
    sub.add_argument("--kind", help=" | ".join(KINDS))
    sub.add_argument("--unclaimed", action="store_true")
    sub.add_argument("--width", type=int)
    sub.add_argument("--no-color", action="store_true")
    sub.add_argument("--json", action="store_true")
    sub.set_defaults(run=board)

    sub = commands.add_parser("show", help="show one item decision card")
    sub.add_argument("number", type=int)
    sub.add_argument("--json", action="store_true")
    sub.set_defaults(run=show_item)

    sub = commands.add_parser("decide", help="set or clear explicit MoSCoW decision")
    sub.add_argument("number", type=int)
    sub.add_argument("--moscow", required=True, help=" | ".join((*MOSCOW_LEVELS, "auto")))
    sub.add_argument("--reason")
    sub.set_defaults(run=decide)

    sub = commands.add_parser("claim", help="take the best item nobody holds, or the one named")
    sub.add_argument("number", nargs="?", type=int)
    sub.add_argument("--by", default="hybrid", help=" | ".join(SORT_MODES))
    sub.add_argument("--json", action="store_true")
    sub.set_defaults(run=claim)

    sub = commands.add_parser("release", help="give a held item back")
    sub.add_argument("number", type=int)
    sub.add_argument("--reason")
    sub.set_defaults(run=release)

    sub = commands.add_parser("score", help="replace an item's scores")
    sub.add_argument("number", type=int)
    sub.add_argument("--moscow", help=" | ".join((*MOSCOW_LEVELS, "auto")))
    with_scores(sub)
    sub.set_defaults(run=score)

    sub = commands.add_parser("done", help="close a finished item")
    sub.add_argument("number", type=int)
    sub.add_argument("--ref", help="the commit or change that finished it")
    sub.set_defaults(run=done)

    arguments = parser.parse_args()
    timeout_seconds = arguments.timeout
    try:
        return arguments.run(arguments)
    except Refused as refusal:
        print(str(refusal), file=sys.stderr)
        return refusal.code


if __name__ == "__main__":
    sys.exit(main())
