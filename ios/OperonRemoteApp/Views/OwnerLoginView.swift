import OperonRemoteKit
import SwiftUI

struct OwnerLoginView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let challenge: AuthChallenge

    @State private var password: String = ""
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?

    private var isLocked: Bool { challenge.locked || challenge.misconfigured }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    if isLocked {
                        VStack(alignment: .leading, spacing: 10) {
                            Label("リレーは現在ロックされています（503）", systemImage: "lock.shield.fill")
                                .font(.headline)
                                .foregroundStyle(OperonPalette.danger)
                            Text("本人専用リレーとしてアクセスが停止されています。Mac 側の `relay/` フォルダで `npm run auth:set-password` を実行してオーナーパスワードを設定すると解除されます。")
                                .font(.subheadline)
                                .foregroundStyle(OperonPalette.textMuted)
                            Button("ロック状態を再確認") {
                                manager.recheckLockStatus()
                            }
                            .buttonStyle(.prominentTarget)
                        }
                        .operonCard(borderColor: OperonPalette.danger.opacity(0.6))
                    } else {
                        VStack(alignment: .leading, spacing: 12) {
                            Label("オーナー認証が必要です", systemImage: "person.badge.key.fill")
                                .font(.headline)
                                .foregroundStyle(OperonPalette.textStrong)
                            Text(challenge.relayOrigin)
                                .font(.caption.monospaced())
                                .foregroundStyle(OperonPalette.textMuted)
                            SecureField("オーナーパスワード", text: $password)
                                .textContentType(.password)
                                .submitLabel(.go)
                                .onSubmit {
                                    submitLogin()
                                }
                                .operonField()

                            if let errorMessage {
                                Text(errorMessage)
                                    .font(.footnote)
                                    .foregroundStyle(OperonPalette.danger)
                            }

                            Button {
                                submitLogin()
                            } label: {
                                HStack {
                                    if isSubmitting {
                                        ProgressView()
                                            .tint(OperonPalette.onAccent)
                                    }
                                    Text(isSubmitting ? String(localized: "サインイン中…") : String(localized: "サインイン"))
                                        .fontWeight(.semibold)
                                }
                                .frame(maxWidth: .infinity, minHeight: 36)
                            }
                            .buttonStyle(.prominentTarget)
                            .disabled(isSubmitting || password.isEmpty)
                        }
                        .operonCard()
                    }
                }
                .padding()
            }
            .background(OperonPalette.bgWindow)
            .navigationTitle("リレーにサインイン")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: isLocked ? .confirmationAction : .cancellationAction) {
                    Button(isLocked ? String(localized: "閉じる") : String(localized: "キャンセル")) {
                        password = ""
                        manager.authChallenge = nil
                    }
                }
            }
            .onDisappear {
                password = ""
            }
        }
    }

    private func submitLogin() {
        guard !isSubmitting, !password.isEmpty else { return }
        guard password.count <= RelayAuthClient.maxPasswordLength else {
            errorMessage = String(localized: "パスワードが長すぎます（最大 \(RelayAuthClient.maxPasswordLength) 文字）。")
            password = ""
            return
        }
        isSubmitting = true
        errorMessage = nil
        let submitted = password
        Task {
            do {
                try await manager.submitOwnerLogin(password: submitted)
                password = ""
            } catch {
                password = ""
                errorMessage = error.localizedDescription
            }
            isSubmitting = false
        }
    }
}
