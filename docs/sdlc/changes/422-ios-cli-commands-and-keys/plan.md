# Plan: iPhone CLI slash command palette and terminal keyboard Space/CLI keys

## Goal
1. iPhone アプリで各 CLI（Antigravity CLI `agy`、Claude Code、Codex、OpenCode、Grok Build）の頻出・専用スラッシュコマンド（例: `agy` の `/swarm`・`/goal`・`/teamwork`・`/plan`・`/grill-me`・`/boost` など）を 1 タップで実行・入力でき、カテゴリと検索・最近の履歴付きシート（`SlashCommandSheet`）から即座に見つけられる。
2. iPhone アプリのキーボード（`FullControl` ターミナル、`ChatAndApprove` ターミナル、エージェント表示）に `Space` キーを目立つ位置へ追加し、`⇧⏎`（改行）・`Del`・`^O`・`^T`・`^L`・`^U`・`^B`・`^G`・`^X`・`^Z`・`@`・`?`・`-`・`y`・`n` など CLI 操作でよく使うキーも使える。

## Files that change

| File | Role |
|---|---|
| `src/remote/protocol.rs` | `ApprovalAction::Space`（`"space"` → `TerminalInput::Key("Space")`）を追加 |
| `src/remote/bridge.rs` | `escape_sequence_input` で CSI-u Shift+Enter（`\x1b[13;2u`）を `TerminalInput::Key("C-j")` へ変換 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift` | `ApprovalAction.space` を追加 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalText.swift` | `TerminalKeys.space` / `shiftEnter` / Ctrl 定数を追加 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/SlashCommands.swift` | `SlashCommandCategory`、拡張 `SlashCommand`、`agy`（`"gemini"`/`"agy"`）・`claude`・`codex`・`opencode`・`grok` のコマンド定義、検索・グループ化・合成ヘルパーを追加 |
| `ios/OperonRemoteApp/Views/SlashCommandSheet.swift` | カテゴリフィルタ・検索・最近使った履歴・入力欄挿入を備えたコマンド検索シートを新規追加 |
| `ios/OperonRemoteApp/Views/SessionView.swift` | 固定 `/` 検索ボタン、引数コマンドの入力欄挿入、`SlashCommandSheet` 連携、`Space` キーと拡張 CLI キーを追加（`NavigationPad` の固定配置を維持） |
| `ios/OperonRemoteApp/Views/TerminalKeyInput.swift` | ハードウェアキーボードの `Shift+Enter` を追加 |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | `xcodegen generate` で新規 Swift ファイルを登録 |
| `docs/features/settings/spec.md` | リモート `Space` / `Shift+Enter` と iOS スラッシュコマンド検索シート・拡張キーの仕様を追記 |
| `docs/REMOTE_PROTOCOL.md` | `send_approval.action` の `space` と `send_raw_input.data` の `ESC[13;2u` を記載 |
| `ios/README.md` | 更新したスラッシュコマンド一覧・検索シートと拡張キーバーの説明を記載 |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SlashCommandTests.swift` | 各 CLI・`agy`・検索・合成ヘルパーのテストを追加 |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalTextTests.swift` | `TerminalKeys.space` / `shiftEnter` / Ctrl 定数と `ApprovalAction.space` のテストを追加 |
| `src/tests.rs` | `remote_422_` のホスト側・iOS 配線テストを追加 |

## Decisions
- Operon 内部のエージェント ID `"gemini"` は Antigravity CLI（`agy`）を指すため、`SlashCommandCatalog` の `case "gemini", "agy":` に実際の `agy` 専用・頻出コマンドを収める（従来の Gemini CLI コマンド `/compress`・`/restore`・`/stats` は置き換える）。
- 引数必須のコマンド（`takesArgument: true`）は即時送信せず `composer` に `"/cmd "` を入れてフォーカスし、既存の下書きを失わないよう `SlashCommandCatalog.composeText` で先頭付加する。引数任意コマンドはシート右端ボタンから入力欄へ挿入できる。
- `Space` を `ChatAndApprove` でも使えるよう `ApprovalAction::Space` を Rust・Swift 両方へ追加し、Shift+Enter（`\x1b[13;2u`）は macOS 側 change 264 と同じく `with_modifier` を通さず直接 `TerminalInput::Key("C-j")` へ変換する。
- `remote_396_enter_and_the_arrows_never_scroll_away` および `remote_396_every_approval_action_a_client_sends_is_read` の構造不変条件を維持する。
