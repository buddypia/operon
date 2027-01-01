#!/usr/bin/env python3
"""Mutation sweep for change 456: reverting previewUrls or workersDev guards must fail."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800
TESTS = ["relay_456_disables_preview_urls_and_closes_workers_dev_for_custom_domains"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

CONFIG = ROOT / "relay" / "cloudflare.config.ts"
MUTATIONS = {
    "re-enable-preview-urls": (CONFIG, "previewUrls: false", "previewUrls: true"),
    "re-enable-workers-dev-with-custom-domain": (
        CONFIG,
        "workersDev: false",
        "workersDev: true",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
