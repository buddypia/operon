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
                Toggle("Face ID / パスコードロック", isOn: biometricLockBinding)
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
                    ?? "デバイス認証を利用できません。iOSの「設定」でパスコードまたはFace IDを有効にしてください。"
                return
            }
            if !manager.setBiometricLockEnabled(true) {
                lockErrorMessage = "ロック設定を保存できませんでした。"
            }
            return
        }

        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authError) else {
            lockErrorMessage = authError?.localizedDescription
                ?? "デバイス認証を利用できないため、ロックを解除できません。"
            return
        }
        context.evaluatePolicy(
            .deviceOwnerAuthentication,
            localizedReason: "Face ID / パスコードロックを解除するために認証してください。"
        ) { success, err in
            Task { @MainActor in
                if success {
                    if !manager.setBiometricLockEnabled(false) {
                        lockErrorMessage = "ロック設定を保存できませんでした。"
                    }
                } else if let err {
                    lockErrorMessage = err.localizedDescription
                }
            }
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
