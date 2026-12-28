import OperonRemoteKit
import SwiftUI
import UIKit

enum SessionViewMode: String, CaseIterable, Identifiable {
    case agent
    case terminal

    var id: String { rawValue }

    var label: String {
        switch self {
        case .agent: return "エージェント"
        case .terminal: return "ターミナル"
        }
    }
}

/// One session's hybrid remote controller: structured CLI agent view (conversation,
/// approval/choice action cards, quick actions) by default, with 1-tap switching
/// to the live ANSI raw terminal and a cross-project session switcher.
struct SessionView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.verticalSizeClass) private var heightClass
    @Environment(\.horizontalSizeClass) private var widthClass
    @Environment(\.dynamicTypeSize) private var typeSize
    let sessionId: String

    @AppStorage("operon.session_view_mode") private var viewModeRaw: String = SessionViewMode.agent.rawValue
    @AppStorage("operon.terminal_font_size") private var fontSize: Double = 11
    @AppStorage("operon.terminal_wrap") private var wrapLines: Bool = false
    @State private var follow = true
    @State private var agentFollow = true
    @State private var altScrolledUp = false
    @State private var terminalScrollTracker = TerminalScrollTracker()
    @State private var agentScrollTracker = TerminalScrollTracker()
    @State private var keyboardActive = false
    @State private var shortcutsOverride: Bool?
    @State private var ctrl = false
    @State private var alt = false
    @State private var composer = ""
    @FocusState private var composerFocused: Bool
    @State private var showingDetail = false
    @State private var showingSwitcher = false
    @State private var confirmStop = false
    @State private var confirmRestart = false
    @State private var pinchBase: Double?
    @State private var keyTaps = 0
    @State private var copiedToast: String?
    @State private var confirmSlash: SlashCommand?

    private var session: RemoteSessionEntry? { manager.session(sessionId) }
    private var compactKeyboard: Bool { heightClass == .compact && (keyboardActive || composerFocused) }
    private var typingOnPhone: Bool { composerFocused && (widthClass == .compact || heightClass == .compact) }
    private var shortcutsVisible: Bool {
        shortcutsOverride ?? (heightClass != .compact && !typeSize.isAccessibilitySize)
    }
    private var lines: [[TerminalSpan]] {
        manager.terminalSessionId == sessionId ? manager.terminalLines : []
    }
    private var digest: AgentDigest? {
        manager.terminalSessionId == sessionId ? manager.terminalDigest : nil
    }
    private var isPlainTerminal: Bool {
        session?.agent == "terminal" || session?.agent == "existing terminal"
    }
    private var activeViewMode: SessionViewMode {
        isPlainTerminal ? .terminal : viewMode.wrappedValue
    }
    private var isAlternateScreen: Bool {
        manager.terminalSessionId == sessionId && manager.terminalAlternateScreen
    }
    private var canRemoteScroll: Bool {
        isAlternateScreen && manager.permissionMode.allowsChatAndApprove && manager.phase.isOnline
    }
    private var viewMode: Binding<SessionViewMode> {
        Binding(
            get: { SessionViewMode(rawValue: viewModeRaw) ?? .agent },
            set: { newValue in
                viewModeRaw = newValue.rawValue
                if newValue == .agent { keyboardActive = false }
            }
        )
    }

    private let quickPresets: [(title: String, prompt: String)] = [
        ("続けて", "続けてください。"),
        ("テスト実行", "テストを実行して結果を教えてください。"),
        ("変更を要約", "ここまでの変更内容を簡潔に要約してください。"),
    ]

    var body: some View {
        VStack(spacing: 0) {
            statusBanner
            if heightClass != .compact && (widthClass == .regular || (!keyboardActive && !composerFocused)), let session {
                let tabs = manager.sessions(inProject: session.project_id)
                if tabs.count > 1 && !manager.isArchived(sessionId) {
                    SessionTabs(sessions: tabs, current: sessionId, select: switchTo)
                }
            }
            if !compactKeyboard { modeBar }
            if activeViewMode == .agent {
                agentView
                agentControls
            } else {
                if let prompt = digest?.pendingPrompt {
                    compactPromptBanner(prompt)
                }
                terminal
                terminalControls
            }
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle(session?.name ?? "セッション")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { toolbar }
        .overlay(alignment: .top) {
            if let copiedToast {
                Label(copiedToast, systemImage: "checkmark")
                    .font(.caption.weight(.semibold))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .background(OperonPalette.bgElevated, in: Capsule())
                    .foregroundStyle(OperonPalette.text)
                    .padding(.top, 52)
                    .allowsHitTesting(false)
                    .transition(.opacity)
                    .task(id: copiedToast) {
                        try? await Task.sleep(nanoseconds: 2_200_000_000)
                        if !Task.isCancelled { self.copiedToast = nil }
                    }
            }
        }
        .sheet(isPresented: $showingDetail) {
            SessionDetailSheet(sessionId: sessionId)
        }
        .sheet(isPresented: $showingSwitcher) {
            QuickSessionSwitcherSheet(currentSessionId: sessionId) { otherId in
                switchTo(otherId)
            }
        }
        .alert("セッションを停止しますか？", isPresented: $confirmStop) {
            Button("停止", role: .destructive) {
                manager.stopSession(sessionId)
            }
            Button("キャンセル", role: .cancel) {}
        } message: {
            Text("Mac 上の tmux プロセスを終了します。作業ディレクトリのファイルは保持されます。")
        }
        .alert("セッションを再起動しますか？", isPresented: $confirmRestart) {
            Button("再起動") {
                manager.restartSession(sessionId)
            }
            Button("キャンセル", role: .cancel) {}
        } message: {
            Text("停止・失敗状態のセッションを Mac 側で再起動します。")
        }
        .confirmationDialog(
            "\(confirmSlash?.command ?? "") を送信しますか？",
            isPresented: Binding(
                get: { confirmSlash != nil },
                set: { if !$0 { confirmSlash = nil } }
            ),
            titleVisibility: .visible,
            presenting: confirmSlash
        ) { command in
            Button("送信", role: .destructive) { sendSlash(command) }
            Button("キャンセル", role: .cancel) {}
        } message: { _ in
            Text("現在の会話がリセットされます。")
        }
        .onAppear {
            composer = router.drafts[sessionId] ?? ""
            subscribeIfKnown()
        }
        .onChange(of: manager.sessions) { _, _ in
            if manager.subscribedSessionId != sessionId { subscribeIfKnown() }
        }
        .onChange(of: manager.phase.isOnline) { _, online in
            if !online {
                keyboardActive = false
            } else if manager.subscribedSessionId != sessionId {
                // The session could have been opened offline. The next
                // snapshot may be identical to the one already on screen.
                subscribeIfKnown()
            }
        }
        .onChange(of: composer) { _, text in
            router.drafts[sessionId] = text.isEmpty ? nil : text
        }
        .onDisappear {
            keyboardActive = false
            manager.unsubscribeTerminal(sessionId: sessionId)
        }
    }

    private func subscribeIfKnown() {
        guard manager.session(sessionId) != nil, manager.phase.isOnline else { return }
        manager.subscribeTerminal(sessionId: sessionId)
    }

    /// Copies text to iOS clipboard with a 60-second expiration and local-only
    /// flag so sensitive terminal output is never synced over Handoff.
    private func copyExpiring(_ text: String, label: String = "コピーしました（60秒後に自動消去）") {
        let expiration = Date().addingTimeInterval(60)
        UIPasteboard.general.setItems(
            [[UIPasteboard.typeAutomatic: text]],
            options: [
                .expirationDate: expiration,
                .localOnly: true,
            ]
        )
        copiedToast = label
    }

    // MARK: Mode selector

    private var modeBar: some View {
        HStack(spacing: 8) {
            if isPlainTerminal {
                Label("ターミナル", systemImage: "terminal")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(OperonPalette.text)
                Spacer()
            } else {
                Picker("表示モード", selection: viewMode) {
                    ForEach(SessionViewMode.allCases) { mode in
                        Text(mode.label).tag(mode)
                    }
                }
                .pickerStyle(.segmented)
            }

            if manager.permissionMode.allowsChatAndApprove && !typingOnPhone {
                Button {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.2)) {
                        shortcutsOverride = !shortcutsVisible
                    }
                } label: {
                    Image(systemName: "command")
                        .font(.body.weight(.semibold))
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(shortcutsVisible ? OperonPalette.accent : OperonPalette.textMuted)
                .accessibilityLabel(shortcutsVisible ? "ショートカットを隠す" : "ショートカットを表示")
            }

            if !isPlainTerminal && digest?.pendingPrompt != nil && activeViewMode == .terminal {
                Button {
                    viewMode.wrappedValue = .agent
                } label: {
                    Label("承認", systemImage: "exclamationmark.circle.fill")
                        .font(.caption.weight(.bold))
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .tint(OperonPalette.warning)
            }
        }
        .padding(.horizontal, 10)
        .frame(minHeight: 44)
        .background(OperonPalette.bgCard)
    }

    // MARK: Connection and command status

    @ViewBuilder
    private var statusBanner: some View {
        if !manager.phase.isOnline {
            HStack(spacing: 8) {
                switch manager.phase {
                case .checkingAuth, .connecting, .reconnecting:
                    ProgressView().controlSize(.small)
                default:
                    Image(systemName: "wifi.slash")
                }
                Text(manager.phase.label)
                    .lineLimit(2)
                Spacer(minLength: 0)
            }
            .font(.caption)
            .foregroundStyle(OperonPalette.warning)
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(OperonPalette.warning.opacity(0.14), ignoresSafeAreaEdges: [])
            .background(OperonPalette.bgTerminal)
        } else if let error = manager.lastCommandError {
            Text(error)
                .font(.caption)
                .lineLimit(2)
                .foregroundStyle(OperonPalette.danger)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(OperonPalette.danger.opacity(0.14), ignoresSafeAreaEdges: [])
                .background(OperonPalette.bgTerminal)
        }
    }

    // MARK: Structured Agent View

    private var agentView: some View {
        GeometryReader { viewport in
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 12) {
                        if let prompt = digest?.pendingPrompt {
                            pendingPromptCard(prompt)
                        }

                        if let activity = digest?.activityLine, !activity.isEmpty {
                            HStack(spacing: 8) {
                                ProgressView().controlSize(.small)
                                Text(activity)
                                    .font(.caption)
                                    .foregroundStyle(OperonPalette.info)
                                    .lineLimit(2)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(OperonPalette.info.opacity(0.12))
                            .clipShape(RoundedRectangle(cornerRadius: 10))
                        }

                        let messages = digest?.messages ?? []
                        if messages.isEmpty && digest?.pendingPrompt == nil {
                            emptyAgentPlaceholder
                        } else {
                            ForEach(Array(messages.enumerated()), id: \.offset) { _, msg in
                                messageBubble(msg)
                            }
                        }

                        Color.clear.frame(height: 1).id("agent-bottom")
                    }
                    .background(
                        GeometryReader { geo in
                            let frame = geo.frame(in: .named("agentScroll"))
                            Color.clear.preference(
                                key: TerminalScrollEdgesKey.self,
                                value: TerminalScrollEdges.quantized(top: frame.minY, bottom: frame.maxY)
                            )
                        }
                    )
                    .padding(12)
                }
                .coordinateSpace(name: "agentScroll")
                .background(OperonPalette.bgWindow)
                .scrollDismissesKeyboard(.interactively)
                .simultaneousGesture(
                    DragGesture(minimumDistance: 12).onChanged { value in
                        if value.translation.height > abs(value.translation.width) {
                            agentFollow = false
                        }
                    }
                )
                .onPreferenceChange(TerminalScrollEdgesKey.self) { edges in
                    guard let edges else { return }
                    switch agentScrollTracker.evaluate(
                        topMinY: Double(edges.top),
                        bottomMaxY: Double(edges.bottom),
                        viewportHeight: Double(viewport.size.height),
                        padding: 12,
                        alternateScreen: false,
                        isFollowing: agentFollow,
                        now: Date()
                    ) {
                    case .pauseFollow:
                        agentFollow = false
                    case .resumeFollow:
                        agentFollow = true
                    case .remoteScroll, .none:
                        break
                    }
                }
                .onChange(of: digest) { _, _ in
                    if agentFollow { scrollAgentToBottom(proxy) }
                }
                .onChange(of: agentFollow) { _, following in
                    if following { scrollAgentToBottom(proxy, animated: true) }
                }
                .onAppear {
                    if agentFollow { scrollAgentToBottom(proxy) }
                }
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if !agentFollow {
                Button {
                    agentFollow = true
                } label: {
                    Label("最新へ", systemImage: "arrow.down.to.line")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.borderedProminent)
                .tint(OperonPalette.accent)
                .padding(10)
            }
        }
    }

    private func scrollAgentToBottom(_ proxy: ScrollViewProxy, animated: Bool = false) {
        let perform = {
            if animated && !reduceMotion {
                withAnimation(.easeOut(duration: 0.15)) {
                    proxy.scrollTo("agent-bottom", anchor: .bottom)
                }
            } else {
                proxy.scrollTo("agent-bottom", anchor: .bottom)
            }
        }
        perform()
        DispatchQueue.main.async {
            if agentFollow { perform() }
        }
    }

    private var emptyAgentPlaceholder: some View {
        VStack(alignment: .leading, spacing: 10) {
            if session?.agent == "terminal" {
                Label("通常のターミナルセッションです", systemImage: "terminal")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(OperonPalette.text)
                Text("シェル操作は「ターミナル」タブで直接入力できます。")
                    .font(.footnote)
                    .foregroundStyle(OperonPalette.textMuted)
            } else {
                Label(
                    lines.isEmpty ? "出力を読み込んでいます…" : "構造化できる会話・承認プロンプトはまだありません",
                    systemImage: "sparkles"
                )
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(OperonPalette.text)
                Text("エージェントへ指示を送信するか、「ターミナル」タブで生出力を確認できます。")
                    .font(.footnote)
                    .foregroundStyle(OperonPalette.textMuted)
            }
            Button {
                viewMode.wrappedValue = .terminal
            } label: {
                Label("ターミナル表示に切り替え", systemImage: "terminal")
                    .font(.caption.weight(.semibold))
            }
            .buttonStyle(.bordered)
            .tint(OperonPalette.accent)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(OperonPalette.bgCard)
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func messageBubble(_ message: AgentMessage) -> some View {
        let isUser = message.role == "user"
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Label(
                    isUser ? "あなた" : agentLabel(session?.agent ?? "agent"),
                    systemImage: isUser ? "person.fill" : "sparkles"
                )
                .font(.caption.weight(.bold))
                .foregroundStyle(isUser ? OperonPalette.accent : OperonPalette.info)
                Spacer()
                Button {
                    copyExpiring(message.text)
                } label: {
                    Image(systemName: "doc.on.doc")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.textMuted)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("メッセージをコピー")
            }
            Text(message.text)
                .font(.callout)
                .foregroundStyle(OperonPalette.text)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(12)
        .background(isUser ? OperonPalette.accent.opacity(0.12) : OperonPalette.bgCard)
        .overlay(
            RoundedRectangle(cornerRadius: 12)
                .stroke(
                    isUser ? OperonPalette.accent.opacity(0.3) : OperonPalette.bgElevated,
                    lineWidth: 1
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func pendingPromptCard(_ prompt: PendingPrompt) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(OperonPalette.warning)
                Text("承認・選択待ち")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(OperonPalette.warning)
                Spacer()
            }

            Text(prompt.title)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(OperonPalette.text)

            if let detail = prompt.detail, !detail.isEmpty {
                ScrollView(.horizontal, showsIndicators: true) {
                    Text(detail)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(OperonPalette.fgTerminal)
                        .textSelection(.enabled)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(OperonPalette.bgTerminal)
                .clipShape(RoundedRectangle(cornerRadius: 8))
            }

            if manager.permissionMode.allowsChatAndApprove {
                VStack(spacing: 8) {
                    ForEach(prompt.options) { option in
                        Button {
                            keyTaps += 1
                            manager.sendPromptOption(option, sessionId: sessionId)
                        } label: {
                            HStack {
                                Text("\(option.index).")
                                    .font(.caption.monospaced().weight(.bold))
                                Text(option.label)
                                    .font(.subheadline.weight(.semibold))
                                    .multilineTextAlignment(.leading)
                                Spacer()
                                if option.selected {
                                    Image(systemName: "checkmark.circle.fill")
                                        .font(.caption)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.vertical, 4)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(promptOptionTint(option))
                        .disabled(!manager.phase.isOnline)
                    }
                }
            } else {
                Text("応答するには Mac 側で「対話と承認」以上の権限が必要です。")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
            }
        }
        .padding(12)
        .background(OperonPalette.warning.opacity(0.08))
        .overlay(
            RoundedRectangle(cornerRadius: 12)
                .stroke(OperonPalette.warning.opacity(0.45), lineWidth: 1.5)
        )
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func compactPromptBanner(_ prompt: PendingPrompt) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(OperonPalette.warning)
                Text(prompt.title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(OperonPalette.text)
                    .lineLimit(1)
                Spacer()
            }
            if manager.permissionMode.allowsChatAndApprove, !prompt.options.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(prompt.options) { option in
                            Button("\(option.index). \(option.label)") {
                                keyTaps += 1
                                manager.sendPromptOption(option, sessionId: sessionId)
                            }
                            .font(.caption.weight(.semibold))
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                            .tint(promptOptionTint(option))
                            .disabled(!manager.phase.isOnline)
                        }
                    }
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(OperonPalette.warning.opacity(0.12))
    }

    private func promptOptionTint(_ option: PromptOption) -> Color {
        let lower = option.label.lowercased()
        if lower.hasPrefix("no") || lower.contains("拒否") || lower.contains("deny") || lower.contains("cancel") {
            return OperonPalette.danger
        }
        if option.index == 1 || option.selected {
            return OperonPalette.success
        }
        return OperonPalette.accent
    }

    // MARK: Agent Controls (Quick actions + presets + prompt composer)

    /// Keep the conversation visible above the software keyboard. Text input
    /// and terminal key capture each have their own keyboard mode.
    private var promptComposer: some View {
        HStack(spacing: 8) {
            TextField("エージェントへ指示を送信…", text: $composer, axis: .vertical)
                .focused($composerFocused)
                .lineLimit(1...(heightClass == .compact ? 2 : 4))
                .padding(8)
                .frame(minHeight: 44)
                .background(OperonPalette.bgWindow, in: RoundedRectangle(cornerRadius: 8))
            Button {
                manager.sendPrompt(composer, sessionId: sessionId)
                composer = ""
            } label: {
                Image(systemName: "paperplane.fill").frame(width: 34, height: 34)
            }
            .buttonStyle(.borderedProminent)
            .tint(OperonPalette.accent)
            .foregroundStyle(OperonPalette.bgWindow)
            .disabled(!manager.phase.isOnline || composer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .accessibilityLabel("指示を送信")
        }
    }

    @ViewBuilder
    private var agentControls: some View {
        if manager.permissionMode.allowsChatAndApprove {
            VStack(spacing: 6) {
                if !typingOnPhone && shortcutsVisible {
                    slashCommandBar
                    keyRow {
                        HStack(spacing: 6) {
                            approval("Esc", .escape, OperonPalette.textMuted)
                            approval("中断 (^C)", .ctrlC, OperonPalette.danger)
                            approval("モード切替 (⇧Tab)", .backTab, OperonPalette.accent)
                        }
                        HStack(spacing: 6) {
                            Button {
                                showingDetail = true
                            } label: {
                                Label("差分", systemImage: "doc.text.magnifyingglass")
                                    .font(.caption.weight(.semibold))
                            }
                            .buttonStyle(.bordered)
                            .tint(OperonPalette.info)

                            ForEach(quickPresets, id: \.title) { preset in
                                Button(preset.title) {
                                    keyTaps += 1
                                    manager.sendPrompt(preset.prompt, sessionId: sessionId)
                                }
                                .font(.caption.weight(.semibold))
                                .buttonStyle(.bordered)
                                .tint(OperonPalette.textMuted)
                            }
                        }
                    }
                }

                promptComposer
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 8)
            .background(OperonPalette.bgCard)
        } else {
            Text("Mac 側で「読み取り専用」モードが有効です。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
                .padding(10)
        }
    }

    // MARK: Raw Terminal Output

    private var terminal: some View {
        GeometryReader { viewport in
            ScrollViewReader { proxy in
                ScrollView(wrapLines ? .vertical : [.horizontal, .vertical]) {
                    ZStack(alignment: .topLeading) {
                        if !wrapLines {
                            Text(attributed(TerminalText.widestLine(lines)))
                                .lineLimit(1)
                                .fixedSize()
                                .hidden()
                                .accessibilityHidden(true)
                        }
                        LazyVStack(alignment: .leading, spacing: 0) {
                            if lines.isEmpty {
                                Text(session == nil ? "セッションを準備しています…" : "(出力待機中…)")
                                    .foregroundStyle(OperonPalette.textMuted)
                            }
                            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                                Text(attributed(line))
                                    .lineLimit(wrapLines ? nil : 1)
                                    .fixedSize(horizontal: !wrapLines, vertical: true)
                                    .frame(maxWidth: wrapLines ? .infinity : nil, alignment: .leading)
                            }
                            Color.clear.frame(width: 1, height: 1).id("bottom")
                        }
                        .frame(
                            minWidth: max(0, viewport.size.width - 16),
                            maxWidth: wrapLines ? max(0, viewport.size.width - 16) : nil,
                            alignment: .leading
                        )
                        .background(
                            GeometryReader { geo in
                                let frame = geo.frame(in: .named("terminalScroll"))
                                Color.clear.preference(
                                    key: TerminalScrollEdgesKey.self,
                                    value: TerminalScrollEdges.quantized(top: frame.minY, bottom: frame.maxY)
                                )
                            }
                        )
                    }
                    .foregroundStyle(OperonPalette.fgTerminal)
                    .textSelection(.enabled)
                    .padding(8)
                }
                .coordinateSpace(name: "terminalScroll")
                .scrollBounceBehavior(.always, axes: .vertical)
                .onPreferenceChange(TerminalScrollEdgesKey.self) { edges in
                    guard let edges else { return }
                    switch terminalScrollTracker.evaluate(
                        topMinY: Double(edges.top),
                        bottomMaxY: Double(edges.bottom),
                        viewportHeight: Double(viewport.size.height),
                        padding: 8,
                        alternateScreen: isAlternateScreen,
                        isFollowing: follow,
                        now: Date()
                    ) {
                    case .pauseFollow:
                        follow = false
                    case .resumeFollow:
                        follow = true
                    case .remoteScroll(let notches):
                        if canRemoteScroll {
                            if notches > 0 {
                                follow = false
                                altScrolledUp = true
                            }
                            manager.scrollTerminal(lines: notches, sessionId: sessionId)
                        }
                    case .none:
                        break
                    }
                }
                .onChange(of: manager.terminalLines) { _, _ in
                    if follow { scrollTerminalToBottom(proxy) }
                }
                .onChange(of: manager.terminalSessionId) { _, _ in
                    if follow { scrollTerminalToBottom(proxy) }
                }
                .onChange(of: follow) { _, following in
                    if following { scrollTerminalToBottom(proxy, animated: true) }
                }
                .onAppear {
                    if follow { scrollTerminalToBottom(proxy) }
                }
            }
        }
        .font(.system(size: fontSize, design: .monospaced))
        .background(OperonPalette.bgTerminal)
        .simultaneousGesture(
            DragGesture(minimumDistance: 12).onChanged { value in
                if value.translation.height > abs(value.translation.width) { follow = false }
            }
        )
        .simultaneousGesture(
            MagnificationGesture()
                .onChanged { scale in
                    let base = pinchBase ?? fontSize
                    pinchBase = base
                    fontSize = min(20, max(6, base * scale))
                }
                .onEnded { _ in pinchBase = nil }
        )
        .onTapGesture {
            if manager.permissionMode.allowsFullControl {
                composerFocused = false
                keyboardActive = true
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if canRemoteScroll {
                VStack(alignment: .trailing, spacing: 6) {
                    HStack(spacing: 6) {
                        Button {
                            follow = false
                            altScrolledUp = true
                            manager.scrollTerminal(lines: 5, sessionId: sessionId)
                        } label: {
                            Image(systemName: "arrow.up")
                                .font(.caption.weight(.semibold))
                                .frame(width: 30, height: 30)
                        }
                        .buttonRepeatBehavior(.enabled)
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.bgElevated)
                        .foregroundStyle(OperonPalette.text)
                        .accessibilityLabel("上へスクロール")

                        Button {
                            manager.scrollTerminal(lines: -5, sessionId: sessionId)
                        } label: {
                            Image(systemName: "arrow.down")
                                .font(.caption.weight(.semibold))
                                .frame(width: 30, height: 30)
                        }
                        .buttonRepeatBehavior(.enabled)
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.bgElevated)
                        .foregroundStyle(OperonPalette.text)
                        .accessibilityLabel("下へスクロール")
                    }
                    if !follow || altScrolledUp {
                        Button {
                            follow = true
                            altScrolledUp = false
                            manager.scrollTerminal(lines: -50, sessionId: sessionId)
                        } label: {
                            Label("最新へ", systemImage: "arrow.down.to.line")
                                .font(.caption.weight(.semibold))
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.accent)
                    }
                }
                .padding(10)
            } else if !follow {
                Button {
                    follow = true
                } label: {
                    Label("最新へ", systemImage: "arrow.down.to.line")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.borderedProminent)
                .tint(OperonPalette.accent)
                .padding(10)
            }
        }
    }

    private func scrollTerminalToBottom(_ proxy: ScrollViewProxy, animated: Bool = false) {
        let perform = {
            if animated && !reduceMotion {
                withAnimation(.easeOut(duration: 0.15)) {
                    proxy.scrollTo("bottom", anchor: .bottomLeading)
                }
            } else {
                proxy.scrollTo("bottom", anchor: .bottomLeading)
            }
        }
        perform()
        DispatchQueue.main.async {
            if follow { perform() }
        }
    }

    private func attributed(_ line: [TerminalSpan]) -> AttributedString {
        var result = AttributedString()
        if line.isEmpty { return AttributedString(" ") }
        for span in line {
            var piece = AttributedString(span.text)
            let style = span.style
            var fg = style.foreground.map(terminalColor) ?? OperonPalette.fgTerminal
            var bg = style.background.map(terminalColor)
            if style.inverse {
                let swapped = bg ?? OperonPalette.bgTerminal
                bg = fg
                fg = swapped
            }
            piece.foregroundColor = style.dim ? fg.opacity(0.6) : fg
            if let bg { piece.backgroundColor = bg }
            if style.bold {
                piece.font = .system(size: fontSize, weight: .bold, design: .monospaced)
            }
            if style.underline { piece.underlineStyle = .single }
            result += piece
        }
        return result
    }

    // MARK: Raw Terminal Input

    @ViewBuilder
    private var terminalControls: some View {
        if manager.permissionMode.allowsFullControl {
            VStack(spacing: 6) {
                if !typingOnPhone && shortcutsVisible {
                    if !compactKeyboard { slashCommandBar }
                    keyBar
                }
                if !keyboardActive || !compactKeyboard {
                    HStack(spacing: 8) {
                        Button {
                            if !keyboardActive { composerFocused = false }
                            keyboardActive.toggle()
                        } label: {
                            Image(systemName: keyboardActive ? "keyboard.chevron.compact.down" : "keyboard")
                                .frame(width: 34, height: 34)
                        }
                        .buttonStyle(.bordered)
                        .tint(keyboardActive ? OperonPalette.accent : OperonPalette.textMuted)
                        .accessibilityLabel("直接入力キーボード")
                        .disabled(!manager.phase.isOnline)

                        TextField("テキストを送信（日本語可）", text: $composer, axis: .vertical)
                            .lineLimit(1...(heightClass == .compact ? 2 : 4))
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .padding(8)
                            .background(OperonPalette.bgWindow)
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                            // The raw key capture view cannot compose IME text, so
                            // it must give up the keyboard while this field edits.
                            .focused($composerFocused)
                            .onChange(of: composerFocused) { _, focused in
                                if focused { keyboardActive = false }
                            }

                        Button {
                            guard !composer.isEmpty else { return }
                            manager.sendRawInput(composer + TerminalKeys.enter, sessionId: sessionId)
                            composer = ""
                        } label: {
                            Image(systemName: "paperplane.fill")
                                .frame(width: 34, height: 34)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(OperonPalette.accent)
                        .foregroundStyle(OperonPalette.bgWindow)
                        .disabled(!manager.phase.isOnline || composer.isEmpty)
                        .accessibilityLabel("送信して Enter")
                    }
                }
                TerminalKeyInput(isActive: $keyboardActive) { text in
                    type(text)
                }
                .frame(width: 1, height: 1)
                .opacity(0.01)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(OperonPalette.bgCard)
        } else if manager.permissionMode.allowsChatAndApprove {
            VStack(spacing: 6) {
                if !typingOnPhone && shortcutsVisible {
                    slashCommandBar
                    keyRow {
                        HStack(spacing: 6) {
                            approval("承認", .approve, OperonPalette.success)
                            approval("拒否", .deny, OperonPalette.danger)
                        }
                        HStack(spacing: 6) {
                            approval("Esc", .escape, OperonPalette.textMuted)
                            approval("⇧Tab", .backTab, OperonPalette.textMuted)
                            approval("Ctrl+C", .ctrlC, OperonPalette.danger)
                        }
                    }
                }
                promptComposer
                if !typingOnPhone && shortcutsVisible {
                    Text("自由なキー入力には Mac 側で「フル操作」権限が必要です。")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.textMuted)
                }
            }
            .padding(8)
            .background(OperonPalette.bgCard)
        } else {
            Text("Mac 側で「読み取り専用」モードが有効です。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
                .padding(10)
        }
    }

    /// One-tap slash commands for the session's agent CLI (/resume, /clear…).
    @ViewBuilder
    private var slashCommandBar: some View {
        let commands = SlashCommandCatalog.commands(for: session?.agent ?? "")
        if !commands.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Image(systemName: "command")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.textMuted)
                        .accessibilityHidden(true)
                    ForEach(commands) { command in
                        Button {
                            keyTaps += 1
                            if command.confirms {
                                confirmSlash = command
                            } else {
                                sendSlash(command)
                            }
                        } label: {
                            VStack(spacing: 0) {
                                Text(command.command)
                                    .font(.caption.monospaced().weight(.semibold))
                                Text(command.label)
                                    .font(.system(size: 9))
                                    .foregroundStyle(OperonPalette.textMuted)
                            }
                        }
                        .buttonStyle(.bordered)
                        .tint(command.confirms ? OperonPalette.warning : OperonPalette.info)
                        .accessibilityLabel("\(command.label)（\(command.command)）")
                    }
                }
            }
            .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
            .disabled(!manager.phase.isOnline)
        }
    }

    /// Sends the command with Enter. A command that opens a list switches to
    /// the terminal so the list can be driven with the arrow keys.
    private func sendSlash(_ command: SlashCommand) {
        follow = true
        manager.sendPrompt(command.command, sessionId: sessionId)
        if command.opensPicker { viewMode.wrappedValue = .terminal }
    }

    private var keyBar: some View {
        keyRow {
            HStack(spacing: 6) {
                key("Esc", TerminalKeys.escape)
                key("Tab", TerminalKeys.tab)
                key("⇧Tab", TerminalKeys.backTab)
                key("Home", TerminalKeys.home)
                key("End", TerminalKeys.end)
                key("PgUp", TerminalKeys.pageUp, repeats: true)
                key("PgDn", TerminalKeys.pageDown, repeats: true)
            }
            HStack(spacing: 6) {
                toggleKey("Ctrl", isOn: $ctrl)
                key("^C", "\u{03}", tint: OperonPalette.danger)
                key("⌫", TerminalKeys.backspace, repeats: true)
                PasteButton(payloadType: String.self) { strings in
                    let text = strings.joined(separator: "\n")
                    DispatchQueue.main.async { paste(text) }
                }
                .labelStyle(.iconOnly)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .tint(OperonPalette.bgElevated)
                .accessibilityLabel("クリップボードから貼り付け")
                toggleKey("Alt", isOn: $alt)
                key("^D", "\u{04}")
                key("^R", "\u{12}")
                key("/", "/")
                key("|", "|")
                key("~", "~")
            }
        }
    }

    /// Two scrolling rows of the keys used now and then, beside the ones used
    /// all the time. Every mode of this screen puts them in the same place.
    private func keyRow<Keys: View>(@ViewBuilder _ keys: () -> Keys) -> some View {
        HStack(spacing: 8) {
            ScrollView(.horizontal, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 0) {
                    keys().frame(height: NavigationPad.height / 2)
                }
            }
            NavigationPad(hasSideways: manager.permissionMode.allowsFullControl, press: navigate)
        }
        .frame(height: NavigationPad.height)
        .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
        .disabled(!manager.phase.isOnline)
    }

    private func navigate(_ key: NavigationPad.Key) {
        keyTaps += 1
        guard !manager.permissionMode.allowsFullControl else {
            switch key {
            case .up: type(TerminalKeys.up)
            case .down: type(TerminalKeys.down)
            case .left: type(TerminalKeys.left)
            case .right: type(TerminalKeys.right)
            case .enter: type(TerminalKeys.enter)
            }
            return
        }
        follow = true
        switch key {
        case .up: manager.sendApproval(.up, sessionId: sessionId)
        case .down: manager.sendApproval(.down, sessionId: sessionId)
        case .enter: manager.sendApproval(.enter, sessionId: sessionId)
        case .left, .right: break
        }
    }

    private func paste(_ text: String) {
        follow = true
        manager.sendRawInput(TerminalKeys.pasted(text), sessionId: sessionId)
    }

    private func type(_ text: String) {
        let data = TerminalKeys.modified(text, ctrl: ctrl, alt: alt)
        ctrl = false
        alt = false
        follow = true
        manager.sendRawInput(data, sessionId: sessionId)
    }

    private func key(
        _ title: String,
        _ data: String,
        tint: Color = OperonPalette.textMuted,
        repeats: Bool = false
    ) -> some View {
        Button(title) {
            keyTaps += 1
            type(data)
        }
        .buttonRepeatBehavior(repeats ? .enabled : .disabled)
        .font(.caption.monospaced().weight(.semibold))
        .buttonStyle(.bordered)
        .tint(tint)
    }

    private func toggleKey(_ title: String, isOn: Binding<Bool>) -> some View {
        Button(title) {
            keyTaps += 1
            isOn.wrappedValue.toggle()
        }
        .font(.caption.monospaced().weight(.semibold))
        .buttonStyle(.borderedProminent)
        .tint(isOn.wrappedValue ? OperonPalette.accent : OperonPalette.bgElevated)
    }

    private func approval(_ title: String, _ action: ApprovalAction, _ tint: Color) -> some View {
        Button(title) {
            keyTaps += 1
            follow = true
            manager.sendApproval(action, sessionId: sessionId)
        }
        .font(.caption.weight(.semibold))
        .buttonStyle(.bordered)
        .tint(tint)
    }

    // MARK: Toolbar

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            Button {
                showingSwitcher = true
            } label: {
                HStack(spacing: 9) {
                    if let session {
                        SessionMark(session: session, size: 24)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(session?.name ?? "セッション")
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(OperonPalette.text)
                        if let session {
                            Text("\(agentLabel(session.agent)) · \(session.stateLabel)")
                                .font(.caption2)
                                .foregroundStyle(OperonPalette.bucketColor(session.bucket))
                        }
                    }
                    .lineLimit(1)
                    Image(systemName: "chevron.down")
                        .font(.caption2.weight(.bold))
                        .foregroundStyle(OperonPalette.textMuted)
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel("セッションを切り替え")
            .accessibilityValue(session?.name ?? "")
        }
        if composerFocused || (keyboardActive && compactKeyboard) {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    composerFocused = false
                    keyboardActive = false
                } label: {
                    Label("キーボードを閉じる", systemImage: "keyboard.chevron.compact.down")
                }
            }
        }
        ToolbarItem(placement: .topBarTrailing) {
            Menu {
                Button {
                    showingSwitcher = true
                } label: {
                    Label("開いているセッションを切り替え", systemImage: "rectangle.stack")
                }
                Button {
                    showingDetail = true
                } label: {
                    Label("会話と差分", systemImage: "doc.text.magnifyingglass")
                }
                Button {
                    copyExpiring(TerminalText.plain(lines))
                } label: {
                    Label("出力をコピー（60秒消去）", systemImage: "doc.on.doc")
                }
                .disabled(lines.isEmpty)
                Toggle(isOn: $wrapLines) {
                    Label("行を折り返す", systemImage: "text.word.spacing")
                }
                Button {
                    fontSize = min(20, fontSize + 1)
                } label: {
                    Label("文字を大きく", systemImage: "plus.magnifyingglass")
                }
                Button {
                    fontSize = max(6, fontSize - 1)
                } label: {
                    Label("文字を小さく", systemImage: "minus.magnifyingglass")
                }
                if session != nil, manager.phase.isOnline, manager.permissionMode.allowsFullControl {
                    Divider()
                    if manager.isArchived(sessionId) {
                        Button {
                            manager.setArchived(false, sessionId: sessionId)
                        } label: {
                            Label("一覧に戻す", systemImage: "tray.and.arrow.up")
                        }
                    } else if session?.pinned == true {
                        Label("ピン留め中", systemImage: "pin.fill")
                    } else {
                        Button {
                            manager.setArchived(true, sessionId: sessionId) { result in
                                if case .success = result, router.path.last == .session(sessionId) {
                                    router.path.removeLast()
                                }
                            }
                        } label: {
                            Label("アーカイブ", systemImage: "archivebox")
                        }
                    }
                    Button {
                        confirmRestart = true
                    } label: {
                        Label("セッションを再起動", systemImage: "arrow.clockwise")
                    }
                    Button(role: .destructive) {
                        confirmStop = true
                    } label: {
                        Label("セッションを停止", systemImage: "stop.circle")
                    }
                }
            } label: {
                Image(systemName: "ellipsis.circle")
            }
        }
    }

    private func switchTo(_ other: String) {
        guard other != sessionId else { return }
        if let last = router.path.indices.last, router.path[last] == .session(sessionId) {
            router.path[last] = .session(other)
        } else {
            router.open(.session(other))
        }
    }
}

