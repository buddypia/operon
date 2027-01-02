#!/usr/bin/env python3
"""Mutation sweep for change 469: visual UI element/region selection & agent editing."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

PARSE = "visual_469_browser_inspector_parses_react18_react19_and_region_payloads"
BROWSER_UI = "visual_469_browser_ui_selection_queue_and_agent_dispatch"
WEBVIEW = "visual_469_webview_visual_message_queue_and_snapshot_bounds"
FLUTTER = "visual_469_flutter_vm_discovery_and_jsonrpc_parsers"
IOS = "visual_469_ios_simctl_idb_and_ax_parsers"
INSPECTOR_UI = "visual_469_visual_inspector_tab_canvas_hit_test_region_crop_and_dispatch"
DEEP = "visual_469_challenger_deep_xml_tree_safety"
CROP = "visual_469_challenger_crop_bounds_validation"
INJECT = "visual_469_challenger_prompt_injection_newline_sanitization"

TESTS = [PARSE, BROWSER_UI, WEBVIEW, FLUTTER, IOS, INSPECTOR_UI, DEEP, CROP, INJECT]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

BROWSER_INSP = ROOT / "src/viewer/browser_inspector.rs"
VISUAL_INSP = ROOT / "src/viewer/visual_inspector.rs"
BROWSER_APP = ROOT / "src/app/browser.rs"
VISUAL_APP = ROOT / "src/app/visual_inspector.rs"
SYS = ROOT / "src/sys.rs"

MUTATIONS = {
    "prompt-injection-newlines-are-not-stripped": (
        BROWSER_INSP,
        "fn sanitize_untrusted_line(text: &str) -> String {",
        "fn sanitize_untrusted_line(text: &str) -> String {\n    return text.to_owned();",
        INJECT,
    ),
    "non-loopback-flutter-vm-uri-is-accepted": (
        VISUAL_INSP,
        "fn is_strict_loopback_host(host: &str) -> bool {\n    let lower = host.to_ascii_lowercase();",
        "fn is_strict_loopback_host(host: &str) -> bool {\n    if !host.is_empty() {\n        return true;\n    }\n    let lower = host.to_ascii_lowercase();",
        FLUTTER,
    ),
    "deep-android-xml-tree-skips-depth-limit": (
        VISUAL_INSP,
        "const MAX_UI_TREE_DEPTH: usize = 48;\nconst MAX_UI_TREE_NODES: usize = 2048;",
        "const MAX_UI_TREE_DEPTH: usize = 8192;\nconst MAX_UI_TREE_NODES: usize = 100_000;",
        DEEP,
    ),
    "out-of-bounds-crop-writes-1x1-png": (
        VISUAL_INSP,
        """    if !rx1.is_finite() || !ry1.is_finite() || rx1 <= 0.0 || ry1 <= 0.0 || rx0 >= 1.0 || ry0 >= 1.0
    {
        return Err(tr("トリミング範囲が空です。").to_owned());
    }
    let ix0 = rx0.clamp(0.0, 1.0);
    let iy0 = ry0.clamp(0.0, 1.0);
    let ix1 = rx1.clamp(0.0, 1.0);
    let iy1 = ry1.clamp(0.0, 1.0);
    if ix1 - ix0 <= 0.0 || iy1 - iy0 <= 0.0 {
        return Err(tr("トリミング範囲が空です。").to_owned());
    }""",
        """    let ix0 = rx0.clamp(0.0, 1.0);
    let iy0 = ry0.clamp(0.0, 1.0);
    let ix1 = rx1.clamp(0.0, 1.0);
    let iy1 = ry1.clamp(0.0, 1.0);""",
        CROP,
    ),
    "ios-ax-node-uses-unnormalized-raw-bounds": (
        VISUAL_INSP,
        "        let norm = normalize_rect_to_frame(raw.frame, content_bounds);",
        "        let _ = content_bounds;\n        let norm = raw.frame;",
        IOS,
    ),
    "no-agent-browser-send-skips-session-setup": (
        BROWSER_APP,
        "            self.open_project_session_setup(project_id);",
        "            let _ = project_id;",
        BROWSER_UI,
    ),
    "visual-inspector-canvas-skips-node-dispatch-fallback": (
        VISUAL_APP,
        "            self.open_project_session_setup(project_id);",
        "            let _ = project_id;",
        INSPECTOR_UI,
    ),
    "webview-visual-message-queue-leaks-stale-entries": (
        SYS,
        """pub(crate) fn webview_take_visual_messages(tab_id: Uuid) -> Vec<String> {
    VISUAL_JS_MESSAGES
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&tab_id))
        .unwrap_or_default()
}""",
        """pub(crate) fn webview_take_visual_messages(_tab_id: Uuid) -> Vec<String> {
    vec![String::from("stale")]
}""",
        WEBVIEW,
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)