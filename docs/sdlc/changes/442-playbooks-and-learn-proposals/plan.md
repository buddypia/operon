# Plan: ワークフローの定型テンプレート 5 種と、ナレッジから AGENTS.md・テンプレートへの反映提案を追加する

## Goal
1. Expand the New Session sheet's built-in prompt templates from 4 to 9 with five research-backed workflows (design interview, root-cause debugging, minimal surgical change, independent verification, and capture learnings), sort custom `.operon/prompts/*.md` templates deterministically, group the template menu into Project / Common / Workflows, and show hover previews.
2. Automatically detect high-signal recurring, verified, pinned, or cross-CLI Knowledge entries (`Pitfall`, `Procedure`, `Decision`) at zero extra LLM cost, cache proposals per snapshot `Arc`, surface them via the project Overview callout and emphasised Knowledge tab count, and render one-line body previews inside the Knowledge tab.
3. Never modify a repository file automatically: open Operon's shared `dialog()` modal (`ui_knowledge_promote_modal`) with destination preview, optional `CLAUDE.md` `@AGENTS.md` linking, live slug/collision validation, bloat warning for `AGENTS.md`, draft preservation on failure (with edit-safe target switching and reset button), and brief toast feedback on success.
4. Keep repository writes safe and consistent: insert strictly inside the existing non-fenced `## Learned from Operon` section, preserve in-repo symlinks, refuse symlinks escaping the repository root (validating `CLAUDE.md` before writing `AGENTS.md`), write strictly before updating `promotions`, clear stale `promotions` on `replace_entry`, and give dismiss actions per-entry background keys so rapid clicks are never dropped.

## Files that change

| File | Role |
|---|---|
| `src/config.rs` | Adds promotion proposal, bloat warning, `AGENTS.md`, and `CLAUDE.md` / `@AGENTS.md` constants |
| `src/git.rs` | Adds 5 built-in workflow templates and sorts custom `.operon/prompts/*.md` files |
| `src/knowledge.rs` | Adds additive `promotions` table, `Pinned` reason, `replace_entry` cleanup, `CLAUDE.md` link inspection, symlink-safe repo resolution, CommonMark fenced section insertion, and guarded writes |
| `src/app.rs` | Adds `BackgroundKey::{KnowledgePromote, KnowledgeDismiss}` and `BackgroundResult::KnowledgePromoted` |
| `src/app/knowledge.rs` | Adds cached snapshot proposals, `ensure_knowledge_loaded`, `open_promotion_dialog`, async promotion lifecycle with draft preservation and toast/cache invalidation, one-line previews, updated onboarding copy, and `もう一度反映…` |
| `src/app/dialogs.rs` | Adds `ui_knowledge_promote_modal` using `src/ui/dialog.rs::dialog()` and registers it in `dialog_holds_answer` / `ui_dialogs` |
| `src/app/screens.rs` | Preloads Knowledge on project detail open, emphasises Knowledge tab when proposals exist, adds Overview callout, and groups the template menu with hover previews |
| `src/i18n_tables.rs` | Sorted EN/KO rows for all Japanese UI copy and template strings |
| `README.md`, `README.ja.md`, `README.ko.md` | Aligns privacy statements with explicit-approval repository writes and optional `@AGENTS.md` linking |
| `docs/features/new-session/brief.md`, `docs/features/new-session/spec.md` | Updates template grouping, hover preview, count, and test list |
| `docs/features/knowledge/brief.md`, `docs/features/knowledge/spec.md` | Documents promotion modal, `CLAUDE.md` `@AGENTS.md` linking, `Pinned`, discoverability, symlink safety, new symbols, and tests |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | Documents the grouped template menu and redesigned Knowledge promotion flow in all three languages |
| `src/tests.rs` | Adds unit, UI state, symlink/fence/`CLAUDE.md` tests, and `scenes_430()` coverage for `"Knowledge proposals"` and `"Knowledge promote dialog"` |

## Decisions
- Keep the existing 4 prompt templates untouched for compatibility; append the 5 workflow templates with clear Japanese copy (`tr(...)`), grouped cleanly in the menu with hover previews.
- Use zero extra LLM calls for auto-learn proposals by reading signals already recorded in `entries` and `sources` (`verified`, `pinned`, `recurrences`, `reference_count`, distinct `provider` count).
- Make `promotions` additive (same zero-bump compatibility pattern as `layout`), cascade-delete on entry removal, and clear stale promotion state inside `replace_entry`.
- Reuse `dialog()` (`src/ui/dialog.rs`), `notice_briefly()` (`src/app/toast.rs`), and `write_file_atomically()` (`src/store.rs`) instead of ad-hoc inline cards or silent failures.
- When creating/updating `AGENTS.md`, link it from `CLAUDE.md` via `@AGENTS.md` (defaulting on when `CLAUDE.md` lacks it or neither file exists, never self-importing when symlinked to the same file).
- Defer cross-CLI collaboration board (`agents board`), 0-token stall detection, and one-click cross-CLI independent verification to backlog issue #183.
