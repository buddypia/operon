#!/usr/bin/env python3
"""Mutation sweep for change 389. Runner and rules: scripts/mutation_sweep.py."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 1800

TESTS = ["relay_389_npm_run_dev_has_the_dev_server_cf_needs"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

PLUGIN = '    "@cloudflare/vite-plugin": "^2.2.3",\n'

MUTATIONS = {
    "the-relay-declares-no-dev-server": (ROOT / "relay/package.json", PLUGIN, ""),
    "the-relay-declares-two-dev-servers": (
        ROOT / "relay/package.json",
        PLUGIN,
        PLUGIN + '    "wrangler": "latest",\n',
    ),
    "the-lockfile-is-behind": (
        ROOT / "relay/package-lock.json",
        '        "@cloudflare/vite-plugin": "^2.2.3",\n',
        "",
    ),
    "vite-runs-without-the-worker": (
        ROOT / "relay/vite.config.ts",
        "plugins: [cloudflare()]",
        "plugins: []",
    ),
    "the-readme-does-not-say-how": (
        ROOT / "relay/README.md",
        "npm run dev         # Local dev server",
        "npm run dev         # Deploys the relay",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
