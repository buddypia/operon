#!/usr/bin/env python3
"""The mutation sweep for change 326: a session that crashes again inside its
pause is retried when the pause ends, the pause doubles from 15 to 240 seconds,
the sixth crash of a streak stops with a banner, a session the person handled
drops its retry, and a stable run starts a new streak. Each mutation takes one
of those away and an `auto_restore_326` test must refuse to pass.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = ["auto_restore_326", "status_291_auto_restore_cooldown"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

RELAUNCH = ROOT / "src/app/relaunch.rs"
APP = ROOT / "src/app.rs"
CONFIG = ROOT / "src/config.rs"

MUTATIONS = {
    # Requirement 1.
    "a crash inside the pause is dropped, as before": (
        APP,
        "                self.schedule_auto_restore(id, &name, poll_now);",
        "                let _ = (&name, poll_now);",
    ),
    "a scheduled retry never runs": (
        RELAUNCH,
        "        self.restore_forced_sessions(restore.clone(), now, &mut persistent_notice);",
        "        let _ = &mut persistent_notice;",
    ),
    "a scheduled retry runs before its time": (
        RELAUNCH,
        ".filter(|(_, at)| **at <= now)",
        ".filter(|(_, at)| **at <= now + AUTO_RESTORE_COOLDOWN)",
    ),
    # Requirement 2.
    "the pause does not grow": (
        RELAUNCH,
        "AUTO_RESTORE_COOLDOWN.saturating_mul(1 << streak.saturating_sub(1).min(16))",
        "AUTO_RESTORE_COOLDOWN",
    ),
    "one retry fewer than the person chose": (
        CONFIG,
        "pub(crate) const AUTO_RESTORE_MAX_RETRIES: u32 = 5;",
        "pub(crate) const AUTO_RESTORE_MAX_RETRIES: u32 = 4;",
    ),
    "retries never stop": (
        RELAUNCH,
        "        if streak > AUTO_RESTORE_MAX_RETRIES {\n            self.scheduled_auto_restore.remove(&session_id);",
        "        if false {\n            self.scheduled_auto_restore.remove(&session_id);",
    ),
    # The claim the banner makes: it names the session and stays.
    "the give-up banner is a toast that leaves": (
        RELAUNCH,
        "            self.brief_notice = None;\n            self.notice = Some(tf!(\n                \"{name} は",
        "            self.brief_notice = Some((String::new(), Instant::now()));\n            self.notice = Some(tf!(\n                \"{name} は",
    ),
    "the give-up banner does not say how to bring it back": (
        RELAUNCH,
        "自動での復元を止めました。「再試行」か「再開」を押すと再開できます。\",\n                name = name",
        "自動での復元を止めました。\",\n                name = name",
    ),
    # Requirement 3.
    "a pending cancellation is restored anyway": (
        RELAUNCH,
        "            if self.cancellation_pending(id) || self.setup_sessions.contains(&id) {",
        "            if self.setup_sessions.contains(&id) {",
    ),
    "a stopped session is restored anyway": (
        RELAUNCH,
        "                    && matches!(session.status, SessionStatus::Lost | SessionStatus::Failed)\n                    && self.can_auto_recover_session(session)",
        "                    && self.can_auto_recover_session(session)",
    ),
    "a manual start leaves the retry scheduled": (
        RELAUNCH,
        "        self.auto_restore_streak.remove(&session_id);\n        self.scheduled_auto_restore.remove(&session_id);\n    }",
        "        self.auto_restore_streak.remove(&session_id);\n    }",
    ),
    # Finding 1.
    "a launch under way loses the retry": (
        RELAUNCH,
        "            if self.session_launch_running(id) {\n                continue;\n            }\n            self.scheduled_auto_restore.remove(&id);",
        "            self.scheduled_auto_restore.remove(&id);\n            if self.session_launch_running(id) {\n                continue;\n            }",
    ),
    "a refused retry is left down in silence": (
        RELAUNCH,
        "            if still_down && self.last_auto_restore.get(&id) != Some(&now) {",
        "            if false && still_down && self.last_auto_restore.get(&id) != Some(&now) {",
    ),
    # Requirement 4.
    "a stable run keeps its streak": (
        RELAUNCH,
        "            Some(last) if now.saturating_duration_since(*last) < AUTO_RESTORE_STABLE => self",
        "            Some(_) => self",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
