#!/usr/bin/env python3
"""Start again the CI runs that failed because GitHub had no runner. Change 400.

    python3 scripts/rerun-unstarted.py             every such run of the last day
    python3 scripts/rerun-unstarted.py --run <id>  that run, for scripts/wait-ci.sh

On a day when GitHub is short of macOS runners a job waits about fifteen minutes
for one, is dropped, and turns its run red with not one line of ours executed.
All twelve red runs of main looked at for this change had ended that way, and a
rerun of the last one passed. Nobody pressed it, so main stayed red.

A run is started again only when all of this holds:

- it ended as `failure`, and every job that did not pass never had a runner. A
  job that ran and failed is evidence, and it is never run again from here;
- its commit is still the tip of its branch. ci.yml keeps one run per branch, so
  an older one started again would cancel the run in flight;
- it has been tried fewer than ATTEMPTS times.

Only the jobs without a runner, and those that waited for them, run again.
.github/workflows/rerun-unstarted.yml calls it when a run ends and every two
hours. It reads the API and runs nothing the judged run brought.

Exit 0 done; with --run, 0 only when that run is running again, and 1 when it is
not to be. 2 GitHub could not be asked.
"""

import datetime
import json
import subprocess
import sys
import time
from urllib.parse import quote

ATTEMPTS = 20
HOURS = 24
PASSED = ("success", "skipped", "neutral")
REPOSITORY = "repos/{owner}/{repo}"  # gh fills it in, from GH_REPO or the remote.


class Unasked(Exception):
    pass


def api(path, *options):
    child = subprocess.run(["gh", "api", path, *options], stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if child.returncode:
        raise Unasked(child.stderr.decode("utf-8", "replace").strip() or "gh api %s" % path)
    return json.loads(child.stdout or b"{}")


def never_started(job):
    return not job.get("runner_id") and not job.get("steps")


def why_not(run):
    """Why this run is left as it is, or None when it is to be started again."""
    if run["conclusion"] != "failure":
        return "%s で終わっています" % run["conclusion"]
    jobs = api("%s/actions/runs/%d/jobs?per_page=100" % (REPOSITORY, run["id"]))["jobs"]
    unfinished = [job for job in jobs if job["conclusion"] not in PASSED]
    ran = [job["name"] for job in unfinished if not never_started(job)]
    if ran or not unfinished:
        return "実行されて失敗したジョブがあります: " + (", ".join(ran) or "(不明)")
    if run["run_attempt"] >= ATTEMPTS:
        return "ランナーが %d 回割り当てられませんでした。時間をおいて gh run rerun %d --failed" % (ATTEMPTS, run["id"])
    home = (run.get("head_repository") or {}).get("full_name")
    if not home or not run.get("head_branch"):
        return "元のブランチがもうありません"
    # A list, because the branch may be gone; `heads/x` also matches `heads/x-y`.
    refs = api("repos/%s/git/matching-refs/heads/%s" % (home, quote(run["head_branch"])))
    tips = [ref["object"]["sha"] for ref in refs if ref["ref"] == "refs/heads/" + run["head_branch"]]
    if tips != [run["head_sha"]]:
        return "ブランチの先端ではなくなっています"
    return None


def start_again(run):
    path = "%s/actions/runs/%d" % (REPOSITORY, run["id"])
    try:
        api(path + "/rerun-failed-jobs", "-X", "POST")
    except Unasked:
        # Another caller may have been first: then it is running, which is enough.
        if api(path)["run_attempt"] == run["run_attempt"]:
            raise
    # The run reads as failed for some seconds more, and a watch would believe it.
    for _ in range(15):
        if api(path)["run_attempt"] > run["run_attempt"]:
            break
        time.sleep(2)
    print("%s (run %d, %s) を再実行しました: ランナーが割り当てられないまま終わっていました (%d 回目)" % (
        run["name"], run["id"], run["head_branch"], run["run_attempt"]))


def main(arguments):
    if len(arguments) == 2 and arguments[0] == "--run" and arguments[1].isdigit():
        run = api("%s/actions/runs/%s" % (REPOSITORY, arguments[1]))
        if run["status"] != "completed":
            print("run %d はもう動いています" % run["id"])
            return 0
        reason = why_not(run)
        if reason:
            print(reason)
            return 1
        start_again(run)
        return 0
    if arguments:
        print(__doc__.split("\n\n")[1], file=sys.stderr)
        return 2
    since = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(hours=HOURS)
    runs = api("%s/actions/runs?status=failure&per_page=100&created=%s" % (
        REPOSITORY, quote(">=" + since.strftime("%Y-%m-%dT%H:%M:%SZ"))))["workflow_runs"]
    status = 0
    for run in runs:
        # One run that cannot be asked about does not keep the others waiting.
        try:
            reason = why_not(run)
            if reason:
                print("%s (run %d, %s): %s" % (run["name"], run["id"], run["head_branch"], reason))
            else:
                start_again(run)
        except Unasked as error:
            print("run %d: %s" % (run["id"], error), file=sys.stderr)
            status = 2
    return status


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except Unasked as error:
        print("GitHub に聞けませんでした: %s" % error, file=sys.stderr)
        sys.exit(2)
# operon: end of scripts/rerun-unstarted.py
