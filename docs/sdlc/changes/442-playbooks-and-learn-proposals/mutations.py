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
    "knowledge_apply_promotion_writes_prompt_template_and_guards_slug",
    "knowledge_edit_promote_does_not_mark_db_on_write_failure",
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
    "duplicate-agents-allowed": (
        ROOT / "src/knowledge.rs",
        "if duplicate {",
        "if false && duplicate {",
        "knowledge_apply_promotion_writes_agents_md_and_blocks_duplicates",
    ),
    "unsafe-slug-allowed": (
        ROOT / "src/knowledge.rs",
        "if !is_safe_prompt_slug(slug) {",
        "if false && !is_safe_prompt_slug(slug) {",
        "knowledge_apply_promotion_writes_prompt_template_and_guards_slug",
    ),
    "promote-marks-db-before-write": (
        ROOT / "src/app/knowledge.rs",
        "apply_promotion_to_project(&project_path, target, &content, &slug)?;\n                database.set_promotion(entry_id, PromotionState::Promoted, Some(target), now)?;",
        "database.set_promotion(entry_id, PromotionState::Promoted, Some(target), now)?;\n                apply_promotion_to_project(&project_path, target, &content, &slug)?;",
        "knowledge_edit_promote_does_not_mark_db_on_write_failure",
    ),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