private struct SessionTabs: View {
    @ScaledMetric(relativeTo: .subheadline) private var tabWidth: CGFloat = 205
    let sessions: [RemoteSessionEntry]
    let current: String
    let select: (String) -> Void

    var body: some View {
        ScrollViewReader { scroll in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 3) {
                    ForEach(sessions) { tab in
                        let selected = current == tab.id
                        Button { select(tab.id) } label: {
                            HStack(spacing: 8) {
                                SessionMark(session: tab, size: 20)
                                if tab.pinned { Image(systemName: "pin.fill").font(.caption2) }
                                Text(tab.name)
                                    .font(.subheadline.weight(selected ? .semibold : .regular))
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                            }
                            .padding(.horizontal, 10)
                            .frame(maxWidth: tabWidth, minHeight: 44)
                            .foregroundStyle(selected ? OperonPalette.text : OperonPalette.textMuted)
                            .background(selected ? OperonPalette.rowSelected : .clear)
                            .overlay(alignment: .bottom) {
                                if selected { Rectangle().fill(OperonPalette.accent).frame(height: 2) }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(tab.name)、\(agentLabel(tab.agent))、\(tab.stateLabel)")
                        .accessibilityAddTraits(selected ? .isSelected : [])
                        .id(tab.id)
                    }
                }
                .padding(.horizontal, 8)
            }
            .onAppear { scroll.scrollTo(current, anchor: .center) }
            .onChange(of: sessions.map(\.id)) { _, _ in scroll.scrollTo(current, anchor: .center) }
        }
    }
}

