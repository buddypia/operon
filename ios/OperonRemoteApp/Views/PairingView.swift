import SwiftUI

struct PairingView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @State private var pairUri: String = ""
    @State private var deviceName: String = UIDevice.current.name

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 8) {
                        Image(systemName: "lock.shield")
                            .foregroundStyle(OperonPalette.success)
                        Text("Zero-Knowledge E2EE")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(OperonPalette.success)
                    }
                    Text("Mac側の Operon で **設定 → リモート接続** を開き、**ペアリング QR を表示** を押して表示されたQRコードを読み取るか、リンクを貼り付けてください。")
                        .font(.subheadline)
                        .foregroundStyle(OperonPalette.textMuted)
                }
                .operonCard()

                Button {
                    manager.showingScanner = true
                } label: {
                    Label("QRコードをスキャンして接続", systemImage: "qrcode.viewfinder")
                        .font(.headline)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 14)
                }
                .buttonStyle(.borderedProminent)
                .tint(OperonPalette.accent)

                VStack(alignment: .leading, spacing: 12) {
                    Text("またはリンクを手動入力")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(OperonPalette.text)

                    TextField("https://...workers.dev/#pair=...", text: $pairUri, axis: .vertical)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.caption.monospaced())
                        .padding(10)
                        .background(OperonPalette.bgWindow)
                        .overlay(
                            RoundedRectangle(cornerRadius: 8)
                                .stroke(OperonPalette.border, lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 8))

                    TextField("デバイス名 (例: iPhone)", text: $deviceName)
                        .padding(10)
                        .background(OperonPalette.bgWindow)
                        .overlay(
                            RoundedRectangle(cornerRadius: 8)
                                .stroke(OperonPalette.border, lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 8))

                    Button {
                        manager.pairFromUri(pairUri, deviceName: deviceName)
                    } label: {
                        Text("リンクでE2EEペアリング")
                            .fontWeight(.semibold)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 10)
                    }
                    .buttonStyle(.bordered)
                    .tint(OperonPalette.accent)
                    .disabled(pairUri.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                .operonCard()

                if case .checkingAuth = manager.phase {
                    statusBanner("認証状態を確認しています…", color: OperonPalette.warning)
                } else if case .connecting = manager.phase {
                    statusBanner(manager.phase.label, color: OperonPalette.warning)
                } else if case .error(let msg) = manager.phase {
                    statusBanner(msg, color: OperonPalette.danger)
                } else if case .revoked(let reason) = manager.phase {
                    statusBanner("接続が取り消されました: \(reason)", color: OperonPalette.danger)
                }
            }
            .padding()
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle("Operon Remote")
    }

    private func statusBanner(_ message: String, color: Color) -> some View {
        Text(message)
            .font(.footnote)
            .foregroundStyle(color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .operonCard(borderColor: color.opacity(0.6))
    }
}
