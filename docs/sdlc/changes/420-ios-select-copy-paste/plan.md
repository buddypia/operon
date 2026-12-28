# Plan: ios select copy paste

## Goal
1. iPhone（ネイティブ iOS アプリおよび Safari PWA）で、ターミナル出力・エージェント会話・承認プロンプト・差分の任意の文字列を範囲選択してコピーできる。
2. ライブ更新が流れていても選択中の表示が上書き・スクロールで崩れず、選択解除後に最新内容が反映される。
3. ターミナル出力の編集メニュー、ツールバーメニュー、直接入力キーボード（⌘V・ペースト操作）、エージェント入力欄のペーストボタンから安全に貼り付けられ、複数行の貼り付けは tmux bracketed paste で意図しない行ごとの実行を防ぐ。

## Files that change

| File | Role |
|---|---|
| `src/remote/protocol.rs`, `src/remote/bridge.rs` | `SendRawInput` に後方互換の `paste: bool`（`#[serde(default)]`）を追加し、`paste: true` 時は `strip_paste_end` 後に `TerminalInput::Paste` として tmux へ渡す |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift`, `TerminalText.swift` | `sendRawInput(..., paste:)` の符号化/復号、`TerminalKeys.pasteChunks`、`SelectionUpdateGate` を追加 |
| `ios/OperonRemoteApp/Views/SelectableTextViews.swift` | TextKit 1 ベースの `TerminalSelectableTextView` / `SelectableTerminalOutputView`、`SelectableInlineText`、共通 `OperonClipboard` |
| `ios/OperonRemoteApp/Views/TerminalKeyInput.swift`, `RemoteConnectionManager.swift`, `SessionView.swift` | 直接入力キーボードの `⌘V` / `paste(_:)`、`sendPaste`、エージェント/ターミナル/詳細シートへの範囲選択と貼り付け導線 |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | `xcodegen generate` で新規 Swift ファイルを登録 |
| `relay/public/styles.css`, `relay/public/app.js` | PWA で選択中の `#live-terminal` 上書きを抑止し、選択解除後に最新フレームを反映 |
| `docs/features/settings/spec.md`, `docs/REMOTE_PROTOCOL.md`, `ios/README.md` | リモート bracketed paste 仕様と iOS 選択・コピー・貼り付けの記載 |
| `src/tests.rs`, `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalTextTests.swift`, `docs/sdlc/changes/420-ios-select-copy-paste/mutations.py` | テストとミューテーション検証 |

## Decisions
- 既存の `SendRawInput` を後方互換で拡張（`paste` 省略時は `false`）し、古い Mac ホストは `paste` を無視、古い iPhone クライアントは従来どおり送信できるようにする。
- SwiftUI の `.textSelection(.enabled)` は iOS で範囲選択ハンドルを出せないため、ターミナルと会話・差分の表示を `UITextView`（ターミナルは横スクロール精度のため TextKit 1: `usingTextLayoutManager: false`）へ置き換える。
- 選択中は `SelectionUpdateGate` で更新を保持して選択を壊さず、60 秒自動消去・`localOnly` の既存クリップボード方針を `OperonClipboard` に共通化する。
