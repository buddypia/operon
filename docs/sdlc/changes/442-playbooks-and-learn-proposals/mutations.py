#!/usr/bin/env python3
"""Mutation sweep for change 442 (playbooks and Knowledge promotion proposals)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
RUN_SECONDS = 1800

TESTS = [
    "playbooks_builtin_templates_include_workflows_and_sort_custom",
    "knowledge_promotion_proposals_select_verified_cross_cli_and_repeated",
    "knowledge_promotions_table_migrates_and_cascades_on_delete",
    "knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates",
    "knowledge_apply_promotion_links_claude_md_and_guards_symlinks",
    "knowledge_apply_promotion_writes_prompt_template_and_guards_slug",
    "knowledge_edit_promote_does_not_mark_db_on_write_failure",
    "knowledge_replace_entry_clears_stale_promotion",
    "knowledge_promote_result_preserves_draft_on_error_and_toasts_on_ok",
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
    "missing-playbook-template": (
        ROOT / "src/git.rs",
        'id: "design-interview".into(),',
        'id: "design-interview-removed".into(),',
        "playbooks_builtin_templates_include_workflows_and_sort_custom",
    ),
    "cross-cli-ignored": (
        ROOT / "src/knowledge.rs",
        "let reason = if distinct_clis.len() >= 2 {",
        "let reason = if distinct_clis.len() >= 99 {",
        "knowledge_promotion_proposals_select_verified_cross_cli_and_repeated",
    ),
    "pinned-ignored": (
        ROOT / "src/knowledge.rs",
        "} else if entry.pinned {",
        "} else if false && entry.pinned {",
        "knowledge_promotion_proposals_select_verified_cross_cli_and_repeated",
    ),
    "duplicate-agents-allowed": (
        ROOT / "src/knowledge.rs",
        "if duplicate {",
        "if false && duplicate {",
        "knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates",
    ),
    "middle-section-ignored": (
        ROOT / "src/knowledge.rs",
        "let Some(h) = heading_index else {",
        "let Some(h) = (if false { heading_index } else { None }) else {",
        "knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates",
    ),
    "claude-link-skipped": (
        ROOT / "src/knowledge.rs",
        "write_claude_md_link(&claude_path, &target_path)?",
        "if false { write_claude_md_link(&claude_path, &target_path)? } else { false }",
        "knowledge_apply_promotion_links_claude_md_and_guards_symlinks",
    ),
    "symlink-escape-allowed": (
        ROOT / "src/knowledge.rs",
        "if !canonical_target.starts_with(&canonical_root) {",
        "if false && !canonical_target.starts_with(&canonical_root) {",
        "knowledge_apply_promotion_links_claude_md_and_guards_symlinks",
    ),
    "unsafe-slug-allowed": (
        ROOT / "src/knowledge.rs",
        "if !is_safe_prompt_slug(slug) {",
        "if false && !is_safe_prompt_slug(slug) {",
        "knowledge_apply_promotion_writes_prompt_template_and_guards_slug",
    ),
    "replace-keeps-stale-promotion": (
        ROOT / "src/knowledge.rs",
        "DELETE FROM promotions WHERE entry_id = ?1",
        "DELETE FROM promotions WHERE entry_id = -99999 AND ?1 IS NOT NULL",
        "knowledge_replace_entry_clears_stale_promotion",
    ),
    "promote-marks-db-before-write": (
        ROOT / "src/app/knowledge.rs",
        """    let applied = apply_promotion_to_project(
        &request.project_path,
        request.target,
        &request.content,
        &request.slug,
        request.link_claude_md,
    )?;
    database.set_promotion(
        request.entry_id,
        PromotionState::Promoted,
        Some(request.target),
        now,
    )?;""",
        """    database.set_promotion(
        request.entry_id,
        PromotionState::Promoted,
        Some(request.target),
        now,
    )?;
    let applied = apply_promotion_to_project(
        &request.project_path,
        request.target,
        &request.content,
        &request.slug,
        request.link_claude_md,
    )?;""",
        "knowledge_edit_promote_does_not_mark_db_on_write_failure",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