/// What the host reads from the session besides its screen: the last
/// exchange and the working tree's diff.
struct SessionDetailSheet: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss
    let sessionId: String

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    let detail = manager.sessionDetail?.sessionId == sessionId ? manager.sessionDetail : nil
                    if let preview = detail?.preview {
                        if let user = preview.user, !user.isEmpty {
                            Text("User: \(user)").foregroundStyle(OperonPalette.info)
                        }
                        if let assistant = preview.assistant, !assistant.isEmpty {
                            Text("Assistant: \(assistant)")
                        }
                    }
                    if let diff = detail?.diffSummary, !diff.isEmpty {
                        Text("Git diff")
                            .font(.headline)
                        ScrollView(.horizontal) {
                            Text(diff)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(OperonPalette.fgTerminal)
                                .textSelection(.enabled)
                        }
                        .padding(8)
                        .background(OperonPalette.bgTerminal)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                    } else if detail != nil {
                        Text("作業ツリーに差分はありません。")
                            .foregroundStyle(OperonPalette.textMuted)
                    } else {
                        ProgressView()
                    }
                }
                .font(.callout)
                .padding()
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .navigationTitle("会話と差分")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .onAppear { manager.selectSession(sessionId) }
    }
}

private struct TerminalScrollEdges: Equatable {
    let top: CGFloat
    let bottom: CGFloat

    static func quantized(top: CGFloat, bottom: CGFloat) -> TerminalScrollEdges {
        TerminalScrollEdges(
            top: (top / 2).rounded() * 2,
            bottom: (bottom / 2).rounded() * 2
        )
    }
}

private struct TerminalScrollEdgesKey: PreferenceKey {
    static var defaultValue: TerminalScrollEdges?

    static func reduce(value: inout TerminalScrollEdges?, nextValue: () -> TerminalScrollEdges?) {
        value = nextValue() ?? value
    }
}
