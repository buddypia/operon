# Plan: iOS mobile UX optimization: radial fan menu, keyboard layout, icons, model picker, 2D/2-finger scroll, full history, and session breadcrumbs

## Goal
1. iPhone アプリでキーボード表示中にタブ・モードバー・ツールカードを自動整理し、コンパクトなドックと `directKeyboardAccessoryBar` によって入力や出力が隠れないようにする。
2. 常時展開の操作ボタン群を折りたたみ式フローティング扇形メニュー（`RadialActionFAB` / `RadialActionOverlay`）とフローティングツールカードへ置き換える。
3. バンドル内エージェント/プロジェクトアイコンと `Phosphor.ttf` を `BundleIconLoader` で確実に読み込み、ダーク背景で沈むアイコンに視認性の高い枠を付ける。
4. iPhone のモデル選択（`LaunchModelSheet`）をリアクティブなグループ化・検索対応リストにし、ホスト側の並列探索（`std::thread::scope`）と `RefreshModels` で最新モデル一覧を自動取得する。
5. ターミナルの方向ロックを解除（`isDirectionalLockEnabled = false`）して 2D スクロールと 2 本指の代替画面スクロール（`TwoFingerScrollAccumulator` + 簡易ジェスチャーヒント）を有効化し、上端到達時の履歴ページング（`GetTerminalHistory` / `TerminalHistory`）と全文サニタイズ済みダイジェスト抽出（128 KiB 上限）を追加する。
6. 各セッションに `group › project` のパンくず（`SessionBreadcrumb`）と軽量 `appearances` を表示し、どのプロジェクト・グループの作業か一目で分かるようにする。

## Files that change

| File | Role |
|---|---|
| `src/agents/models.rs` | `AgentModelCatalog::start_refresh` を `std::thread::scope` で並列化し、`revision` カウンタを追加 |
| `src/remote/protocol.rs` | `GetTerminalHistory` / `RefreshModels` コマンド、`TerminalHistory` イベント、`TerminalFrame` の履歴メタデータ、`RemoteWorkspaceAction::RefreshModels` を追加 |
| `src/remote/bridge.rs` | 履歴ページ分割（`prepare_terminal_history_chunk`）、フレーム上限保護（`build_terminal_frame_event`）、128 KiB 全文ダイジェスト抽出（`digest_input_slice`）、軽量 `appearances` の優先パッキングを実装 |
| `src/remote/ui.rs` | `RefreshModels` 処理と `RefreshUsage` 時の空カタログ再取得、`RemotePublished::model_revision` による即時再配信を追加（`src/app.rs` の変更を回避） |
| `src/tests.rs` | `remote_429_` の履歴ページング・権限/`model_revision`・パッキング順序・ダイジェスト・iOS 配線テストを追加 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift` | 新コマンド・イベントと `RemoteModelOption` 拡張フィールドを追加 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/AccountUsageFormatting.swift` | `canonicalAgentId` のエイリアス表記を拡張 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/WorkspaceColumn.swift` | `SessionBreadcrumb` と `ModelOptionSection` を追加 |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/TerminalText.swift` | `TwoFingerScrollAccumulator` と `TerminalHistoryBuffer` を追加 |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalTextTests.swift` | 2 本指スクロール・履歴バッファ等の単体テストを追加 |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/WorkspaceColumnTests.swift` | パンくず・モデルセクション・エージェント ID 正規化のテストを追加 |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | 履歴ページング・モデル再取得・パンくず参照を追加 |
| `ios/OperonRemoteApp/Views/RadialActionMenu.swift` | 扇形アクションメニューとフローティングツールカードを新規追加 |
| `ios/OperonRemoteApp/Views/SelectableTextViews.swift` | 方向ロック解除、2 本指スクロール認識、上端履歴取得コールバックを追加 |
| `ios/OperonRemoteApp/Views/SessionView.swift` | スリムドック、キーボード連動収納、扇形メニュー、ジェスチャーヒント、パンくず表示を統合 |
| `ios/OperonRemoteApp/Views/WorkspaceMarks.swift` | `BundleIconLoader` と `Phosphor.ttf` 登録フォールバック、ダーク背景用枠線を追加 |
| `ios/OperonRemoteApp/Views/WorkspaceViews.swift` | リアクティブ `LaunchModelSheet` と一覧/詳細画面のパンくず表示を更新 |
| `ios/OperonRemote.xcodeproj/project.pbxproj` | `xcodegen generate` で `RadialActionMenu.swift` を登録（`DevelopmentTeam` 変更なし） |
| `docs/REMOTE_PROTOCOL.md` | 新規コマンド・イベント・パッキング順を追記 |
| `ios/README.md` | モバイル UI/UX・扇形メニュー・2D/2 本指スクロール・履歴取得の説明を更新 |
| `docs/features/settings/spec.md` | Change 429 のリモートプロトコル・iOS 仕様とテストを追記 |
| `docs/features/new-session/spec.md` | `AgentModelCatalog` の並列探索と `revision` 通知を追記 |

## Decisions
- `src/app.rs` を編集すると `drawing` 面の画面承認ゲート対象になるため、`AgentModelCatalog::revision` と `RemotePublished::model_revision` を組み合わせて `src/remote/ui.rs` 側だけでモデル更新の即時配信を完結させる。
- 履歴ページング（`GetTerminalHistory`）とモデル一覧再取得（`RefreshModels`）はいずれも `ReadOnly` 以上で許可し、閲覧専用モードでも過去の出力確認と起動候補の更新ができるようにする。
- ダイジェスト抽出には出力トランケート前のサニタイズ済みキャプチャ（最大 128 KiB）を渡し、長い出力の下で最初のプロンプトが欠落しないようにする。
- スナップショットでは `group.position` と軽量な `appearances`（`art` / `glyph` / `rgb`）を `account_usage` より先に格納し、サムネイルのみ末尾で予算管理する。
- 手動モデル ID 入力は `DisclosureGroup("モデル ID を直接指定")` に折りたたみ、検索・グループ化・既定バッジ付き一覧を主導線にする。
