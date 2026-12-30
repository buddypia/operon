# Operon Remote for iOS

Mac 版 Operon と Zero-Knowledge E2EE（P-256 ECDH / ECDSA + HKDF-SHA256 + AES-256-GCM）で接続する iPhone・iPad 用の SwiftUI アプリです。

## 主な機能
- **ネイティブQRスキャナー**: Mac側の「ペアリング QR を表示」で表示される `#pair=...` QRコードをカメラで即スキャン。
- **オーナーログイン対応**: `X-Operon-Client: native` でサインインし、`Authorization: Bearer` セッショントークンと P-256 デバイス署名鍵を iOS Keychain (`AfterFirstUnlockThisDeviceOnly`) に安全保存。
- **Face ID / パスコードロック**: アプリ復帰時の生体認証ロックをトグルで有効化可能。
- **グループ → プロジェクト → セッション**: Mac のセッション列と同じ順で移動。セッション画面のツールバー・承認待ちカード・切り替え一覧・プロジェクト画面に `グループ › プロジェクト` のパンくずを表示し、切り替え検索でもグループ名に一致します。フル操作ではグループ作成・プロジェクト追加・新しいセッション（ターミナル／各エージェント）の開始も可能。
- **モデル選択シート**: 起動できる CLI のモデル一覧をグループ別に表示し、検索・絞り込み・`既定` バッジ・`Mac から再取得` ボタンに対応します。直接 ID 入力は既定で折りたたまれており、未一致の安全な単語は 1 タップで起動できます。
- **公式 CLI アイコンとプラン・使用量**: Xcode フォルダ参照の PNG/WebP を `Bundle.main.url` と `ImageIO` でキャッシュ付き読み込みし、Phosphor フォントも必要に応じて実行時登録します。黒背景の `grok` / `opencode` アイコンには控えめな枠線を付けて暗色画面でも判別できます。ホーム上部の「プラン」ストリップと詳細シート（アカウント切り替えタブ、5h/7d 枠・バケットの残量バーとリセット時刻、クレジット／追加利用／API 費用、5h/24h/7d/実行中のトークン集計テーブル）で Mac と同じ情報を確認でき、新しいセッションの起動行・モデル選択シートでも各 CLI の残量・トークン目安を見て起動先を選べます。更新ボタンは「閲覧のみ」権限でも実行でき、ローカルのフォルダパスや API キー環境変数名は送信されません。
- **セッション一覧**　Mac で設定したアイコンと色、ピン、未読、作業時間を表示します。左の矢印で開閉し、名前で詳細を開きます。「要対応」「実行中」「アイドル」と CLI アイコンを複数選ぶと、該当する行だけが開きます。「クリア」で元の開閉状態に戻ります。
- **切り替え**　同じプロジェクト内では横にスクロールできるタブ、別のプロジェクトへは「切り替え」の検索を使います。入力中の文章はセッションごとにメモリに残ります。幅の広い iPad では、会話の横に一覧を表示できます。
- **表示領域の調整と扇形メニュー**: 下部は 1 行のスリムな入力ドックにまとめ、右端の `＋` ボタンから扇形（ラジアル）メニューを開いて「方向」「キー」「コマンド」「直接入力」「差分」「表示」のカードやシートを必要時だけ呼び出せます。キーボード表示中はタブ・モード切替・展開カードを自動で閉じて本文を広く確保し、直接入力中は必須キー 1 列と閉じるボタンだけを表示します。
- **互換性**　以前の Mac 版からはアイコンなどが届かないため、標準のマークを表示します。カスタム画像は 36 × 36 ピクセルのプレビューです。送信サイズの上限に近いときはセッションを優先し、軽量なアイコン・色の次に使用量、最後にプレビューを収めます。
- **セッションのアーカイブ**　フル操作では、セッションの行を左へスワイプし「アーカイブ」を選ぶと、一覧から外れて Mac 側のタブも閉じます。セッション自体は動き続けます。「ピン留め中」と表示されたら先に Mac でピンを外してください。プロジェクト画面の「アーカイブ済み」から左にスワイプして「一覧に戻す」を選ぶと、Mac 側のタブも開きます。
- **名前の変更と停止**　フル操作では、表示中のタブをタップするか、ほかのタブや一覧の行を長押しすると、「名前を変更」「アーカイブ」「セッションを停止」が出ます（終了したセッションでは「セッションを再起動」）。右上の「…」にも同じ操作があります。名前の変更には、この機能が入った Mac 版が必要です。
- **スラッシュコマンドのショートカットと検索**: 扇形メニューの「キー」や入力欄左の `/` ボタンから、カテゴリ絞り込み・キーワード検索・最近使った履歴付きのコマンド一覧シートやよく使うコマンド列を開けます（Antigravity CLI `agy`: `/swarm` `/goal` `/teamwork` `/plan` `/grill-me` `/boost` `/compact` `/resume` `/clear` `/model` `/usage` ほか、Claude Code: `/resume` `/rewind` `/clear` `/compact` `/context` `/model` `/usage` `/plan` `/review` `/effort` `/fast` `/tasks` `/branch` `/fork` `/memory` ほか、Codex: `/plan` `/review` `/diff` `/resume` `/new` `/compact` `/model` `/permissions` `/status` `/mention` `/agent` `/fork` ほか、OpenCode: `/undo` `/redo` `/timeline` `/agent` `/sessions` `/new` `/compact` `/models` `/review` `/share` `/export` ほか、Grok Build: `/plan` `/review` `/diff` `/resume` `/clear` `/compact` `/model` `/permissions` `/status` ほか）。引数が必要なコマンドは入力欄に `"/コマンド "` を挿入し（既存の下書きを保持）、一覧から選ぶコマンドは送信後にターミナル表示へ切り替わります。会話を消す `/clear` `/new` は送信前に確認します。
- **矢印と Enter**: 扇形メニューの「方向」カードに固定の `NavigationPad` を配置し、横に流れるキーバーから探さずに操作できます（長押しで連続入力可）。「対話と承認」の権限では ↑ ↓ と Enter だけが出ます。
- **ライブターミナルと履歴ページング**: カラー表示、最新行への自動追従、再接続後の自動再購読。通常画面で先頭付近までスクロールすると `get_terminal_history` で古いスクロールバックを自動でつなぎ足し（上部の「以前の履歴を読み込む」ボタンからも取得可）、表示位置を保ったまま先頭まで読めます。末尾の空行を取り除いて最新出力をすぐに表示し、素のターミナルセッションは自動でターミナル表示で開きます。方向ロックを無効化して上下左右に滑らかに移動でき、行の折り返しがオフのときはライブ更新中も横スクロール位置を保持します。代替スクリーン（Grok Build / OpenCode / Claude Code など）では初回表示時に操作ヒント（`2本指で上下スクロール · 1本指で画面移動`）を短時間表示し、2本指の上下ドラッグで CLI 側の履歴を滑らかにスクロールできます（スクロール中は方向インジケーター表示、「方向」カードからも ↑ / ↓ / 最新へ操作可能）。端末をタップするとキーを押した瞬間に送信するキーボードが開き、キーパレットには `Space`・`⇧⏎`（改行）・`Del`・`Ctrl`・`Alt`・`Esc`・`Tab`・`⇧Tab`・`^O`・`^T`・`^L`・`^U`・`^B`・`^G`・`^R`・`^D`・`^X`・`^Z`・`@`・`/`・`?`・`|`・`~`・`-`・`y`・`n` やハードウェアキーボード（`Shift+Enter`・`⌘V` 貼り付けを含む）に対応します。日本語や長文は下の入力欄から Enter 付きで送信。ターミナル出力・エージェント会話・承認プロンプト・差分では iOS 標準の範囲選択ハンドルで任意の範囲を選んでコピー（60 秒自動消去・端末内のみ）でき、選択中はライブ更新と自動スクロールを一時停止します。貼り付けは編集メニューの「貼り付け」、キーパレットの貼り付けボタン、直接入力キーボードの ⌘V から使え、複数行は tmux bracketed paste で安全に入力します。接続が切れている間は端末の上に状態を表示します。

