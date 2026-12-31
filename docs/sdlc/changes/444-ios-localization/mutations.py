#!/usr/bin/env python3
"""Mutation sweep for change 444 (iOS ja/en/ko String Catalogs)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "ios_175_string_catalogs_are_valid_and_aligned_with_mac_terminology",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

APP_CATALOG = ROOT / "ios/OperonRemoteApp/Localizable.xcstrings"
KIT_CATALOG = ROOT / "ios/OperonRemoteKit/Sources/OperonRemoteKit/Resources/Localizable.xcstrings"

MUTATIONS = {
    "app-catalog-diverges-from-mac-en": (
        APP_CATALOG,
        '        "en" : { "stringUnit" : { "state" : "translated", "value" : "Needs you" } },',
        '        "en" : { "stringUnit" : { "state" : "translated", "value" : "Attention" } },',
        TESTS[0],
    ),
    "app-catalog-diff-term-drifts": (
        APP_CATALOG,
        '        "en" : { "stringUnit" : { "state" : "translated", "value" : "Diff" } },',
        '        "en" : { "stringUnit" : { "state" : "translated", "value" : "Changes" } },',
        TESTS[0],
    ),
    "kit-catalog-diverges-from-mac-ko": (
        KIT_CATALOG,
        '        "ko" : { "stringUnit" : { "state" : "translated", "value" : "읽기 전용" } }',
        '        "ko" : { "stringUnit" : { "state" : "translated", "value" : "조회 전용" } }',
        TESTS[0],
    ),
    "app-catalog-source-language-changes": (
        APP_CATALOG,
        '"sourceLanguage" : "ja",',
        '"sourceLanguage" : "en",',
        TESTS[0],
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
