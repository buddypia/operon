#!/usr/bin/env python3
"""Mutation sweep for change 426: Gemini quota stability."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    "plan_usage_antigravity_statusline_ignores_ticking_reset_in_seconds",
]
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        *TESTS,
    ]
]

MUTATIONS = {
    "prefer-relative-reset-in-seconds": (
        ROOT / "src/tmux/hooks.rs",
        """        let resets_at = bucket
            .get("reset_time")
            .and_then(parse_reset_timestamp)
            .or_else(|| {
                bucket
                    .get("reset_in_seconds")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|secs| *secs > 0)
                    .map(|secs| current.saturating_add(secs))
            });""",
        """        let resets_at = bucket
            .get("reset_in_seconds")
            .and_then(serde_json::Value::as_u64)
            .filter(|secs| *secs > 0)
            .map(|secs| current.saturating_add(secs))
            .or_else(|| bucket.get("reset_time").and_then(parse_reset_timestamp));""",
        "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    ),
    "keep-ticking-reset-in-seconds-in-q-sig": (
        ROOT / "src/tmux/hooks.rs",
        """        q_tmp=${{q_sec%%\\}}\\}}*}}
        while :; do
          case "$q_tmp" in
            *'"reset_in_seconds":'*)
              q_sig="${{q_sig}}${{q_tmp%%\\"reset_in_seconds\\":*}}"
              q_rest=${{q_tmp#*\\"reset_in_seconds\\":}}
              q_rest=${{q_rest# }}
              q_num=${{q_rest%%[!0-9]*}}
              q_tmp=${{q_rest#"$q_num"}}
              ;;
            *)
              q_sig="${{q_sig}}${{q_tmp}}"
              break
              ;;
          esac
        done""",
        """        q_sig=${{q_sec%%\\}}\\}}*}}""",
        "plan_usage_antigravity_statusline_ignores_ticking_reset_in_seconds",
    ),
    "disable-stale-snapshot-rejection": (
        ROOT / "src/app/account_usage.rs",
        """    match five_cmp {
        Some(WindowFreshness::Older) => true,
        Some(WindowFreshness::Newer) => false,
        Some(WindowFreshness::Same) | None => seven_cmp == Some(WindowFreshness::Older),
    }""",
        """    let _ = (five_cmp, seven_cmp);
    false""",
        "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    ),
    "disable-record-statusline-early-return": (
        ROOT / "src/app/account_usage.rs",
        """        if self
            .account_limits
            .get(&owner)
            .is_some_and(|(prev, _)| is_older_rate_limits_snapshot(prev, &limits, current))
        {
            return;
        }""",
        """        let _ = self.account_limits.get(&owner);""",
        "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    ),
    "drop-unexpired-resets-at-on-partial-window": (
        ROOT / "src/app/account_usage.rs",
        """            Some(mut win) => {
                if win.resets_at.is_none() {
                    if let Some(at) = prev.and_then(|w| w.resets_at).filter(|at| *at > current) {
                        win.resets_at = Some(at);
                    }
                }
                Some(win)
            }""",
        """            Some(win) => {
                let _ = prev;
                Some(win)
            }""",
        "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    ),
    "keep-orphaned-legacy-bucket": (
        ROOT / "src/app/account_usage.rs",
        """            let replaced_orphan = bucket.window.resets_at.is_none()
                && buckets
                    .iter()
                    .any(|b| b.pool == bucket.pool && b.label == bucket.label);""",
        """            let replaced_orphan = false;""",
        "plan_usage_antigravity_prefers_reset_time_and_ignores_stale_session_snapshots",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