## iPhone・iPad へのインストール手順 (Xcode)
1. `ios/Config/Local.xcconfig` を作り、ご自身の Team ID（10 文字）を書きます。このファイルは git に入りません。
   ```
   DEVELOPMENT_TEAM = <Team ID>
   ```
   無料の個人用 Apple ID でもインストールできます。Xcode の **Settings → Accounts** で Apple ID を追加し、**Manage Certificates** で Apple Development 証明書を作ると、次のコマンドの `OU` に Team ID が出ます。
   ```sh
   security find-certificate -c "Apple Development" -p | openssl x509 -noout -subject
   ```
   アプリの bundle ID は `dev.operon.remote.<Team ID>` です。変えるときは、同じファイルに `PRODUCT_BUNDLE_IDENTIFIER = <ID>` を加えます。**Signing & Capabilities** の画面で Team を選ぶと、共有するプロジェクトファイルに書き込まれるので使いません。
2. Xcode で `ios/OperonRemote.xcodeproj` を開きます。
3. iPhone または iPad を USB または Wi-Fi で接続し、上部の実行先デバイスにその端末を選んで **▶ (Run)** を押します。
4. Mac 側の [Operon](../README.md) で **設定 → リモート接続** を開き、リレー URL（例: `https://operon-remote-relay.<subdomain>.workers.dev`）とデプロイトークン（`RELAY_DEPLOY_TOKEN` と同じ値）を保存します。**ペアリング QR を表示** を押し、端末のアプリから QR コードをスキャンします。

## 起動しても真っ黒なままのとき
終了したアプリをデバッガ（`debugserver`）がつかんだままになると、iOS は次の起動を始められず、ログも出ないまま画面が真っ黒になります。Xcode の Run は、起動の前と終了の後に `scripts/ios-clear-stuck.py` でこれを自動で片付けます。記録は `~/Library/Logs/operon-ios-clear-stuck.log` に残り、片付かないときは「iPhone を再起動してください」と通知します。手で実行するには次のようにします。
```sh
python3 scripts/ios-clear-stuck.py
```

## テスト・ビルドコマンド
```sh
cd ios/OperonRemoteKit && swift test
cd ios && xcodegen generate && xcodebuild -project OperonRemote.xcodeproj -scheme OperonRemote -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```
