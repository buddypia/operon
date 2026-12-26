#!/usr/bin/env python3
"""Lets go of an iPhone app that has ended and was never let go. Change 395.

    python3 scripts/ios-clear-stuck.py                 every connected iPhone
    python3 scripts/ios-clear-stuck.py --device UDID   that one
    python3 scripts/ios-clear-stuck.py --notify        and say so on screen if it stays

The Run action of ios/OperonRemote.xcodeproj runs this before each launch and
after each run ends (ios/project.yml), so nobody has to remember it.

What it is for (2026-12-24): two Runs started half a second apart and took the
same process. The second was refused, "tried to attach to process already being
debugged"; the app ended, and the first Run's debugserver kept hold of what was
left. iOS does not start an app whose last process has not gone, so for an hour
every launch was a black screen without a log line.

An ended process that is still held is listed with a number and no executable.
The debugserver holding it was started after it, so it is the next one by
number. That one is killed, and nothing else ever is. It is left alone when:

    the app still has its executable    it runs, or stands at a breakpoint
    it is gone two seconds later        it was only on its way out
    another app was started in between  the debugserver may be that app's

Exit 0 nothing is stuck any more, 1 something still is or the iPhone could not
be asked, 2 usage.
"""

import argparse
import json
import os
import subprocess
import sys
import time

SETTLE_SECONDS = 2
GONE_SECONDS = 10
ANSWER_SECONDS = 10

APPS = "/private/var/containers/Bundle/Application/"
DEBUGSERVER = "/debugserver"


class NoAnswer(Exception):
    """devicectl did not say."""


def devicectl(*arguments):
    command = ["xcrun", "devicectl", *arguments, "--quiet", "--timeout", str(ANSWER_SECONDS)]
    try:
        # devicectl keeps its own time; this is for one that does not.
        done = subprocess.run(command, capture_output=True, text=True, timeout=ANSWER_SECONDS * 2)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise NoAnswer(str(error)) from error
    if done.returncode != 0:
        raise NoAnswer(done.stderr.strip() or f"devicectl exited {done.returncode}")
    return done.stdout


def ask(*arguments):
    answer = devicectl(*arguments, "--json-output", "-")
    try:
        return json.loads(answer)["result"]
    except (ValueError, KeyError) as error:
        raise NoAnswer(f"devicectl の答えを読めません: {error!r}") from error


def connected_iphones():
    return [
        device["hardwareProperties"]["udid"]
        for device in ask("list", "devices")["devices"]
        if device.get("hardwareProperties", {}).get("reality") == "physical"
        and device["hardwareProperties"].get("platform") == "iOS"
        and device.get("connectionProperties", {}).get("tunnelState") == "connected"
    ]


def held(device):
    """{ended process: the debugserver holding it, or None when it is not certain}"""
    listed = ask("device", "info", "processes", "--device", device)["runningProcesses"]
    found, ended = {}, None
    for process in sorted(listed, key=lambda process: process["processIdentifier"]):
        number, executable = process["processIdentifier"], process.get("executable")
        if not executable:
            ended = number
            found[ended] = None
        elif executable.endswith(DEBUGSERVER):
            if ended is not None:
                found[ended] = number
            ended = None
        elif APPS in executable:
            ended = None
    return found


def clear(device):
    """What is still stuck on `device` once everything certain was let go."""
    before = held(device)
    if not before:
        return {}
    time.sleep(SETTLE_SECONDS)
    now = held(device)
    stuck = {ended: holder for ended, holder in now.items() if ended in before}
    for ended, holder in stuck.items():
        if holder is None or before[ended] != holder:
            continue
        say(f"{device}: 終了したまま残った {ended} をつかんでいる debugserver {holder} を止めます")
        try:
            devicectl(
                "device", "process", "terminate", "--device", device, "--pid", str(holder), "--kill"
            )
        except NoAnswer as error:
            # Two Runs may both be here, and the other one was first. Whether
            # the process went is what counts, and that is asked next.
            say(f"{device}: {error}")
    deadline = time.monotonic() + GONE_SECONDS
    while stuck and time.monotonic() < deadline:
        now = held(device)
        stuck = {ended: holder for ended, holder in stuck.items() if ended in now}
        if not stuck:
            say(f"{device}: 片付きました")
        elif all(holder is None for holder in stuck.values()):
            break
        else:
            time.sleep(1)
    return stuck


def say(line):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), line, flush=True)


def notify(line):
    script = "on run argv\ndisplay notification (item 1 of argv) with title \"Operon Remote\"\nend run"
    subprocess.run(["osascript", "-e", script, line], capture_output=True, timeout=10, check=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--device", help="UDID。省くと、Xcode の実行先か、つながっている iPhone すべて")
    parser.add_argument("--notify", action="store_true", help="片付かなければ画面に通知する")
    options = parser.parse_args()

    # Xcode names the platform and the run destination in a scheme's scripts.
    if options.device is None and os.environ.get("PLATFORM_NAME", "iphoneos") != "iphoneos":
        return 0
    try:
        device = options.device or os.environ.get("TARGET_DEVICE_IDENTIFIER")
        stuck = [
            (device, ended)
            for device in ([device] if device else connected_iphones())
            for ended in clear(device)
        ]
    except NoAnswer as error:
        say(f"iPhone に確認できませんでした: {error}")
        return 1
    if stuck:
        for device, ended in stuck:
            say(f"{device}: {ended} が残っています。iPhone を再起動してください")
        if options.notify:
            notify("前回のアプリが終了しきれず、起動できません。iPhone を再起動してください。")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
