# Plan — Change 373: A model picker that names real models, on the sheet's face

## Goal
1. A model is shown by a name a person recognises, with the exact `--model`
   value beside it. Claude Code has no command that lists its models and the
   picker showed the bare words 「opus」「sonnet」; each alias is now named by the
   newest version the price table knows (「Claude Opus 5.5」) and is still
   started by the alias. The two versions before each are offered by full ID.
2. One picker everywhere a model is chosen — the launch sheet, a Handoff card,
   the + menu: a search field, the CLI's default, models under the sections
   their CLI files them in, recent models first in a long list, and what is
   typed usable as an ID. It replaces a combo box beside a separate text field.
3. The 新しいセッション sheet offers the model beside the agent, not inside the
   folded 「詳しい設定（任意）」. The + menu names the model a plain press starts.

Spec: `docs/features/new-session/spec.md` requirement 21 (8 and 18 follow).

## Files that change

| File | Role |
|---|---|
| `src/agents/models.rs` | `claude_model_options` from the price table; `detail`, `group`, `cli_default` on `AgentModelOption`; `model_picker_rows`, `model_picker_typed_entry` |
| `src/meter.rs` | `priced_model_keys` |
| `docs/features/status-detection/spec.md` | The price table is also read by the model picker |
| `src/app/model_picker.rs` | New: `ui_model_picker`, `ui_model_list` |
| `src/app/launch_menu.rs` | Sheet row, Handoff picker, + menu rows on the new picker; `remembered_launch_settings`; `ui_handoff_launch_options` moved here from `screens.rs` |
| `src/app/screens.rs` | Model row moved beside the agent |
| `src/app.rs` | `mod model_picker`; the folded header no longer names the model |
| `src/i18n_tables.rs` | EN/KO rows for the picker; 「直接入力も可」 removed |
| `src/tests.rs` | Six new tests; five follow the new shape |
| `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/features/new-session/spec.md` | Register `src/app/model_picker.rs`; requirement 21 |
| `docs/MANUAL.md`, `docs/MANUAL.ja.md`, `docs/MANUAL.ko.md` | Where the model is chosen |

## Decisions
- The price table is the one list of Claude versions this repository already
  keeps in step with releases; a second list for the picker would drift from it.
- The remote protocol's `launch_models` gains only optional keys, which the iOS
  decoder ignores; no protocol version change.
- A found defect on the way: a model name laid from the right edge of a + menu
  row lay over the agent's name when it was long, so a press on the name opened
  nothing. The names keep one column's width instead.
