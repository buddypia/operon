# Operon Remote for iOS

Mac版 Operon と Zero-Knowledge E2EE（P-256 ECDH / ECDSA + HKDF-SHA256 + AES-256-GCM）で接続するネイティブ SwiftUI iPhone アプリです。

## 主な機能
- **ネイティブQRスキャナー**: Mac側の「ペアリング QR を表示」で表示される `#pair=...` QRコードをカメラで即スキャン。
- **オーナーログイン対応**: `X-Operon-Client: native` でサインインし、`Authorization: Bearer` セッショントークンと P-256 デバイス署名鍵を iOS Keychain (`AfterFirstUnlockThisDeviceOnly`) に安全保存。
- **Face ID / パスコードロック**: アプリ復帰時の生体認証ロックをトグルで有効化可能。
- **グループ → プロジェクト → セッション**: Mac のセッション列と同じ順で移動。フル操作ではグループ作成・プロジェクト追加・新しいセッション（ターミナル／各エージェント）の開始も可能。
- **セッションのアーカイブ**: フル操作では、セッションの行を左へスワイプ（またはセッション画面のメニュー）すると iPhone の一覧から外れると同時に Mac 側のタブも閉じます。セッション自体は動き続け、プロジェクト画面の「アーカイブ済み」から左スワイプで一覧と Mac 側のタブに戻せます。Mac 側でタブを閉じた・開き直した状態も自動で同期されます。
- **スラッシュコマンドのショートカット**: セッション画面の入力欄の上に、そのセッションの CLI でよく使うコマンドを並べ、1 タップで Enter 付きで送信します（Claude Code: `/resume` `/rewind` `/clear` `/compact` `/context` `/model` `/usage`、Codex: `/resume` `/new` `/compact` `/diff` `/review` `/model` `/permissions` `/status`、Gemini CLI: `/resume` `/rewind` `/clear` `/compress` `/restore` `/model` `/stats`、OpenCode: `/sessions` `/undo` `/redo` `/new` `/compact` `/models` `/timeline`）。一覧から選ぶコマンドは送信後にターミナル表示へ切り替わり、矢印キーと Enter で選べます。会話を消す `/clear` `/new` は送信前に確認します。
- **矢印と Enter**: 右手の親指が届く右下に、エージェント表示でもターミナル表示でも同じ位置で固定しています。横に流れるキーバーから探す必要はなく、矢印は長押しで連続入力できます。「対話と承認」の権限では ↑ ↓ と Enter だけが出ます。
- **ライブターミナル**: カラー表示、最新行への自動追従、再接続後の自動再購読。端末をタップするとキーを押した瞬間に送信するキーボードが開き、Ctrl/Alt/Esc/Tab などのキーバーとハードウェアキーボードにも対応。日本語や長文は下のテキスト欄から Enter 付きで送信。キーバーの貼り付けボタンはクリップボードをそのまま入力し、⌫・PgUp/PgDn は長押しで連続入力。メニューの「出力をコピー」で表示中の出力をコピーでき、接続が切れている間は端末の上に状態を表示します。

## iPhoneへのインストール手順 (Xcode)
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
3. iPhone を USB または Wi-Fi で接続し、上部の実行先デバイスに自分の iPhone を選んで **▶ (Run)** を押します。
4. Mac側 [Operon](../README.md) の **設定 → リモート接続** でリレーURL（例: `https://operon-remote-relay.<subdomain>.workers.dev`）とデプロイトークン（`RELAY_DEPLOY_TOKEN` と同じ値）を保存し、**ペアリング QR を表示** を押して iPhone アプリから QRコードをスキャンします。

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
