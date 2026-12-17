import OperonRemoteKit
import SwiftUI

struct TerminalView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @AppStorage("operon.terminal_font_size") private var fontSize: Double = 11.5
    @State private var rawInput: String = ""

    private var activeSession: RemoteSessionEntry? {
        manager.sessions.first(where: { $0.id == manager.selectedSessionId })
    }

    var body: some View {
        VStack(spacing: 10) {
            HStack {
                Text(activeSession.map { "\($0.name) (\($0.agent))" } ?? "セッションを選択してください")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(OperonPalette.textMuted)
                    .lineLimit(1)
                Spacer()
                Stepper("", value: $fontSize, in: 9...18, step: 1)
                    .labelsHidden()
                if let activeSession {
                    Button("80×24") {
                        manager.resizeTerminal(cols: 80, rows: 24, sessionId: activeSession.id)
                    }
                    .font(.caption)
                    .buttonStyle(.bordered)
                    .tint(OperonPalette.textMuted)
                }
            }
            .padding(.horizontal)
            .padding(.top, 8)

            ScrollView([.horizontal, .vertical]) {
                Text(manager.liveTerminalText.isEmpty ? "(出力待機中…)" : manager.liveTerminalText)
                    .font(.system(size: fontSize, design: .monospaced))
                    .foregroundStyle(OperonPalette.fgTerminal)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                    .padding(10)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(OperonPalette.bgTerminal)
            .overlay(
                RoundedRectangle(cornerRadius: 10)
                    .stroke(OperonPalette.border, lineWidth: 1)
            )
            .clipShape(RoundedRectangle(cornerRadius: 10))
            .padding(.horizontal)

            if let activeSession, manager.permissionMode.allowsFullControl {
                VStack(spacing: 8) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            keyBtn("Esc", data: "\u{001B}", sessionId: activeSession.id)
                            keyBtn("Tab", data: "\t", sessionId: activeSession.id)
                            keyBtn("↑", data: "\u{001B}[A", sessionId: activeSession.id)
                            keyBtn("↓", data: "\u{001B}[B", sessionId: activeSession.id)
                            keyBtn("Enter", data: "\r", sessionId: activeSession.id)
                            keyBtn("BS", data: "\u{007F}", sessionId: activeSession.id)
                            keyBtn("Ctrl+C", data: "\u{0003}", sessionId: activeSession.id, tint: OperonPalette.danger)
                        }
                    }

                    HStack(spacing: 8) {
                        TextField("生キー入力を送信…", text: $rawInput)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .font(.system(.callout, design: .monospaced))
                            .submitLabel(.send)
                            .onSubmit {
                                manager.sendRawInput(rawInput, sessionId: activeSession.id)
                                rawInput = ""
                            }
                            .padding(10)
                            .background(OperonPalette.bgCard)
                            .overlay(
                                RoundedRectangle(cornerRadius: 8)
                                    .stroke(OperonPalette.border, lineWidth: 1)
                            )
                            .clipShape(RoundedRectangle(cornerRadius: 8))

                        Button("送信") {
                            manager.sendRawInput(rawInput, sessionId: activeSession.id)
                            rawInput = ""
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.accent)
                        .disabled(rawInput.isEmpty)
                    }
                }
                .padding(.horizontal)
                .padding(.bottom, 10)
            } else {
                Text("任意のキー入力には Mac 側で「フル操作」権限が必要です。")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                    .padding(.bottom, 10)
            }
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle("ターミナル")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            if let sid = activeSession?.id {
                manager.subscribeTerminal(sessionId: sid)
            }
        }
        .onDisappear {
            manager.unsubscribeTerminal()
        }
    }

    private func keyBtn(_ title: String, data: String, sessionId: String, tint: Color = OperonPalette.textMuted) -> some View {
        Button(title) {
            manager.sendRawInput(data, sessionId: sessionId)
        }
        .font(.caption.monospaced().weight(.semibold))
        .buttonStyle(.bordered)
        .tint(tint)
    }
}
