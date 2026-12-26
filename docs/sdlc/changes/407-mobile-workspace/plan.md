# Plan: Macの作業一覧とアイコンをiPhone・iPadでも使えるようにする

## Goal
1. Mac で設定したプロジェクトとグループのアイコンと色を iPhone・iPad でも目印にして、同じ並びのセッションを開ける。
2. 要対応・実行中・アイドルと CLI で絞り込み、グループやプロジェクトをその場で開閉できる。解除すると元の開閉状態に戻る。
3. エージェントのマーク、ピン、状態、作業時間を見分けてセッションを切り替えられる。狭い画面や動きを減らす設定でも操作できる。

## Files that change

| File | Role |
|---|---|
| `src/remote/ui.rs`, `src/remote/protocol.rs`, `src/remote/bridge.rs` | 列の情報を既存の暗号化された接続で送る。プロジェクト・セッションの情報を優先し、装飾でフレームの上限を超えないようにする |
| `ios/OperonRemoteKit` | 既存の Mac からも受信できる形式、絞り込みと表示順、テスト |
| `ios/OperonRemoteApp`, `ios/project.yml`, `ios/OperonRemote.xcodeproj`, `assets/fonts` | 共通の画像・フォント、一覧・詳細・切り替えの表示とタッチ操作 |
| `docs/features/session-column/spec.md`, `docs/features/settings/spec.md`, `docs/REMOTE_PROTOCOL.md`, `ios/README.md`, `CHANGELOG.md` | モバイルでの動作と互換性 |
| `src/tests.rs` | Mac の列と送信内容の一致、旧形式・上限、画像名やパスの扱い |

## Decisions
- セッションの状態と外観は Mac を基準にする。スマホでの開閉や絞り込みが Mac の操作を妨げないよう、表示の選択は端末ごとに持つ。
- 同梱の画像は ID、記号は Phosphor の文字で参照する。ファイル名やユーザーのパスを端末に渡さない。
- Mac のポインター操作を、指で押せる開閉ボタン、詳細へのリンク、スワイプと切り替えシートに置き換える。操作に応じて開閉を短くアニメーションし、動きを減らす設定を尊重する。
- ピン留め行をスワイプすると、Mac でピンを外す案内を出す。入力中の文章はセッションごとにメモリに残し、接続先を変えたら消す。
