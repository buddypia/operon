#!/usr/bin/env python3
"""Check the Mac usage export, snapshot budget, refresh permission, and iOS formatting."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
KIT = ROOT / "ios/OperonRemoteKit"
FORMAT = KIT / "Sources/OperonRemoteKit/AccountUsageFormatting.swift"
RUN_SECONDS = 1800
USAGE = "remote_421_account_usage_reaches_phone_with_plan_and_tokens"
BUDGET = "remote_421_account_usage_cannot_crowd_out_sessions"
REFRESH = "remote_421_refresh_usage_allowed_in_read_only"
CHECKS = [
    [
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "--",
        USAGE,
        BUDGET,
        REFRESH,
    ],
    ["swift", "test", "--package-path", str(KIT), "--filter", "AccountUsageTests"],
]

MUTATIONS = {
    "leak-statusline-path-instead-of-hint": (
        ROOT / "src/app/account_usage.rs",
        'Some("statusline_user_owned".to_owned())',
        'Some("/Users/me/.claude/custom-statusline.sh".to_owned())',
        USAGE,
    ),
    "drop-budget-guard-for-account-usage": (
        ROOT / "src/remote/bridge.rs",
        "            if reserve_bytes(&mut room, size) {\n                account_usage.push(entry.clone());",
        "            if reserve_bytes(&mut room, size) || !layout.account_usage.is_empty() {\n                account_usage.push(entry.clone());",
        BUDGET,
    ),
    "deny-refresh-usage-in-read-only": (
        ROOT / "src/remote/protocol.rs",
        "        | RemoteCommand::RefreshUsage { .. }\n        | RemoteCommand::Ping { .. } => Ok(()),\n        RemoteCommand::SendPrompt { .. } | RemoteCommand::SendApproval { .. } => {",
        "        | RemoteCommand::Ping { .. } => Ok(()),\n        RemoteCommand::SendPrompt { .. } | RemoteCommand::SendApproval { .. } | RemoteCommand::RefreshUsage { .. } => {",
        REFRESH,
    ),
    "skip-usage-refresh-on-command": (
        ROOT / "src/remote/ui.rs",
        "                self.trigger_usage_refresh();",
        "                let _ = self.last_plan_poll;",
        REFRESH,
    ),
    "treat-expired-window-as-still-used": (
        FORMAT,
        "        if let resetsAt, resetsAt <= nowEpoch {\n            return 0.0\n        }",
        "        if let resetsAt, resetsAt <= nowEpoch {\n            return Double(usedTenths) / 10.0\n        }",
    ),
    "wrong-expired-reset-wording": (
        FORMAT,
        'return "リセット済み（次回応答で更新）"',
        'return "まもなく"',
    ),
    "drop-thousand-separator-in-usd": (
        FORMAT,
        "if intPart.count > 3 {",
        "if intPart.count > 12 {",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
