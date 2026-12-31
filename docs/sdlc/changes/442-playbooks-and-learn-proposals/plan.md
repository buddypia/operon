# Plan: ワークフローの定型テンプレート 5 種と、ナレッジから AGENTS.md・テンプレートへの反映提案を追加する

## Goal
1. Expand the New Session sheet's built-in prompt templates from 4 to 9 with five research-backed workflows (design interview, root-cause debugging, minimal surgical change, independent verification, and capture learnings) and sort custom `.operon/prompts/*.md` templates deterministically.
2. Automatically detect high-signal recurring, verified, or cross-CLI Knowledge entries (`Pitfall`, `Procedure`, `Decision`) at zero extra LLM cost and surface them quietly in the project's Knowledge tab as promotion proposals targeting `AGENTS.md` or `.operon/prompts/<slug>.md`.
3. Never modify a repository file automatically: show an editable preview card with target selector, slug validation, bloat warning for `AGENTS.md`, and duplicate/overwrite guards, writing only after explicit user confirmation.

## Files that change

| File | Role |
|---|---|
| `src/git.rs` | Adds 5 built-in workflow templates and sorts custom `.operon/prompts/*.md` files |
| `src/config.rs` | Adds promotion proposal, bloat warning, and `AGENTS.md` heading constants |
| `src/knowledge.rs` | Adds additive `promotions` table, DB methods, proposal ranking, draft/slug helpers, and safe atomic file writer |
| `src/app/knowledge.rs` | Adds `PromotionDraft`, `KnowledgeEdit::{Promote, DismissPromotion}`, inline proposal fold & preview/approval card, and detail-row action |
| `src/i18n_tables.rs` | Sorted EN/KO rows for all new Japanese UI copy and template strings |
| `docs/features/new-session/brief.md`, `docs/features/new-session/spec.md` | Updates template count and test list |
| `docs/features/knowledge/brief.md`, `docs/features/knowledge/spec.md` | Documents automatic promotion proposals, explicit-approval writes, new symbols, and tests |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | Documents the new built-in templates and Knowledge promotion proposals in all three languages |
| `src/tests.rs` | Adds unit and integration tests for playbooks, proposal ranking, schema migration/cascade, file writes/guards, and UI error handling |

## Decisions
- Keep the existing 4 prompt templates untouched for compatibility; append the 5 workflow templates with clear Japanese copy (`tr(...)`).
- Use zero extra LLM calls for auto-learn proposals by reading signals already recorded in `entries` and `sources` (`verified`, `recurrences`, `reference_count`, distinct `provider` count).
- Make `promotions` additive (same zero-bump compatibility pattern as `layout`) and cascade-delete on entry removal.
- Reuse `write_file_atomically` from `src/store.rs` and write to repository files strictly before marking `promotions` as `promoted`, so write failures leave the database unchanged.
- Keep all new UI state inside `KnowledgeState` in `src/app/knowledge.rs` to leave `src/app.rs` untouched.
- Defer cross-CLI collaboration board (`agents board`), 0-token stall detection, and one-click cross-CLI independent verification to backlog issue #183.
