# Operon Remote for iOS

Mac版 Operon と Zero-Knowledge E2EE（P-256 ECDH / ECDSA + HKDF-SHA256 + AES-256-GCM）で接続するネイティブ SwiftUI iPhone アプリです。

## 主な機能
- **ネイティブQRスキャナー**: Mac側の「ペアリング開始」で表示される `#pair=...` QRコードをカメラで即スキャン。
- **オーナーログイン対応**: `X-Operon-Client: native` でサインインし、`Authorization: Bearer` セッショントークンと P-256 デバイス署名鍵を iOS Keychain (`AfterFirstUnlockThisDeviceOnly`) に安全保存。
- **Face ID / パスコードロック**: アプリ復帰時の生体認証ロックをトグルで有効化可能。
- **セッション操作 & ライブターミナル**: 承認待ち通知バナー、プロンプト送信、`y/n/Esc/Ctrl+C` クイック承認、フル操作時のライブ端末入力・リサイズ対応。

## iPhoneへのインストール手順 (Xcode)
1. Xcode で `ios/OperonRemote.xcodeproj` を開きます。
2. 左ペインの `OperonRemote` → **Signing & Capabilities** → **Team** でご自身の Apple ID を選択します（無料の個人用 Apple ID でも実機インストール可能です）。
3. iPhone を USB または Wi-Fi で接続し、上部の実行先デバイスに自分の iPhone を選んで **▶ (Run)** を押します。
4. Mac側 [Operon](../README.md) の **設定 → リモート接続** でリレーURL（例: `https://operon-remote-relay.<subdomain>.workers.dev`）と `RELAY_DEPLOY_TOKEN` を設定し、**ペアリング開始** を押して iPhone アプリから QRコードをスキャンします。

## テスト・ビルドコマンド
```sh
cd ios/OperonRemoteKit && swift test
cd ios && xcodegen generate && xcodebuild -project OperonRemote.xcodeproj -scheme OperonRemote -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```
