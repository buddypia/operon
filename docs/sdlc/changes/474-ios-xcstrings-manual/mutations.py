#!/usr/bin/env python3
"""Mutation sweep for change 474 (manual iOS String Catalogs & disabled Xcode extraction)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "ios_474_string_catalogs_are_manual_and_extraction_is_disabled",
    "ios_175_string_catalogs_are_valid_and_aligned_with_mac_terminology",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

PROJECT_YML = ROOT / "ios/project.yml"
PBXPROJ = ROOT / "ios/OperonRemote.xcodeproj/project.pbxproj"
APP_CATALOG = ROOT / "ios/OperonRemoteApp/Localizable.xcstrings"
INFO_CATALOG = ROOT / "ios/OperonRemoteApp/InfoPlist.xcstrings"
KIT_CATALOG = ROOT / "ios/OperonRemoteKit/Sources/OperonRemoteKit/Resources/Localizable.xcstrings"

MUTATIONS = {
    "project-yml-enables-swift-loc-strings": (
        PROJECT_YML,
        "SWIFT_EMIT_LOC_STRINGS: NO",
        "SWIFT_EMIT_LOC_STRINGS: YES",
        TESTS[0],
    ),
    "project-yml-enables-swiftui-text-extraction": (
        PROJECT_YML,
        "LOCALIZED_STRING_SWIFTUI_SUPPORT: NO",
        "LOCALIZED_STRING_SWIFTUI_SUPPORT: YES",
        TESTS[0],
    ),
    "pbxproj-enables-swiftui-text-extraction": (
        PBXPROJ,
        "LOCALIZED_STRING_SWIFTUI_SUPPORT = NO;",
        "LOCALIZED_STRING_SWIFTUI_SUPPORT = YES;",
        TESTS[0],
    ),
    "app-catalog-entry-turns-stale": (
        APP_CATALOG,
        '    "—" : {\n      "extractionState" : "manual",',
        '    "—" : {\n      "extractionState" : "stale",',
        TESTS[0],
    ),
    "infoplist-bundle-display-name-loses-should-translate": (
        INFO_CATALOG,
        '    "CFBundleDisplayName" : {\n      "comment" : "Bundle display name",\n      "extractionState" : "manual",\n      "localizations" : {\n        "ja" : {\n          "stringUnit" : {\n            "state" : "new",\n            "value" : "Operon Remote"\n          }\n        }\n      },\n      "shouldTranslate" : false\n    },',
        '    "CFBundleDisplayName" : {\n      "comment" : "Bundle display name",\n      "extractionState" : "manual",\n      "localizations" : {\n        "ja" : {\n          "stringUnit" : {\n            "state" : "new",\n            "value" : "Operon Remote"\n          }\n        }\n      },\n      "shouldTranslate" : true\n    },',
        TESTS[0],
    ),
    "kit-catalog-reintroduces-unused-dead-key": (
        KIT_CATALOG,
        '    "%lld 分" : {',
        '    "__unused_dead_key__" : {\n      "extractionState" : "manual",\n      "localizations" : {\n        "en" : {\n          "stringUnit" : {\n            "state" : "translated",\n            "value" : "Unused"\n          }\n        },\n        "ja" : {\n          "stringUnit" : {\n            "state" : "translated",\n            "value" : "未使用"\n          }\n        },\n        "ko" : {\n          "stringUnit" : {\n            "state" : "translated",\n            "value" : "미사용"\n          }\n        }\n      }\n    },\n    "%lld 分" : {',
        TESTS[0],
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
