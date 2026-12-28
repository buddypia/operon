# Screen: automatic session cleanup settings

- **Status**: draft

A single card (「セッションの自動整理」) added to Settings → 「データと復旧」 (`ui_settings_data`), directly below 「データフォルダを表示」 and above the embedding model block.

1. **Heading**: 「セッションの自動整理」.
2. **Summary**: 「一定時間使っていないセッションを自動停止し、古い終了済みセッションの記録を Operon から整理します。ピン留め中・作業中・サーバー稼働中のセッションは対象外で、CLI 本体の会話履歴は残ります。」 (muted).
3. **Idle auto-stop picker**: label 「使っていないセッションを自動停止」, ComboBox (`auto-stop-idle-hours`) with options `オフ`, `1時間`, `6時間`, `12時間`, `24時間` (default), `3日`, `7日`.
4. **Ended auto-prune picker**: label 「終了済みセッションの記録を自動削除」, ComboBox (`auto-prune-ended-days`) with options `オフ`, `1日`, `3日`, `7日` (default), `14日`, `30日`.
5. **Layout & theming**: uses standard `egui::Frame::group(ui.style())` and `egui::ComboBox`, inheriting palette inks and spacing across Dark, Light, and High-Contrast themes in Japanese, English, and Korean.
