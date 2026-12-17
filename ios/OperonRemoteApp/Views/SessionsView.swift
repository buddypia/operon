import OperonRemoteKit
import SwiftUI

struct SessionsView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let onOpenTerminal: () -> Void
    @State private var promptText: String = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                connectionHeaderCard

                if manager.waitingSessionsCount > 0 {
                    HStack(spacing: 10) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(OperonPalette.warning)
                        Text("\(manager.waitingSessionsCount) 件のセッションが承認または入力待ちです")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(OperonPalette.warning)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .operonCard(borderColor: OperonPalette.warning.opacity(0.6))
                }

                if manager.sessions.isEmpty {
                    Text("実行中のエージェントセッションはありません。")
                        .font(.subheadline)
                        .foregroundStyle(OperonPalette.textMuted)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .operonCard()
                } else {
                    VStack(spacing: 10) {
                        ForEach(manager.sessions) { session in
                            sessionRow(session)
                        }
                    }
                }

                if let active = manager.sessions.first(where: { $0.id == manager.selectedSessionId }) {
                    sessionDetailCard(active)
                }

                if let cmdErr = manager.lastCommandError {
                    Text(cmdErr)
                        .font(.footnote)
                        .foregroundStyle(OperonPalette.danger)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .operonCard(borderColor: OperonPalette.danger.opacity(0.6))
                }
            }
            .padding()
        }
        .refreshable {
            manager.refreshSnapshot()
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle(manager.pairedHost?.hostName ?? "Operon")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    manager.refreshSnapshot()
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .disabled(!manager.phase.isOnline)
            }
        }
    }

    private var connectionHeaderCard: some View {
        HStack {
            Circle()
                .fill(statusDotColor)
                .frame(width: 10, height: 10)
            VStack(alignment: .leading, spacing: 2) {
                Text(manager.phase.label)
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(OperonPalette.text)
                Text("権限モード: \(manager.permissionMode.displayLabel)")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
            }
            Spacer()
            Text("E2EE")
                .font(.caption2.weight(.bold))
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(OperonPalette.success.opacity(0.16))
                .foregroundStyle(OperonPalette.success)
                .clipShape(Capsule())
        }
        .operonCard()
    }

    private var statusDotColor: Color {
        switch manager.phase {
        case .online:
            return OperonPalette.success
        case .checkingAuth, .connecting, .reconnecting:
            return OperonPalette.warning
        case .error, .revoked:
            return OperonPalette.danger
        case .offline:
            return OperonPalette.textMuted
        }
    }

    private func sessionRow(_ session: RemoteSessionEntry) -> some View {
        let isSelected = session.id == manager.selectedSessionId
        return Button {
            manager.selectSession(session.id)
        } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(session.name)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(OperonPalette.text)
                        .lineLimit(1)
                    let pct = session.context_percent.map { " · ctx \($0)%" } ?? ""
                    let branch = session.branch.map { " (\($0))" } ?? ""
                    Text("\(manager.projectName(for: session.project_id)) · \(session.agent)\(branch)\(pct)")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                        .lineLimit(1)
                }
                Spacer()
                Text(session.state)
                    .font(.caption2.weight(.bold))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(OperonPalette.stateColor(for: session.state).opacity(0.18))
                    .foregroundStyle(OperonPalette.stateColor(for: session.state))
                    .clipShape(Capsule())
            }
            .operonCard(borderColor: isSelected ? OperonPalette.accent : OperonPalette.border)
        }
        .buttonStyle(.plain)
    }

    private func sessionDetailCard(_ active: RemoteSessionEntry) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(active.name)
                        .font(.headline)
                        .foregroundStyle(OperonPalette.text)
                    Text("\(active.agent) · \(active.state)")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                }
                Spacer()
                Button {
                    manager.subscribeTerminal(sessionId: active.id)
                    onOpenTerminal()
                } label: {
                    Label("ターミナル", systemImage: "terminal")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.bordered)
                .tint(OperonPalette.accent)
            }

            if let preview = manager.sessionDetail?.preview {
                VStack(alignment: .leading, spacing: 6) {
                    if let user = preview.user, !user.isEmpty {
                        Text("User: \(user)")
                            .font(.caption)
                            .foregroundStyle(OperonPalette.info)
                    }
                    if let assistant = preview.assistant, !assistant.isEmpty {
                        Text("Assistant: \(assistant)")
                            .font(.caption)
                            .foregroundStyle(OperonPalette.text)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(OperonPalette.bgElevated)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }

            ScrollView(.horizontal) {
                Text(manager.sessionDetail?.tail ?? "読み込み中…")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(OperonPalette.fgTerminal)
                    .textSelection(.enabled)
            }
            .frame(maxWidth: .infinity, minHeight: 110, maxHeight: 220, alignment: .topLeading)
            .padding(10)
            .background(OperonPalette.bgTerminal)
            .clipShape(RoundedRectangle(cornerRadius: 8))

            if let diff = manager.sessionDetail?.diffSummary, !diff.isEmpty {
                DisclosureGroup("Git diff 要約") {
                    ScrollView(.horizontal) {
                        Text(diff)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(OperonPalette.fgTerminal)
                    }
                    .padding(8)
                    .background(OperonPalette.bgTerminal)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                }
                .font(.caption.weight(.semibold))
                .foregroundStyle(OperonPalette.textMuted)
            }

            if manager.permissionMode.allowsChatAndApprove {
                VStack(alignment: .leading, spacing: 10) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            quickActionButton("承認 (y)", tint: OperonPalette.success) {
                                manager.sendApproval(.approve, sessionId: active.id)
                            }
                            quickActionButton("拒否 (n)", tint: OperonPalette.danger) {
                                manager.sendApproval(.deny, sessionId: active.id)
                            }
                            quickActionButton("Enter", tint: OperonPalette.textMuted) {
                                manager.sendApproval(.enter, sessionId: active.id)
                            }
                            quickActionButton("Esc", tint: OperonPalette.textMuted) {
                                manager.sendApproval(.escape, sessionId: active.id)
                            }
                            quickActionButton("Ctrl+C", tint: OperonPalette.danger) {
                                manager.sendApproval(.ctrlC, sessionId: active.id)
                            }
                        }
                    }

                    HStack(alignment: .bottom, spacing: 8) {
                        TextField("エージェントへ指示を送信…", text: $promptText, axis: .vertical)
                            .lineLimit(1...4)
                            .padding(10)
                            .background(OperonPalette.bgWindow)
                            .overlay(
                                RoundedRectangle(cornerRadius: 8)
                                    .stroke(OperonPalette.border, lineWidth: 1)
                            )
                            .clipShape(RoundedRectangle(cornerRadius: 8))

                        Button {
                            manager.sendPrompt(promptText, sessionId: active.id)
                            promptText = ""
                        } label: {
                            Image(systemName: "paperplane.fill")
                                .padding(10)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.accent)
                        .disabled(promptText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            } else {
                Text("現在 Mac ホスト側で「読み取り専用」モードが有効です。")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
            }
        }
        .operonCard()
    }

    private func quickActionButton(_ title: String, tint: Color, action: @escaping () -> Void) -> some View {
        Button(title, action: action)
            .font(.caption.weight(.semibold))
            .buttonStyle(.bordered)
            .tint(tint)
    }
}
