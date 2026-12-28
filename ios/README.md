# Operon Remote for iOS

Mac 版 Operon と Zero-Knowledge E2EE（P-256 ECDH / ECDSA + HKDF-SHA256 + AES-256-GCM）で接続する iPhone・iPad 用の SwiftUI アプリです。

## 主な機能
- **ネイティブQRスキャナー**: Mac側の「ペアリング QR を表示」で表示される `#pair=...` QRコードをカメラで即スキャン。
- **オーナーログイン対応**: `X-Operon-Client: native` でサインインし、`Authorization: Bearer` セッショントークンと P-256 デバイス署名鍵を iOS Keychain (`AfterFirstUnlockThisDeviceOnly`) に安全保存。
- **Face ID / パスコードロック**: アプリ復帰時の生体認証ロックをトグルで有効化可能。
- **グループ → プロジェクト → セッション**: Mac のセッション列と同じ順で移動。フル操作ではグループ作成・プロジェクト追加・新しいセッション（ターミナル／各エージェント）の開始も可能。
- **公式 CLI アイコンとプラン・使用量**: 会話画面のバブル・空画面・モデル選択シート・クォータプール表示まで各 CLI の公式アイコンを使います。ホーム上部の「プラン」ストリップと詳細シート（アカウント切り替えタブ、5h/7d 枠・バケットの残量バーとリセット時刻、クレジット／追加利用／API 費用、5h/24h/7d/実行中のトークン集計テーブル）で Mac と同じ情報を確認でき、新しいセッションの起動行・モデル選択シートでも各 CLI の残量・トークン目安を見て起動先を選べます。更新ボタンは「閲覧のみ」権限でも実行でき、ローカルのフォルダパスや API キー環境変数名は送信されません。
- **セッション一覧**　Mac で設定したアイコンと色、ピン、未読、作業時間を表示します。左の矢印で開閉し、名前で詳細を開きます。「要対応」「実行中」「アイドル」と CLI アイコンを複数選ぶと、該当する行だけが開きます。「クリア」で元の開閉状態に戻ります。
- **切り替え**　同じプロジェクト内では横にスクロールできるタブ、別のプロジェクトへは「切り替え」の検索を使います。入力中の文章はセッションごとにメモリに残ります。幅の広い iPad では、会話の横に一覧を表示できます。
- **表示領域の調整**　⌘ ボタンでショートカットと矢印キーを開閉できます。iPhone の横向きやアクセシビリティ用の文字サイズでは最初は閉じています。タブが隠れているときも画面上部のセッション名から切り替えられます。
- **互換性**　以前の Mac 版からはアイコンなどが届かないため、標準のマークを表示します。カスタム画像は 36 × 36 ピクセルのプレビューです。送信サイズの上限に近いときはセッションを優先し、プレビューなどを省きます。
- **セッションのアーカイブ**　フル操作では、セッションの行を左へスワイプし「アーカイブ」を選ぶと、一覧から外れて Mac 側のタブも閉じます。セッション自体は動き続けます。「ピン留め中」と表示されたら先に Mac でピンを外してください。プロジェクト画面の「アーカイブ済み」から左にスワイプして「一覧に戻す」を選ぶと、Mac 側のタブも開きます。
- **スラッシュコマンドのショートカットと検索**: セッション画面の入力欄の上に、そのセッションの CLI でよく使う専用・頻出コマンドを並べます（Antigravity CLI `agy`: `/swarm` `/goal` `/teamwork` `/plan` `/grill-me` `/boost` `/compact` `/resume` `/clear` `/model` `/usage` ほか、Claude Code: `/resume` `/rewind` `/clear` `/compact` `/context` `/model` `/usage` `/plan` `/review` `/effort` `/fast` `/tasks` `/branch` `/fork` `/memory` ほか、Codex: `/plan` `/review` `/diff` `/resume` `/new` `/compact` `/model` `/permissions` `/status` `/mention` `/agent` `/fork` ほか、OpenCode: `/undo` `/redo` `/timeline` `/agent` `/sessions` `/new` `/compact` `/models` `/review` `/share` `/export` ほか、Grok Build: `/plan` `/review` `/diff` `/resume` `/clear` `/compact` `/model` `/permissions` `/status` ほか）。左端に固定した検索 `/` ボタン・入力欄左の `/` ボタン・メニューから、カテゴリ絞り込み・キーワード検索・最近使った履歴付きのコマンド一覧シートを開けます。引数が必要なコマンドは入力欄に `"/コマンド "` を挿入し（既存の下書きを保持）、一覧から選ぶコマンドは送信後にターミナル表示へ切り替わります。会話を消す `/clear` `/new` は送信前に確認します。
- **矢印と Enter**: 右手の親指が届く右下に、エージェント表示でもターミナル表示でも同じ位置で固定しています。横に流れるキーバーから探す必要はなく、矢印は長押しで連続入力できます。「対話と承認」の権限では ↑ ↓ と Enter だけが出ます。
- **ライブターミナル**: カラー表示、最新行への自動追従、再接続後の自動再購読。末尾の空行を取り除いて最新出力をすぐに表示し、素のターミナルセッションは自動でターミナル表示で開きます。行の折り返しがオフのときは、CLI のライブ更新やスクロール中でも横スクロール位置を保持します。代替スクリーン（Claude Code など）では上下の引っ張り操作とフローティングの ↑ / ↓ / 最新へボタンで CLI 側の履歴をスクロールできます。端末をタップするとキーを押した瞬間に送信するキーボードが開き、キーバーには選択肢の切り替えで使う `Space` を先頭に置き、`⇧⏎`（改行）・`Del`・`Ctrl`・`Alt`・`Esc`・`Tab`・`⇧Tab`・`^O`・`^T`・`^L`・`^U`・`^B`・`^G`・`^R`・`^D`・`^X`・`^Z`・`@`・`/`・`?`・`|`・`~`・`-`・`y`・`n` やハードウェアキーボード（`Shift+Enter`・`⌘V` 貼り付けを含む）にも対応。`Space` はエージェント表示および「対話と承認」権限のキー列にも並びます。日本語や長文は下のテキスト欄から Enter 付きで送信。ターミナル出力・エージェント会話・承認プロンプト・差分では iOS 標準の範囲選択ハンドルで任意の範囲を選んでコピー（60 秒自動消去・端末内のみ）でき、選択中はライブ更新と自動スクロールを一時停止します。貼り付けは編集メニューの「貼り付け」、ツールバーメニュー、キーバーおよび入力欄の貼り付けボタン、直接入力キーボードの ⌘V から使え、複数行は tmux bracketed paste で安全に入力します。⌫・Del・PgUp/PgDn は長押しで連続入力、メニューの「出力をコピー」で表示中の出力全体をコピーでき、接続が切れている間は端末の上に状態を表示します。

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
