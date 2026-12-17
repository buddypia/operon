import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @AppStorage("operon.biometric_lock") private var biometricLockEnabled: Bool = false
    @State private var confirmForget = false

    var body: some View {
        List {
            Section("接続情報 (E2EE)") {
                infoRow("ステータス", value: manager.phase.label)
                infoRow("ホストMac", value: manager.pairedHost?.hostName ?? "-")
                infoRow("権限モード", value: manager.permissionMode.displayLabel)
                infoRow("リレーURL", value: manager.pairedHost?.relayOrigin ?? "-")
                infoRow("チャンネルID", value: manager.pairedHost.map { String($0.channelId.prefix(16)) + "…" } ?? "-")
            }

            Section("デバイス鍵 (iOS Keychain)") {
                infoRow("Client ID", value: manager.identity?.clientId ?? "-")
                if let allowHash = manager.identity?.allowHash {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Allow Hash")
                            .font(.caption)
                            .foregroundStyle(OperonPalette.textMuted)
                        Text(allowHash)
                            .font(.caption2.monospaced())
                            .foregroundStyle(OperonPalette.text)
                            .textSelection(.enabled)
                    }
                }
            }

            Section("セキュリティ") {
                Toggle("Face ID / パスコードロック", isOn: $biometricLockEnabled)
                    .tint(OperonPalette.accent)
            }

            Section {
                if manager.authRequired {
                    Button("リレーからサインアウト") {
                        manager.signOutOwner()
                    }
                    .foregroundStyle(OperonPalette.warning)
                }

                Button("ペアリング情報を削除", role: .destructive) {
                    confirmForget = true
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .navigationTitle("設定")
        .alert("ペアリング情報を削除しますか？", isPresented: $confirmForget) {
            Button("削除", role: .destructive) {
                manager.forgetPairedHost()
            }
            Button("キャンセル", role: .cancel) {}
        } message: {
            Text("このiPhoneに保存されているホスト情報のみ削除します。再接続するにはMacから新しいQRコードをスキャンしてください。")
        }
    }

    private func infoRow(_ label: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
            Text(value)
                .font(.caption.monospaced())
                .foregroundStyle(OperonPalette.text)
                .textSelection(.enabled)
        }
    }
}
