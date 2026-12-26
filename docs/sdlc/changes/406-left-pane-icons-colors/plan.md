# Plan: 左ペインのプロジェクト・グループ向けアイコン＆カラー選択機能

## Goal
1. 左ペインのプロジェクトとグループ（`未分類` を除く）に、カラーアクセントバー（左端 2.5px）と 18×18 アイコンバッジ（カラー枠線または着色背景）を表示し、詳細ヘッダ（28×28）でも同じ見た目を確認・変更できるようにする。
2. 著作権・商標安全な 144 種の AI 生成オリジナル・イラストアイコン（12 ジャンル × 12 種、128×128 角丸 WebP）＋ 168 種の Phosphor ベクター記号アイコン（12 ジャンル × 14 種）＋ ユーザーアップロード画像（PNG/JPEG/WebP/GIF、最大 10 MiB、128×128 角丸 PNG に正規化）をピッカーシートから選択できるようにする。
3. 新規プロジェクト・ワークスペース一括取込・新規グループ・起動時の未設定項目に対し、現在使われていないアイコン（アート優先→記号→最小使用回数）と色（16 プリセット→最小使用回数）をランダムに自動割り当てし永続化する。

## Files that change

| File | Role |
|---|---|
| `assets/project-icons/*.webp`, `assets/project-icons/SOURCES.md` | 12 ジャンル × 12 種のオリジナル 128×128 角丸 WebP アイコンと出典記録 |
| `src/config.rs` | `SIDEBAR_ROW_INDENT`（42→50px）、アイコン寸法、サイドカー・アップロード上限の定数 |
| `src/theme.rs` | `ProjectColor`（16 プリセット＋カスタム `#RRGGBB`＋なし、3 テーマ適応、寛容デシリアライザ）。`Palette` の 64 トークンは不変 |
| `src/glyphs.rs` | `ICON_APPEARANCE`（`icons::PALETTE`）を `ICON_VOCABULARY` に追加 |
| `src/ui/widgets.rs` | `decode_webp_mark`, `cached_webp_color_image`, `webp_texture`, `custom_icon_texture` |
| `src/util.rs` | `project-appearance.json` と `custom-icons/` の読み書き・安全ファイル名検証・アップロード画像のデコードと正規化 |
| `src/app/project_appearance.rs` | 312 プリセットカタログ、未使用優先ランダム割り当て、`ProjectAppearanceRuntime`、見出しバー/バッジ/ピッカー UI |
| `src/app.rs` | `project_appearance` モジュール登録、`appearance` フィールド、起動同期、取込・削除連動、ピッカー描画呼び出し |
| `src/app/launch_projects.rs` | 新規プロジェクト登録時の未使用ランダム割り当て |
| `src/app/project_groups.rs` | グループ作成/削除連動、見出しアイコン＆左バー、メニュー項目追加 |
| `src/app/project_rename.rs` | `ProjectHeadingMenuAction::Appearance`、メニュー項目、詳細ヘッダアイコン＆操作 |
| `src/app/screens.rs` | 左ペイン見出しのアイコンバッジ、左バー、メニュー分岐、整列スペーシング |
| `src/app/session_order.rs` | サイドバー描画キャッシュのフィンガープリントへ見た目情報を反映 |
| `src/i18n_tables.rs` | 新規 UI 文言・ジャンル名・色名の EN/KO 行（辞書順） |
| `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/features/session-column/spec.md`, `docs/features/project-list/spec.md`, `CHANGELOG.md` | 機能カタログ・ドメイン登録・仕様・変更履歴 |
| `src/tests.rs` | カタログ検証、ランダム割り当て、アップロード正規化・安全性、サイドカー永続化、egui フレーム操作テスト |

## Decisions
- `src/store.rs`・`src/models.rs`・`Cargo.toml`・`Cargo.lock`（高リスク面）は変更せず、`store-v2.json` 隣のサイドカー `project-appearance.json` と `custom-icons/` に保存する。
- `Palette` の 64 トークン数を維持し、`ProjectColor` は `src/theme.rs` に置いて描画コードの色リテラル禁止ルールを守る。
- すべてのファイル I/O と画像正規化を `src/util.rs` に集約し、描画パス（`src/app/*`, `src/ui/*`）からの直接 I/O 禁止ルールを守る。
- `src/app.rs` と `src/app/screens.rs` は 9,400 行未満に収まるよう新ロジックを `src/app/project_appearance.rs` へ分離する。
- 見出しの disclosure + icon 間隔を詰めて `SIDEBAR_ROW_INDENT = 50.0` と一致させ、セッション行のエージェントマークがプロジェクト名左端に揃う幾何不変条件を維持する。
- `未分類`（`UNSORTED_PROJECT_ID`）は設定対象外とし、静かな `ICON_UNSORTED` 枠のみ表示する。
