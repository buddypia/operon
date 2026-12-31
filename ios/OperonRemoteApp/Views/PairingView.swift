import SwiftUI

struct PairingView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @State private var pairUri: String = ""
    @State private var deviceName: String = UIDevice.current.name

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 14) {
                    if let mark = UIImage(named: "operon-mark-128.png") {
                        Image(uiImage: mark)
                            .renderingMode(.original)
                            .resizable().scaledToFit().frame(width: 54, height: 54)
                            .accessibilityHidden(true)
                    }
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Mac とペアリング")
                            .font(.title2.bold())
                        Label("エンドツーエンド暗号化", systemImage: "lock.fill")
                            .font(.caption.weight(.medium))
                            .foregroundStyle(OperonPalette.success)
                    }
                }
                .padding(.top, 12)

                Text("Mac の Operon で **設定 › リモート接続** を開き、**モバイルからのリモート接続を有効にする** をオンにして **ペアリング QR を表示** を押します。")
                    .font(.body)
                    .foregroundStyle(OperonPalette.text)
                    .fixedSize(horizontal: false, vertical: true)

                Button {
                    manager.showingScanner = true
                } label: {
                    Label("QR コードを読み取って接続", systemImage: "qrcode.viewfinder")
                        .font(.headline)
                        .frame(maxWidth: .infinity, minHeight: 36)
                }
                .buttonStyle(.prominentTarget)

                VStack(alignment: .leading, spacing: 12) {
                    Text("またはリンクを手動入力")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(OperonPalette.text)

                    TextField("https://...workers.dev/#pair=...", text: $pairUri, axis: .vertical)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.caption.monospaced())
                        .operonField()

                    TextField("端末名（例: iPhone）", text: $deviceName)
                        .operonField()

                    Button {
                        manager.pairFromUri(pairUri, deviceName: deviceName)
                    } label: {
                        Text("リンクで接続")
                            .fontWeight(.semibold)
                            .frame(maxWidth: .infinity, minHeight: 36)
                    }
                    .buttonStyle(.target)
                    .disabled(pairUri.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                .operonCard()

                if case .checkingAuth = manager.phase {
                    statusBanner(String(localized: "認証状態を確認しています…"), color: OperonPalette.warning)
                } else if case .connecting = manager.phase {
                    statusBanner(manager.phase.label, color: OperonPalette.warning)
                } else if case .error(let msg) = manager.phase {
                    statusBanner(msg, color: OperonPalette.danger)
                } else if case .revoked = manager.phase {
                    statusBanner(
                        String(localized: "Mac 側でこの端末の接続が取り消されました。新しい QR コードを読み取って、もう一度ペアリングしてください。"),
                        color: OperonPalette.danger
                    )
                }
            }
            .frame(maxWidth: 520, alignment: .leading)
            .padding()
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(OperonPalette.bgWindow)
        .navigationTitle("Operon Remote")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func statusBanner(_ message: String, color: Color) -> some View {
        Text(message)
            .font(.footnote)
            .foregroundStyle(color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .operonCard(borderColor: color.opacity(0.6))
    }
}
