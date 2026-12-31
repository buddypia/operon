import LocalAuthentication
import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @State private var confirmForget = false
    @State private var lockErrorMessage: String?

    private var biometricLockBinding: Binding<Bool> {
        Binding(
            get: { manager.biometricLockEnabled },
            set: { newValue in
                updateBiometricLock(enabled: newValue)
            }
        )
    }

    var body: some View {
        List {
            Section("接続情報（E2EE）") {
                infoRow("ステータス", value: manager.phase.label)
                infoRow("ホスト Mac", value: manager.pairedHost?.hostName ?? "-")
                infoRow("操作権限", value: manager.permissionMode.displayLabel)
                infoRow("リレー URL", value: manager.pairedHost?.relayOrigin ?? "-")
                infoRow("チャンネル ID", value: manager.pairedHost.map { String($0.channelId.prefix(16)) + "…" } ?? "-")
            }
            .listRowBackground(OperonPalette.bgCard)

            Section("この端末の鍵（iOS Keychain）") {
                infoRow("端末 ID", value: manager.identity?.clientId ?? "-")
                if let allowHash = manager.identity?.allowHash {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("許可ハッシュ")
                            .font(.caption)
                            .foregroundStyle(OperonPalette.textMuted)
                        Text(allowHash)
                            .font(.caption2.monospaced())
                            .foregroundStyle(OperonPalette.text)
                            .textSelection(.enabled)
                    }
                }
            }
            .listRowBackground(OperonPalette.bgCard)

            Section("セキュリティ") {
                Toggle("Face ID / パスコードロック", isOn: biometricLockBinding)
                    .tint(OperonPalette.accent)
            }
            .listRowBackground(OperonPalette.bgCard)

            Section {
                if manager.authRequired {
                    Button("リレーからサインアウト") {
                        manager.signOutOwner()
                    }
                }

                Button("ペアリング情報を削除", role: .destructive) {
                    confirmForget = true
                }
            }
            .listRowBackground(OperonPalette.bgCard)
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
            Text("この端末に保存されているホスト情報のみ削除します。再接続するには Mac の新しい QR コードを読み取ってください。")
        }
        .alert(
            "ロック設定を変更できません",
            isPresented: Binding(
                get: { lockErrorMessage != nil },
                set: { if !$0 { lockErrorMessage = nil } }
            )
        ) {
            Button("OK", role: .cancel) {
                lockErrorMessage = nil
            }
        } message: {
            Text(lockErrorMessage ?? "")
        }
    }

    private func updateBiometricLock(enabled: Bool) {
        let context = LAContext()
        var authError: NSError?
        if enabled {
            guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authError) else {
                lockErrorMessage = authError?.localizedDescription
                    ?? String(localized: "デバイス認証を利用できません。iOS の「設定」でパスコードまたは Face ID を有効にしてください。")
                return
            }
            if !manager.setBiometricLockEnabled(true) {
                lockErrorMessage = String(localized: "ロック設定を保存できませんでした。")
            }
            return
        }

        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authError) else {
            lockErrorMessage = authError?.localizedDescription
                ?? String(localized: "デバイス認証を利用できないため、ロックを解除できません。")
            return
        }
        context.evaluatePolicy(
            .deviceOwnerAuthentication,
            localizedReason: String(localized: "Face ID / パスコードロックを解除するために認証してください。")
        ) { success, err in
            Task { @MainActor in
                if success {
                    if !manager.setBiometricLockEnabled(false) {
                        lockErrorMessage = String(localized: "ロック設定を保存できませんでした。")
                    }
                } else if let err {
                    lockErrorMessage = err.localizedDescription
                }
            }
        }
    }

    private func infoRow(_ label: LocalizedStringKey, value: String) -> some View {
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
