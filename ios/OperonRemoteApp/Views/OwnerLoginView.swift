import OperonRemoteKit
import SwiftUI

struct OwnerLoginView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let challenge: AuthChallenge

    @State private var password: String = ""
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    if challenge.locked || challenge.misconfigured {
                        VStack(alignment: .leading, spacing: 10) {
                            Label("リレーは現在ロックされています (503)", systemImage: "lock.shield.fill")
                                .font(.headline)
                                .foregroundStyle(OperonPalette.danger)
                            Text("本人専用リレーとしてアクセスが停止されています。Mac側の `relay/` ディレクトリで `npm run auth:set-password` を実行してオーナーパスワードを設定すると解除されます。")
                                .font(.subheadline)
                                .foregroundStyle(OperonPalette.textMuted)
                            Button("ロック状態を再確認") {
                                manager.recheckLockStatus()
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(OperonPalette.accent)
                        }
                        .operonCard(borderColor: OperonPalette.danger.opacity(0.6))
                    } else {
                        VStack(alignment: .leading, spacing: 12) {
                            Label("オーナー認証が必要です", systemImage: "person.badge.key.fill")
                                .font(.headline)
                                .foregroundStyle(OperonPalette.text)
                            Text(challenge.relayOrigin)
                                .font(.caption.monospaced())
                                .foregroundStyle(OperonPalette.textMuted)
                            SecureField("オーナーパスワード", text: $password)
                                .textContentType(.password)
                                .submitLabel(.go)
                                .onSubmit {
                                    submitLogin()
                                }
                                .padding(12)
                                .background(OperonPalette.bgWindow)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 8)
                                        .stroke(OperonPalette.border, lineWidth: 1)
                                )
                                .clipShape(RoundedRectangle(cornerRadius: 8))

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
                                            .tint(.black)
                                    }
                                    Text(isSubmitting ? "サインイン中…" : "サインイン")
                                        .fontWeight(.semibold)
                                }
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(OperonPalette.accent)
                            .disabled(isSubmitting || password.isEmpty)
                        }
                        .operonCard()
                    }
                }
                .padding()
            }
            .background(OperonPalette.bgWindow)
            .navigationTitle("リレー ログイン")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("閉じる") {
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
            errorMessage = "パスワードが長すぎます（最大\(RelayAuthClient.maxPasswordLength)文字）"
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
