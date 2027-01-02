import OperonRemoteKit
import SwiftUI
import UIKit

private struct FileActionTarget: Identifiable, Equatable {
    let id = UUID()
    let path: String
    let line: Int?
    let fileKind: TerminalFileKind

    var displayTitle: String {
        let base = (path as NSString).lastPathComponent
        let label = base.isEmpty ? path : base
        if let line {
            return "\(label):\(line)"
        }
        return label
    }
}

enum SessionViewMode: String, CaseIterable, Identifiable {
    case agent
    case terminal

    var id: String { rawValue }

    var label: String {
        switch self {
        case .agent: return String(localized: "エージェント")
        case .terminal: return String(localized: "ターミナル")
        }
    }
}

/// One session's hybrid remote controller: structured CLI agent view (conversation,
/// approval/choice action cards, quick actions) by default, with 1-tap switching
/// to the live ANSI raw terminal and a cross-project session switcher.
struct SessionView: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(AppRouter.self) private var router
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.verticalSizeClass) private var heightClass
    @Environment(\.horizontalSizeClass) private var widthClass
    @Environment(\.dynamicTypeSize) private var typeSize
    let sessionId: String

    @AppStorage("operon.session_view_mode") private var viewModeRaw: String = SessionViewMode.agent.rawValue
    @AppStorage("operon.terminal_font_size") private var fontSize: Double = 11
    @AppStorage("operon.terminal_wrap") private var wrapLines: Bool = false
    @State private var follow = true
    @State private var altScrolledUp = false
    @State private var keyboardActive = false
    @State private var radialMenuOpen = false
    @State private var activeToolCard: FloatingToolCard?
    @State private var showAltScrollHint = false
    @State private var dismissedAltHintSessions: Set<String> = []
    @State private var twoFingerScrollActive = false
    @State private var twoFingerScrollDirection: Int16 = 0
    @State private var altHintTask: Task<Void, Never>?
    @State private var ctrl = false
    @State private var alt = false
    @State private var composer = ""
    @FocusState private var composerFocused: Bool
    @State private var showingDetail = false
    @State private var showingSwitcher = false
    @State private var sessionPrompt: SessionPrompt?
    @State private var hasSeenSession = false
    @State private var keyTaps = 0
    @State private var copiedToast: String?
    @State private var confirmSlash: SlashCommand?
    @State private var showingSlashCommands = false
    @State private var terminalSelecting = false
    @State private var clearTerminalSelection = 0
    @State private var showingFilesSheet = false
    @State private var selectedFileTarget: FileActionTarget?
    @State private var previewFileRequest: RemoteFilePreviewRequest?
    @State private var selectedWebURL: URL?

    private var agent: String? { manager.slot(sessionId).agent }
    private var anyKeyboardActive: Bool { composerFocused || keyboardActive }
    private var compactKeyboard: Bool { heightClass == .compact && anyKeyboardActive }
    private var typingOnPhone: Bool { anyKeyboardActive && (widthClass == .compact || heightClass == .compact) }
    private var radialActions: [RadialMenuAction] {
        var items: [RadialMenuAction] = [.dpad, .keys]
        if !SlashCommandCatalog.commands(for: agent ?? "").isEmpty {
            items.append(.slash)
        } else {
            items.append(.detail)
        }
        if activeViewMode == .terminal && manager.permissionMode.allowsFullControl {
            items.append(.directKeyboard)
        } else if !SlashCommandCatalog.commands(for: agent ?? "").isEmpty {
            items.append(.detail)
        }
        items.append(.display)
        return items
    }
    private var hasOutput: Bool {
        manager.terminalSessionId == sessionId && manager.terminalHasOutput
    }
    private var pendingPrompt: PendingPrompt? {
        manager.terminalSessionId == sessionId ? manager.terminalPrompt : nil
    }
    private var isPlainTerminal: Bool {
        agent == "terminal" || agent == "existing terminal"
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

    private static let quickPresets: [(title: String, prompt: String)] = [
        (String(localized: "続けて"), String(localized: "続けてください。")),
        (String(localized: "テスト実行"), String(localized: "テストを実行して結果を教えてください。")),
        (String(localized: "変更を要約"), String(localized: "ここまでの変更内容を簡潔に要約してください。")),
    ]

    var body: some View {
        applyLifecycleHandlers(
            to: applyAlertsAndDialogs(
                to: applySheets(to: mainSessionContent)
            )
        )
    }

    private var mainSessionContent: some View {
        VStack(spacing: 0) {
            statusBanner
            if heightClass != .compact && (widthClass == .regular || !anyKeyboardActive),
               let projectId = manager.slot(sessionId).projectId {
                ProjectTabs(
                    projectId: projectId,
                    current: sessionId,
                    prompt: $sessionPrompt,
                    select: switchTo,
                    onArchived: leaveArchivedSession
                )
            }
            if !compactKeyboard && !typingOnPhone { modeBar }
            if activeViewMode == .agent {
                agentView
                floatingCardArea
                agentControls
            } else {
                if let prompt = pendingPrompt {
                    compactPromptBanner(prompt)
                }
                terminal
                floatingCardArea
                terminalControls
            }
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle(manager.slot(sessionId).name ?? String(localized: "セッション"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { toolbar }
        .overlay(alignment: .bottomTrailing) {
            if radialMenuOpen && !anyKeyboardActive {
                RadialActionOverlay(
                    actions: radialActions,
                    onSelect: handleRadialAction,
                    onDismiss: { setRadialOpen(false) }
                )
            }
        }
        .overlay(alignment: .top) {
            copiedToastOverlay
        }
    }

    @ViewBuilder
    private var copiedToastOverlay: some View {
        if let copiedToast {
            Label(copiedToast, systemImage: "checkmark")
                .font(.caption.weight(.semibold))
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(OperonPalette.control, in: Capsule())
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

    private func applySheets<Content: View>(to content: Content) -> some View {
        content
            .sheet(isPresented: $showingDetail) {
                SessionDetailSheet(sessionId: sessionId)
            }
            .sheet(isPresented: $showingSwitcher) {
                QuickSessionSwitcherSheet(currentSessionId: sessionId) { otherId in
                    switchTo(otherId)
                }
            }
            .sheet(isPresented: $showingSlashCommands) {
                SlashCommandSheet(agent: agent ?? "") { command, insertOnly in
                    handleSlashSelection(command, insertOnly: insertOnly)
                }
            }
            .sheet(isPresented: $showingFilesSheet) {
                SessionFilesSheet(sessionId: sessionId) { entry in
                    showingFilesSheet = false
                    selectedFileTarget = FileActionTarget(
                        path: entry.path,
                        line: nil,
                        fileKind: TerminalFileKind(wireKind: entry.fileKind, path: entry.path)
                    )
                }
            }
            .sheet(item: $previewFileRequest) { req in
                RemoteFilePreviewSheet(request: req)
            }
    }

    private func applyAlertsAndDialogs<Content: View>(to content: Content) -> some View {
        content
            .confirmationDialog(
                selectedFileTarget?.displayTitle ?? String(localized: "ファイル"),
                isPresented: Binding(
                    get: { selectedFileTarget != nil },
                    set: { if !$0 { selectedFileTarget = nil } }
                ),
                titleVisibility: .visible,
                presenting: selectedFileTarget
            ) { target in
                fileActionButtons(for: target)
            } message: { target in
                Text("\(target.fileKind.displayBadge) · \(target.path)")
            }
            .confirmationDialog(
                selectedWebURL?.host ?? String(localized: "リンクを開く"),
                isPresented: Binding(
                    get: { selectedWebURL != nil },
                    set: { if !$0 { selectedWebURL = nil } }
                ),
                titleVisibility: .visible,
                presenting: selectedWebURL
            ) { url in
                Button("ブラウザで開く") {
                    UIApplication.shared.open(url)
                }
                Button("URL をコピー") {
                    copyExpiring(url.absoluteString, label: String(localized: "URL をコピーしました（60 秒後に自動消去）。"))
                }
                Button("キャンセル", role: .cancel) {}
            } message: { url in
                Text(url.absoluteString)
            }
            .sessionPrompts($sessionPrompt) { stopped in
                if stopped == sessionId { leaveEndedSession() }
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
    }

    private func applyLifecycleHandlers<Content: View>(to content: Content) -> some View {
        content
            .onAppear {
                composer = router.drafts[sessionId] ?? ""
                if manager.session(sessionId) != nil {
                    hasSeenSession = true
                }
                subscribeIfKnown()
            }
            .background {
                SessionListWatch { newSessions in
                    if newSessions.contains(where: { $0.id.caseInsensitiveCompare(sessionId) == .orderedSame }) {
                        hasSeenSession = true
                        if manager.subscribedSessionId != sessionId { subscribeIfKnown() }
                    } else if SessionNavigation.sessionEnded(
                        sessionId: sessionId,
                        wasObservedInSnapshot: hasSeenSession,
                        isOnline: manager.phase.isOnline,
                        sessions: newSessions
                    ) {
                        leaveEndedSession()
                    }
                }
            }
            .onChange(of: manager.phase.isOnline) { _, online in
                if !online {
                    keyboardActive = false
                } else if SessionNavigation.sessionEnded(
                    sessionId: sessionId,
                    wasObservedInSnapshot: hasSeenSession,
                    isOnline: true,
                    sessions: manager.sessions
                ) {
                    leaveEndedSession()
                } else if manager.subscribedSessionId != sessionId {
                    // The session could have been opened offline. The next
                    // snapshot may be identical to the one already on screen.
                    subscribeIfKnown()
                }
            }
            .onChange(of: composer) { _, text in
                router.drafts[sessionId] = text.isEmpty ? nil : text
            }
            .onChange(of: sessionId) { _, _ in
                altScrolledUp = false
                radialMenuOpen = false
                activeToolCard = nil
                twoFingerScrollActive = false
                scheduleAltScrollHintIfNeeded()
            }
            .onChange(of: isAlternateScreen) { _, alt in
                if !alt {
                    altScrolledUp = false
                    showAltScrollHint = false
                    altHintTask?.cancel()
                    twoFingerScrollActive = false
                } else {
                    scheduleAltScrollHintIfNeeded()
                }
            }
            .onChange(of: anyKeyboardActive) { _, active in
                if active {
                    radialMenuOpen = false
                    activeToolCard = nil
                }
            }
            .onChange(of: manager.lockGeneration) { _, _ in
                cleanupFileViewingState()
            }
            .onChange(of: sessionPrompt) { _, prompt in
                // The keyboard belongs to the name being typed.
                guard prompt != nil else { return }
                composerFocused = false
                keyboardActive = false
            }
            .onDisappear {
                keyboardActive = false
                radialMenuOpen = false
                activeToolCard = nil
                altHintTask?.cancel()
                cleanupFileViewingState()
                manager.unsubscribeTerminal(sessionId: sessionId)
            }
    }

    private func setRadialOpen(_ open: Bool) {
        if reduceMotion {
            radialMenuOpen = open
        } else {
            withAnimation(.spring(response: 0.25, dampingFraction: 0.8)) {
                radialMenuOpen = open
            }
        }
    }

    private func handleRadialAction(_ action: RadialMenuAction) {
        keyTaps += 1
        setRadialOpen(false)
        switch action {
        case .dpad:
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.2)) {
                activeToolCard = activeToolCard == .dpad ? nil : .dpad
            }
        case .keys:
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.2)) {
                activeToolCard = activeToolCard == .keys ? nil : .keys
            }
        case .slash:
            showingSlashCommands = true
        case .directKeyboard:
            activeToolCard = nil
            composerFocused = false
            keyboardActive = true
        case .detail:
            showingDetail = true
        case .display:
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.2)) {
                activeToolCard = activeToolCard == .display ? nil : .display
            }
        }
    }

    private func scheduleAltScrollHintIfNeeded() {
        altHintTask?.cancel()
        guard isAlternateScreen,
              activeViewMode == .terminal,
              !dismissedAltHintSessions.contains(sessionId)
        else {
            showAltScrollHint = false
            return
        }
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) {
            showAltScrollHint = true
        }
        altHintTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 3_500_000_000)
            guard !Task.isCancelled else { return }
            withAnimation(reduceMotion ? nil : .easeIn(duration: 0.25)) {
                showAltScrollHint = false
            }
        }
    }

    private func subscribeIfKnown() {
        guard manager.session(sessionId) != nil, manager.phase.isOnline else { return }
        manager.subscribeTerminal(sessionId: sessionId)
    }

    private func leaveEndedSession() {
        showingDetail = false
        showingSwitcher = false
        confirmSlash = nil
        sessionPrompt = nil
        composerFocused = false
        keyboardActive = false
        cleanupFileViewingState()
        manager.unsubscribeTerminal(sessionId: sessionId)
        router.leaveSession(sessionId)
    }

    private func leaveArchivedSession(_ archived: String) {
        if archived == sessionId, router.path.last == .session(archived) {
            router.path.removeLast()
        }
    }

    private func cleanupFileViewingState() {
        selectedFileTarget = nil
        selectedWebURL = nil
        showingFilesSheet = false
        previewFileRequest = nil
        RemoteFileTempStorage.purgeAll()
    }

    private func handleTappedLink(_ url: URL) {
        if let parsed = TerminalLinks.parseFileURL(url) {
            selectedFileTarget = FileActionTarget(
                path: parsed.path,
                line: parsed.line,
                fileKind: TerminalFileKind(path: parsed.path)
            )
            return
        }
        if let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" {
            selectedWebURL = url
        }
    }

    private func openPreview(for target: FileActionTarget, mode: RemoteFilePreviewMode) {
        previewFileRequest = RemoteFilePreviewRequest(
            sessionId: sessionId,
            path: target.path,
            line: target.line,
            fileKind: target.fileKind,
            initialMode: mode
        )
    }

    @ViewBuilder
    private func fileActionButtons(for target: FileActionTarget) -> some View {
        switch target.fileKind {
        case .html:
            Button("プレビュー") {
                openPreview(for: target, mode: .preview)
            }
            Button("ソースを表示") {
                openPreview(for: target, mode: .source)
            }
            Button("共有 / Safari") {
                openPreview(for: target, mode: .share)
            }
        case .video, .audio:
            Button("再生") {
                openPreview(for: target, mode: .preview)
            }
            Button("共有 / 外部アプリ") {
                openPreview(for: target, mode: .share)
            }
        case .image:
            Button("プレビュー") {
                openPreview(for: target, mode: .preview)
            }
            Button("共有 / 保存") {
                openPreview(for: target, mode: .share)
            }
        case .pdf:
            Button("プレビュー") {
                openPreview(for: target, mode: .preview)
            }
            Button("共有 / 外部アプリ") {
                openPreview(for: target, mode: .share)
            }
        case .markdown, .code, .other:
            Button("プレビュー") {
                openPreview(for: target, mode: .preview)
            }
            Button("共有") {
                openPreview(for: target, mode: .share)
            }
        }
        Button("パスをコピー") {
            copyExpiring(target.path, label: String(localized: "パスをコピーしました（60 秒後に自動消去）。"))
        }
        Button("キャンセル", role: .cancel) {}
    }

    /// Copies text to iOS clipboard with a 60-second expiration and local-only
    /// flag so sensitive terminal output is never synced over Handoff.
    private func copyExpiring(_ text: String, label: String = String(localized: "コピーしました（60 秒後に自動消去）。")) {
        OperonClipboard.copyExpiring(text)
        copiedToast = label
    }

    private func copyOutput() {
        guard manager.terminalSessionId == sessionId else { return }
        copyExpiring(manager.terminalFrame.plainText)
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

            if !typingOnPhone {
                Button {
                    showingFilesSheet = true
                } label: {
                    Label("ファイル", systemImage: "folder")
                        .font(.caption.weight(.semibold))
                        .pillLabel()
                }
                .buttonStyle(.plain)
                .disabled(!manager.phase.isOnline)
                .accessibilityLabel("セッションファイル一覧")
            }

            if !isPlainTerminal && pendingPrompt != nil && activeViewMode == .terminal {
                Button {
                    viewMode.wrappedValue = .agent
                } label: {
                    Label("承認", systemImage: "exclamationmark.triangle.fill")
                        .font(.caption.weight(.semibold))
                        .pillLabel(fill: OperonPalette.warning, ink: OperonPalette.onAccent)
                }
                .buttonStyle(.plain)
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
        AgentConversation(
            sessionId: sessionId,
            agent: agent,
            onAnswer: { option in
                keyTaps += 1
                manager.sendPromptOption(option, sessionId: sessionId)
            },
            onCopy: { copyExpiring($0) },
            onTapLink: { handleTappedLink($0) },
            onOpenFile: { mention in
                selectedFileTarget = FileActionTarget(
                    path: mention.path,
                    line: mention.line,
                    fileKind: mention.fileKind
                )
            },
            onShowTerminal: { viewMode.wrappedValue = .terminal }
        )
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
                            .buttonStyle(.answer(option))
                            .disabled(!manager.phase.isOnline || option.approvalAction == nil)
                        }
                    }
                }
            }
            if !manager.permissionMode.allowsChatAndApprove {
                Text("応答するには Mac 側で「対話と承認」以上の権限が必要です。")
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(OperonPalette.warning.opacity(0.12))
    }

    // MARK: Floating Tool Cards (opened from Radial Fan Menu)

    @ViewBuilder
    private var floatingCardArea: some View {
        if !anyKeyboardActive, let card = activeToolCard {
            switch card {
            case .dpad:
                FloatingNavigationPadCard(
                    hasSideways: manager.permissionMode.allowsFullControl,
                    canRemoteScroll: canRemoteScroll,
                    isOnline: manager.phase.isOnline,
                    onNavigate: navigate,
                    onQuickKey: { action, _ in
                        keyTaps += 1
                        follow = true
                        if manager.permissionMode.allowsFullControl {
                            switch action {
                            case .space: type(TerminalKeys.space)
                            case .escape: type(TerminalKeys.escape)
                            case .tab: type(TerminalKeys.tab)
                            case .backTab: type(TerminalKeys.backTab)
                            case .ctrlC: type(TerminalKeys.ctrlC)
                            default: manager.sendApproval(action, sessionId: sessionId)
                            }
                        } else {
                            manager.sendApproval(action, sessionId: sessionId)
                        }
                    },
                    onRemoteScroll: { notches in
                        if notches > 0 {
                            follow = false
                            altScrolledUp = true
                        }
                        manager.scrollTerminal(lines: notches, sessionId: sessionId)
                    },
                    onScrollToBottom: {
                        follow = true
                        altScrolledUp = false
                        manager.scrollTerminal(lines: -50, sessionId: sessionId)
                    },
                    onClose: { activeToolCard = nil }
                )
                .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)

            case .keys:
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Label("キー・プリセット", systemImage: "command")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(OperonPalette.text)
                        Spacer()
                        Button {
                            activeToolCard = nil
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .font(.body)
                                .foregroundStyle(OperonPalette.textMuted)
                                .frame(minWidth: 44, minHeight: 44)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("キー一覧を閉じる")
                    }
                    if activeViewMode == .agent {
                        slashCommandBar
                        agentQuickKeysStrip
                    } else if manager.permissionMode.allowsFullControl {
                        slashCommandBar
                        keyBar
                    } else {
                        slashCommandBar
                        chatApproveKeyStrip
                    }
                }
                .padding(10)
                .background(OperonPalette.bgCard)
                .overlay(alignment: .top) {
                    Rectangle().fill(OperonPalette.borderSubtle).frame(height: 1)
                }

            case .display:
                FloatingDisplayCard(
                    fontSize: $fontSize,
                    wrapLines: $wrapLines,
                    hasOutput: hasOutput,
                    canCopy: true,
                    onCopyAll: copyOutput,
                    onOpenDetail: {
                        activeToolCard = nil
                        showingDetail = true
                    },
                    onClose: { activeToolCard = nil }
                )
            }
        }
    }

    private var agentQuickKeysStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    approval("Space", .space)
                    approval("Esc", .escape)
                    approval("中断（^C）", .ctrlC, OperonPalette.danger)
                    approval("モード切替（⇧Tab）", .backTab)
                    approval("Tab", .tab)
                }
                HStack(spacing: 6) {
                    Button {
                        activeToolCard = nil
                        showingDetail = true
                    } label: {
                        Label("会話と差分", systemImage: "doc.text.magnifyingglass")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.target)
                    // A Label beside text buttons is otherwise cut short in this strip.
                    .fixedSize()

                    ForEach(Self.quickPresets, id: \.title) { preset in
                        Button(preset.title) {
                            keyTaps += 1
                            manager.sendPrompt(preset.prompt, sessionId: sessionId)
                        }
                        .font(.caption.weight(.semibold))
                        .buttonStyle(.target)
                    }
                }
            }
        }
        .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
        .disabled(!manager.phase.isOnline)
    }

    private var chatApproveKeyStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    approval("承認", .approve, OperonPalette.success)
                    approval("拒否", .deny, OperonPalette.danger)
                    approval("Space", .space)
                }
                HStack(spacing: 6) {
                    approval("Esc", .escape)
                    approval("Tab", .tab)
                    approval("⇧Tab", .backTab)
                    approval("中断（^C）", .ctrlC, OperonPalette.danger)
                }
            }
        }
        .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
        .disabled(!manager.phase.isOnline)
    }

    // MARK: Agent Controls (Single-row dock + Radial FAB)

    /// Compact single-row composer dock with inline send button and trailing radial FAB.
    private func dockComposer(placeholder: LocalizedStringKey, sendsRaw: Bool) -> some View {
        HStack(spacing: 8) {
            if !SlashCommandCatalog.commands(for: agent ?? "").isEmpty {
                Button {
                    showingSlashCommands = true
                } label: {
                    Text("/")
                        .font(.body.monospaced().weight(.bold))
                }
                .buttonStyle(.target)
                .accessibilityLabel("スラッシュコマンド一覧")
                .disabled(!manager.phase.isOnline)
            } else if sendsRaw {
                Button {
                    composerFocused = false
                    keyboardActive = true
                } label: {
                    Image(systemName: "keyboard")
                }
                .buttonStyle(.target)
                .accessibilityLabel("直接入力キーボード")
                .disabled(!manager.phase.isOnline)
            }

            HStack(spacing: 6) {
                TextField(placeholder, text: $composer, axis: .vertical)
                    .focused($composerFocused)
                    .lineLimit(1...(heightClass == .compact ? 2 : 4))
                    .textInputAutocapitalization(sendsRaw ? .never : .sentences)
                    .autocorrectionDisabled(sendsRaw)
                    .padding(.vertical, 6)
                    .onChange(of: composerFocused) { _, focused in
                        if focused { keyboardActive = false }
                    }

                let canSend = manager.phase.isOnline && (sendsRaw ? !composer.isEmpty : !composer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Button {
                    if sendsRaw {
                        guard !composer.isEmpty else { return }
                        manager.sendRawInput(composer + TerminalKeys.enter, sessionId: sessionId)
                    } else {
                        manager.sendPrompt(composer, sessionId: sessionId)
                    }
                    composer = ""
                } label: {
                    Image(systemName: "paperplane.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .frame(width: 32, height: 32)
                        .foregroundStyle(canSend ? OperonPalette.onAccent : OperonPalette.text)
                        .background(canSend ? OperonPalette.accent : OperonPalette.control, in: Circle())
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!canSend)
                .accessibilityLabel(sendsRaw ? String(localized: "送信して Enter") : String(localized: "指示を送信"))
            }
            .padding(.leading, 10)
            .frame(minHeight: 44)
            .background(OperonPalette.bgWindow, in: RoundedRectangle(cornerRadius: 22))
            .overlay {
                RoundedRectangle(cornerRadius: 22)
                    .strokeBorder(composerFocused ? OperonPalette.accent.opacity(0.6) : OperonPalette.border, lineWidth: 1)
            }

            if !anyKeyboardActive {
                RadialActionFAB(
                    isOpen: radialMenuOpen,
                    hasActiveCard: activeToolCard != nil,
                    toggle: {
                        keyTaps += 1
                        if activeToolCard != nil && !radialMenuOpen {
                            activeToolCard = nil
                        }
                        setRadialOpen(!radialMenuOpen)
                    }
                )
            }
        }
    }

    @ViewBuilder
    private var agentControls: some View {
        if manager.permissionMode.allowsChatAndApprove {
            dockComposer(placeholder: "エージェントへ指示を送信…", sendsRaw: false)
                .padding(.horizontal, 8)
                .padding(.vertical, 6)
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
        TerminalPane(
            sessionId: sessionId,
            placeholder: agent == nil ? String(localized: "セッションを準備しています…") : String(localized: "（出力待機中…）"),
            fontSize: fontSize,
            wrapLines: wrapLines,
            canRemoteScroll: canRemoteScroll,
            follow: $follow,
            isSelecting: $terminalSelecting,
            clearSelectionTrigger: clearTerminalSelection,
            onFontSizeChange: { fontSize = $0 },
            onTapToType: {
                composerFocused = false
                keyboardActive = true
            },
            onCopy: { copyExpiring($0) },
            onPaste: { paste($0) },
            onRemoteScroll: { notches in
                if notches > 0 {
                    follow = false
                    altScrolledUp = true
                }
                manager.scrollTerminal(lines: notches, sessionId: sessionId)
            },
            onTapLink: { handleTappedLink($0) },
            onTwoFingerScrolling: { active, direction in
                twoFingerScrollActive = active
                twoFingerScrollDirection = direction
                if active {
                    showAltScrollHint = false
                }
            }
        )
        .background(OperonPalette.bgTerminal)
        .overlay(alignment: .top) {
            if twoFingerScrollActive {
                let label = twoFingerScrollDirection > 0
                    ? String(localized: "履歴スクロール中 ↑")
                    : (twoFingerScrollDirection < 0 ? String(localized: "履歴スクロール中 ↓") : String(localized: "2 本指スクロール"))
                Text(label)
                    .font(.caption.weight(.semibold))
                    .pillLabel()
                    .padding(.top, 4)
                    .allowsHitTesting(false)
            } else if showAltScrollHint && isAlternateScreen {
                Button {
                    dismissedAltHintSessions.insert(sessionId)
                    altHintTask?.cancel()
                    withAnimation(reduceMotion ? nil : .easeIn(duration: 0.2)) {
                        showAltScrollHint = false
                    }
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "hand.draw")
                        Text(canRemoteScroll ? String(localized: "2 本指で上下スクロール · 1 本指で画面移動") : String(localized: "1 本指で画面移動 · ピンチで文字サイズ"))
                    }
                    .font(.caption.weight(.semibold))
                    .pillLabel()
                }
                .buttonStyle(.plain)
                .padding(.top, 4)
                .transition(.opacity)
            } else if !isAlternateScreen && !follow {
                OlderHistoryButton(sessionId: sessionId)
            }
        }
        .overlay(alignment: .topTrailing) {
            if terminalSelecting {
                Button {
                    clearTerminalSelection += 1
                } label: {
                    Label("選択中 · 解除", systemImage: "xmark.circle.fill")
                        .font(.caption.weight(.semibold))
                        .pillLabel()
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if !terminalSelecting && (!follow || (canRemoteScroll && altScrolledUp)) {
                Button {
                    follow = true
                    if canRemoteScroll {
                        altScrolledUp = false
                        manager.scrollTerminal(lines: -50, sessionId: sessionId)
                    }
                } label: {
                    Label("最新へ", systemImage: "arrow.down.to.line")
                        .font(.caption.weight(.semibold))
                        .pillLabel()
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
            }
        }
    }

    // MARK: Raw Terminal Input

    private var directKeyboardAccessoryBar: some View {
        HStack(spacing: 6) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    key("Esc", TerminalKeys.escape)
                    key("Tab", TerminalKeys.tab)
                    key("⇧Tab", TerminalKeys.backTab)
                    key("^C", TerminalKeys.ctrlC, tint: OperonPalette.danger)
                        .accessibilityLabel("中断（Ctrl+C）")
                    key("↑", TerminalKeys.up, repeats: true)
                        .accessibilityLabel("上")
                    key("↓", TerminalKeys.down, repeats: true)
                        .accessibilityLabel("下")
                    key("←", TerminalKeys.left, repeats: true)
                        .accessibilityLabel("左")
                    key("→", TerminalKeys.right, repeats: true)
                        .accessibilityLabel("右")
                    key("⏎", TerminalKeys.enter)
                        .accessibilityLabel("Enter")
                    key("Space", TerminalKeys.space)
                    toggleKey("Ctrl", isOn: $ctrl)
                    toggleKey("Alt", isOn: $alt)
                }
            }
            Button {
                keyboardActive = false
            } label: {
                Image(systemName: "keyboard.chevron.compact.down")
                    .font(.body.weight(.semibold))
            }
            .buttonStyle(.target)
            .accessibilityLabel("キーボードを閉じる")
        }
        .frame(minHeight: 44)
        .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
        .disabled(!manager.phase.isOnline)
    }

    @ViewBuilder
    private var terminalControls: some View {
        if manager.permissionMode.allowsFullControl {
            VStack(spacing: 0) {
                if keyboardActive {
                    directKeyboardAccessoryBar
                } else {
                    dockComposer(placeholder: "テキストを送信（日本語可）", sendsRaw: true)
                }
                TerminalKeyInput(
                    isActive: $keyboardActive,
                    onInput: { text in type(text) },
                    onPaste: { text in paste(text) }
                )
                .frame(width: 1, height: 1)
                .opacity(0.01)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(OperonPalette.bgCard)
        } else if manager.permissionMode.allowsChatAndApprove {
            dockComposer(placeholder: "エージェントへ指示を送信…", sendsRaw: false)
                .padding(.horizontal, 8)
                .padding(.vertical, 6)
                .background(OperonPalette.bgCard)
        } else {
            Text("Mac 側で「読み取り専用」モードが有効です。")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
                .padding(10)
        }
    }

    /// One-tap slash commands for the session's agent CLI (/swarm, /resume…),
    /// with a pinned leading button to open the searchable full catalog.
    @ViewBuilder
    private var slashCommandBar: some View {
        let agent = agent ?? ""
        let allCommands = SlashCommandCatalog.commands(for: agent)
        if !allCommands.isEmpty {
            let quickCommands = SlashCommandCatalog.quickCommands(for: agent)
            HStack(spacing: 6) {
                Button {
                    showingSlashCommands = true
                } label: {
                    HStack(spacing: 3) {
                        Image(systemName: "magnifyingglass")
                            .font(.caption2.weight(.semibold))
                        Text("/")
                            .font(.caption.monospaced().weight(.bold))
                    }
                }
                .buttonStyle(.target)
                .accessibilityLabel("コマンドを検索")

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(quickCommands) { command in
                            Button {
                                keyTaps += 1
                                handleSlashSelection(command, insertOnly: false)
                            } label: {
                                VStack(spacing: 0) {
                                    Text(command.takesArgument ? "\(command.command)…" : command.command)
                                        .font(.caption.monospaced().weight(.semibold))
                                    Text(command.label)
                                        .font(.caption2)
                                }
                            }
                            .buttonStyle(command.confirms ? .target(OperonPalette.warning) : .target)
                            .accessibilityLabel("\(command.label)（\(command.command)）")
                        }
                    }
                }
            }
            .sensoryFeedback(.impact(weight: .light), trigger: keyTaps)
            .disabled(!manager.phase.isOnline)
        }
    }

    private func handleSlashSelection(_ command: SlashCommand, insertOnly: Bool) {
        RecentSlashCommandsStore.record(command.id, for: agent ?? "")
        if insertOnly || command.takesArgument {
            composer = SlashCommandCatalog.composeText(for: command, existing: composer)
            keyboardActive = false
            composerFocused = true
        } else if command.confirms {
            confirmSlash = command
        } else {
            sendSlash(command)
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
        ScrollView(.horizontal, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    key("Space", TerminalKeys.space)
                        .accessibilityLabel("スペース")
                    key("Esc", TerminalKeys.escape)
                    key("Tab", TerminalKeys.tab)
                    key("⇧Tab", TerminalKeys.backTab)
                    key("⇧⏎", TerminalKeys.shiftEnter)
                        .accessibilityLabel("改行（Shift+Enter）")
                    key("Del", TerminalKeys.delete, repeats: true)
                        .accessibilityLabel("削除（Delete）")
                    key("Home", TerminalKeys.home)
                    key("End", TerminalKeys.end)
                    key("PgUp", TerminalKeys.pageUp, repeats: true)
                    key("PgDn", TerminalKeys.pageDown, repeats: true)
                }
                HStack(spacing: 6) {
                    toggleKey("Ctrl", isOn: $ctrl)
                    key("^C", TerminalKeys.ctrlC, tint: OperonPalette.danger)
                        .accessibilityLabel("中断（Ctrl+C）")
                    key("⌫", TerminalKeys.backspace, repeats: true)
                        .accessibilityLabel("後ろを削除（Backspace）")
                    PasteButton(payloadType: String.self) { strings in
                        let text = strings.joined(separator: "\n")
                        DispatchQueue.main.async { paste(text) }
                    }
                    .labelStyle(.iconOnly)
                    .buttonBorderShape(.capsule)
                    .controlSize(.small)
                    .tint(OperonPalette.control)
                    .accessibilityLabel("クリップボードから貼り付け")
                    toggleKey("Alt", isOn: $alt)
                    key("^O", TerminalKeys.ctrlO)
                        .accessibilityLabel("Ctrl+O（詳細表示切替）")
                    key("^T", TerminalKeys.ctrlT)
                        .accessibilityLabel("Ctrl+T（タスク・履歴）")
                    key("^L", TerminalKeys.ctrlL)
                        .accessibilityLabel("Ctrl+L（画面再描画）")
                    key("^U", TerminalKeys.ctrlU)
                        .accessibilityLabel("Ctrl+U（入力行クリア）")
                    key("^B", TerminalKeys.ctrlB)
                        .accessibilityLabel("Ctrl+B（バックグラウンド）")
                    key("^G", TerminalKeys.ctrlG)
                        .accessibilityLabel("Ctrl+G（外部エディタ）")
                    key("^R", TerminalKeys.ctrlR)
                        .accessibilityLabel("Ctrl+R（履歴検索・レビュー）")
                    key("^D", TerminalKeys.ctrlD)
                        .accessibilityLabel("Ctrl+D（終了・EOF）")
                    key("^X", TerminalKeys.ctrlX)
                        .accessibilityLabel("Ctrl+X（リーダーキー）")
                    key("^Z", TerminalKeys.ctrlZ)
                        .accessibilityLabel("Ctrl+Z（一時停止）")
                    key("@", "@")
                        .accessibilityLabel("@（ファイル指定）")
                    key("/", "/")
                    key("?", "?")
                        .accessibilityLabel("?（ヘルプ）")
                    key("|", "|")
                    key("~", "~")
                    key("-", "-")
                    key("y", "y")
                    key("n", "n")
                }
            }
        }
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
        guard !text.isEmpty else { return }
        follow = true
        manager.sendPaste(text, sessionId: sessionId)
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
        .buttonStyle(.target(tint))
    }

    private func toggleKey(_ title: String, isOn: Binding<Bool>) -> some View {
        Button(title) {
            keyTaps += 1
            isOn.wrappedValue.toggle()
        }
        .font(.caption.monospaced().weight(.semibold))
        .buttonStyle(.target(selected: isOn.wrappedValue))
    }

    private func approval(
        _ title: LocalizedStringKey,
        _ action: ApprovalAction,
        _ tint: Color = OperonPalette.textMuted
    ) -> some View {
        Button(title) {
            keyTaps += 1
            follow = true
            manager.sendApproval(action, sessionId: sessionId)
        }
        .font(.caption.weight(.semibold))
        .buttonStyle(.target(tint))
    }

    // MARK: Toolbar

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            SessionTitleButton(sessionId: sessionId) { showingSwitcher = true }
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
            // Kept short, or 「停止」 at its end is off the screen (change 434):
            // what the title, the dock or its ＋ menu opens is not repeated.
            Menu {
                Button {
                    showingFilesSheet = true
                } label: {
                    Label("ファイル", systemImage: "folder")
                }
                .disabled(!manager.phase.isOnline)
                if !manager.permissionMode.allowsChatAndApprove {
                    // Read-only draws no dock, so no ＋ menu holds these.
                    Button {
                        showingDetail = true
                    } label: {
                        Label("会話と差分", systemImage: "doc.text.magnifyingglass")
                    }
                    Button {
                        copyOutput()
                    } label: {
                        Label("出力をコピー（60 秒消去）", systemImage: "doc.on.doc")
                    }
                    .disabled(!hasOutput)
                    Toggle(isOn: $wrapLines) {
                        Label("行を折り返す", systemImage: "text.word.spacing")
                    }
                }
                SessionReader(sessionId: sessionId) { session in
                    Section {
                        SessionActionItems(session: session, prompt: $sessionPrompt) {
                            leaveArchivedSession(session.id)
                        }
                    }
                }
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .accessibilityLabel("セッションの操作")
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

/// Draws what it holds from the session, so that a change to the session draws
/// only that again.
private struct SessionReader<Content: View>: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let sessionId: String
    @ViewBuilder let content: (RemoteSessionEntry) -> Content

    var body: some View {
        if let session = manager.session(sessionId) { content(session) }
    }
}

/// Tells of every change to the list of sessions, and draws nothing.
private struct SessionListWatch: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let onSessions: ([RemoteSessionEntry]) -> Void

    var body: some View {
        Color.clear.onChange(of: manager.sessions) { _, sessions in onSessions(sessions) }
    }
}

/// Where the session is, its name and its state. It opens the switcher.
private struct SessionTitleButton: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let sessionId: String
    let open: () -> Void

    var body: some View {
        let session = manager.session(sessionId)
        let breadcrumb = session.map { manager.breadcrumb(for: $0) }
        Button(action: open) {
            HStack(spacing: 8) {
                if let session {
                    SessionMark(session: session, size: 22)
                }
                VStack(alignment: .leading, spacing: 1) {
                    if let breadcrumb {
                        Text(breadcrumb.locationText)
                            .font(.caption2)
                            .foregroundStyle(OperonPalette.textMuted)
                    }
                    HStack(spacing: 5) {
                        Text(session?.name ?? String(localized: "セッション"))
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(OperonPalette.textStrong)
                        if let session {
                            Circle()
                                .fill(OperonPalette.stateColor(session.state))
                                .frame(width: 6, height: 6)
                            Text(session.stateLabel)
                                .font(.caption2.weight(.medium))
                                .foregroundStyle(OperonPalette.stateColor(session.state))
                        }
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
        .accessibilityValue(
            [breadcrumb.map { "\($0.locationText) \($0.sessionName)" } ?? session?.name, session?.stateLabel]
                .compactMap { $0 }
                .joined(separator: String(localized: "、")))
    }
}

/// The session's output. It is the one view that reads the screen, which
/// changes several times a second, so nothing around it is drawn again.
private struct TerminalPane: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let sessionId: String
    let placeholder: String
    let fontSize: Double
    let wrapLines: Bool
    let canRemoteScroll: Bool
    @Binding var follow: Bool
    @Binding var isSelecting: Bool
    let clearSelectionTrigger: Int
    let onFontSizeChange: (Double) -> Void
    let onTapToType: () -> Void
    let onCopy: (String) -> Void
    let onPaste: (String) -> Void
    let onRemoteScroll: (Int16) -> Void
    let onTapLink: (URL) -> Void
    let onTwoFingerScrolling: (Bool, Int16) -> Void

    var body: some View {
        let isShown = manager.terminalSessionId == sessionId
        SelectableTerminalOutputView(
            sessionId: sessionId,
            frame: isShown ? manager.terminalFrame : .empty,
            placeholder: placeholder,
            fontSize: fontSize,
            wrapLines: wrapLines,
            allowsFullControl: manager.permissionMode.allowsFullControl,
            allowsPaste: manager.phase.isOnline && manager.permissionMode.allowsFullControl,
            isAlternateScreen: isShown && manager.terminalAlternateScreen,
            canRemoteScroll: canRemoteScroll,
            hasMoreHistory: isShown && manager.terminalHasMoreHistory,
            isLoadingHistory: manager.isLoadingTerminalHistory,
            historyPrependSerial: manager.terminalHistoryPrependSerial,
            follow: $follow,
            isSelecting: $isSelecting,
            clearSelectionTrigger: clearSelectionTrigger,
            onFontSizeChange: onFontSizeChange,
            onTapToType: onTapToType,
            onCopy: onCopy,
            onPaste: onPaste,
            onRemoteScroll: onRemoteScroll,
            onTapLink: onTapLink,
            onReachTopForHistory: {
                manager.loadOlderTerminalHistory(sessionId: sessionId)
            },
            onTwoFingerScrolling: onTwoFingerScrolling
        )
    }
}

/// Asks for the page above what is held, while the host has one.
private struct OlderHistoryButton: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let sessionId: String

    var body: some View {
        if manager.terminalSessionId == sessionId && manager.terminalHasMoreHistory {
            Button {
                manager.loadOlderTerminalHistory(sessionId: sessionId)
            } label: {
                HStack(spacing: 6) {
                    if manager.isLoadingTerminalHistory {
                        ProgressView().controlSize(.mini)
                        Text("以前の履歴を読み込み中…")
                    } else {
                        Image(systemName: "arrow.up.circle.fill")
                        Text("以前の履歴を読み込む（残り \(manager.terminalOmittedLines) 行）")
                    }
                }
                .font(.caption.weight(.semibold))
                .pillLabel()
            }
            .buttonStyle(.plain)
            .disabled(manager.isLoadingTerminalHistory || !manager.phase.isOnline)
            .padding(.top, 4)
        }
    }
}

/// The conversation with the agent: what it asks, what it does and what was
/// said, as the host reads them from the output.
private struct AgentConversation: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let sessionId: String
    let agent: String?
    let onAnswer: (PromptOption) -> Void
    let onCopy: (String) -> Void
    let onTapLink: (URL) -> Void
    let onOpenFile: (DetectedFileMention) -> Void
    let onShowTerminal: () -> Void

    @State private var agentFollow = true
    @State private var agentScrollTracker = TerminalScrollTracker()
    @State private var agentSelectingIds: Set<String> = []

    private var isShown: Bool { manager.terminalSessionId == sessionId }
    private var messages: [AgentMessage] { isShown ? manager.terminalMessages : [] }
    private var prompt: PendingPrompt? { isShown ? manager.terminalPrompt : nil }
    private var activity: String? { isShown ? manager.terminalActivityLine : nil }
    private var hasOutput: Bool { isShown && manager.terminalHasOutput }

    var body: some View {
        GeometryReader { viewport in
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 12) {
                        if let prompt {
                            pendingPromptCard(prompt)
                        }

                        if let activity, !activity.isEmpty {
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
                            .clipShape(RoundedRectangle(cornerRadius: OperonRadius.card))
                        }

                        if messages.isEmpty && prompt == nil {
                            emptyAgentPlaceholder
                        } else {
                            ForEach(Array(messages.enumerated()), id: \.offset) { offset, msg in
                                MessageBubble(
                                    message: msg,
                                    agent: agent ?? "agent",
                                    onCopy: onCopy,
                                    onSelectionChange: { setSelecting("msg-\(offset)", $0) },
                                    onTapLink: onTapLink,
                                    onOpenFile: onOpenFile
                                )
                                .equatable()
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
                        guard agentSelectingIds.isEmpty else { return }
                        if value.translation.height > abs(value.translation.width) {
                            agentFollow = false
                        }
                    }
                )
                .onPreferenceChange(TerminalScrollEdgesKey.self) { edges in
                    guard agentSelectingIds.isEmpty, let edges else { return }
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
                .onChange(of: messages) { _, _ in keepAtBottom(proxy) }
                .onChange(of: prompt) { _, _ in keepAtBottom(proxy) }
                .onChange(of: activity) { _, _ in keepAtBottom(proxy) }
                .onChange(of: agentFollow) { _, following in
                    if following { scrollAgentToBottom(proxy, animated: true) }
                }
                .onAppear {
                    if agentFollow { scrollAgentToBottom(proxy) }
                }
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if !agentFollow && agentSelectingIds.isEmpty {
                Button {
                    agentFollow = true
                } label: {
                    Label("最新へ", systemImage: "arrow.down.to.line")
                        .font(.caption.weight(.semibold))
                        .pillLabel()
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
            }
        }
    }

    private func keepAtBottom(_ proxy: ScrollViewProxy) {
        guard agentSelectingIds.isEmpty, agentFollow else { return }
        scrollAgentToBottom(proxy)
    }

    private func setSelecting(_ id: String, _ selecting: Bool) {
        if selecting {
            agentSelectingIds.insert(id)
        } else {
            agentSelectingIds.remove(id)
        }
    }

    private func scrollAgentToBottom(_ proxy: ScrollViewProxy, animated: Bool = false) {
        let perform = {
            guard agentSelectingIds.isEmpty else { return }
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
            if agentFollow && agentSelectingIds.isEmpty { perform() }
        }
    }

    private var emptyAgentPlaceholder: some View {
        VStack(alignment: .leading, spacing: 10) {
            if agent == "terminal" {
                HStack(spacing: 8) {
                    AgentMark(agent: "terminal", size: 20)
                    Text("通常のターミナルセッションです")
                }
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(OperonPalette.text)
                Text("シェル操作は「ターミナル」タブで直接入力できます。")
                    .font(.footnote)
                    .foregroundStyle(OperonPalette.textMuted)
            } else {
                HStack(spacing: 8) {
                    AgentMark(agent: agent ?? "terminal", size: 20)
                    Text(!hasOutput ? String(localized: "出力を読み込んでいます…") : String(localized: "構造化できる会話・承認プロンプトはまだありません"))
                }
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(OperonPalette.text)
                Text("エージェントへ指示を送信するか、「ターミナル」タブで生出力を確認できます。")
                    .font(.footnote)
                    .foregroundStyle(OperonPalette.textMuted)
            }
            Button {
                onShowTerminal()
            } label: {
                Label("ターミナル表示に切り替え", systemImage: "terminal")
                    .font(.caption.weight(.semibold))
            }
            .buttonStyle(.target)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .operonCard()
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

            SelectableInlineText(
                text: prompt.title,
                font: .systemFont(
                    ofSize: UIFont.preferredFont(forTextStyle: .subheadline).pointSize,
                    weight: .semibold
                ),
                color: UIColor(OperonPalette.text),
                wraps: true,
                onCopy: onCopy,
                onSelectionChange: { setSelecting("prompt-title", $0) },
                onTapLink: onTapLink
            )
            .frame(maxWidth: .infinity, alignment: .leading)

            if let detail = prompt.detail, !detail.isEmpty {
                ScrollView(.horizontal, showsIndicators: true) {
                    SelectableInlineText(
                        text: detail,
                        font: .monospaced(.caption1),
                        color: UIColor(OperonPalette.fgTerminal),
                        wraps: false,
                        onCopy: onCopy,
                        onSelectionChange: { setSelecting("prompt-detail", $0) },
                        onTapLink: onTapLink
                    )
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(OperonPalette.bgTerminal)
                .clipShape(RoundedRectangle(cornerRadius: OperonRadius.control))
            }

            if manager.permissionMode.allowsChatAndApprove {
                VStack(spacing: 8) {
                    ForEach(prompt.options) { option in
                        Button {
                            onAnswer(option)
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
                        }
                        .buttonStyle(.answer(option))
                        .disabled(!manager.phase.isOnline || option.approvalAction == nil)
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
            RoundedRectangle(cornerRadius: OperonRadius.card)
                .stroke(OperonPalette.warning.opacity(0.45), lineWidth: 1.5)
        )
        .clipShape(RoundedRectangle(cornerRadius: OperonRadius.card))
    }
}

/// One message. Its links and files are looked for again only when it changes.
private struct MessageBubble: View, Equatable {
    let message: AgentMessage
    let agent: String
    let onCopy: (String) -> Void
    let onSelectionChange: (Bool) -> Void
    let onTapLink: (URL) -> Void
    let onOpenFile: (DetectedFileMention) -> Void

    nonisolated static func == (lhs: MessageBubble, rhs: MessageBubble) -> Bool {
        lhs.message == rhs.message && lhs.agent == rhs.agent
    }

    var body: some View {
        let isUser = message.role == "user"
        let fileMentions = TerminalLinks.uniqueFileMentions(in: message.text)
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                SpeakerLabel(agent: isUser ? nil : agent)
                Spacer()
                Button {
                    onCopy(message.text)
                } label: {
                    Image(systemName: "doc.on.doc")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.textMuted)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("メッセージをコピー")
            }
            SelectableInlineText(
                text: message.text,
                font: .preferredFont(forTextStyle: .callout),
                color: UIColor(OperonPalette.text),
                wraps: true,
                onCopy: onCopy,
                onSelectionChange: onSelectionChange,
                onTapLink: onTapLink
            )
            .frame(maxWidth: .infinity, alignment: .leading)
            if !fileMentions.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(fileMentions) { mention in
                            Button {
                                onOpenFile(mention)
                            } label: {
                                HStack(spacing: 4) {
                                    Image(systemName: mention.fileKind.systemImage)
                                        .font(.caption2)
                                    Text(mention.displayName)
                                        .font(.caption2.monospaced().weight(.medium))
                                        .lineLimit(1)
                                }
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(OperonPalette.control, in: Capsule())
                                .overlay(
                                    Capsule()
                                        .stroke(OperonPalette.borderSubtle, lineWidth: 1)
                                )
                                .foregroundStyle(OperonPalette.accent)
                                .frame(minWidth: 44, minHeight: 44)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
                .padding(.top, 2)
            }
        }
        .padding(12)
        .background(isUser ? OperonPalette.accent.opacity(0.12) : OperonPalette.bgCard)
        .overlay(
            RoundedRectangle(cornerRadius: OperonRadius.card)
                .stroke(
                    isUser ? OperonPalette.accent.opacity(0.3) : OperonPalette.borderSubtle,
                    lineWidth: 1
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: OperonRadius.card))
    }
}

/// The tabs over a session, where its project has more than one open.
private struct ProjectTabs: View {
    @Environment(RemoteConnectionManager.self) private var manager
    let projectId: String
    let current: String
    @Binding var prompt: SessionPrompt?
    let select: (String) -> Void
    let onArchived: (String) -> Void

    var body: some View {
        let tabs = manager.sessions(inProject: projectId)
        if tabs.count > 1 && !manager.isArchived(current) {
            SessionTabs(sessions: tabs, current: current, prompt: $prompt, select: select, onArchived: onArchived)
                .equatable()
        }
    }
}

extension SessionTabs: Equatable {
    nonisolated static func == (lhs: SessionTabs, rhs: SessionTabs) -> Bool {
        lhs.sessions == rhs.sessions && lhs.current == rhs.current
    }
}

/// The project's open sessions. As on a Mac tab, a long press opens a session's
/// menu; so does a tap on the tab already shown, which selects nothing.
private struct SessionTabs: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @ScaledMetric(relativeTo: .subheadline) private var tabWidth: CGFloat = 205
    let sessions: [RemoteSessionEntry]
    let current: String
    @Binding var prompt: SessionPrompt?
    let select: (String) -> Void
    let onArchived: (String) -> Void

    var body: some View {
        ScrollViewReader { scroll in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 3) {
                    ForEach(sessions) { tab in
                        let selected = current == tab.id
                        Group {
                            if selected && manager.canManageSessions {
                                Menu { actions(tab) } label: { label(tab, selected: true, opensMenu: true) }
                                    .accessibilityHint("名前の変更や停止のメニューを開きます")
                            } else {
                                Button { select(tab.id) } label: { label(tab, selected: selected) }
                                    .contextMenu { actions(tab) }
                            }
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

    private func actions(_ tab: RemoteSessionEntry) -> some View {
        SessionActionItems(session: tab, prompt: $prompt) { onArchived(tab.id) }
    }

    private func label(_ tab: RemoteSessionEntry, selected: Bool, opensMenu: Bool = false) -> some View {
        HStack(spacing: 8) {
            SessionMark(session: tab, size: 20)
            if tab.pinned { Image(systemName: "pin.fill").font(.caption2) }
            Text(tab.name)
                .font(.subheadline.weight(selected ? .semibold : .regular))
                .lineLimit(1)
                .truncationMode(.middle)
            if opensMenu {
                Image(systemName: "chevron.down")
                    .font(.caption2.weight(.bold))
                    .foregroundStyle(OperonPalette.textMuted)
            }
        }
        .padding(.horizontal, 10)
        .frame(maxWidth: tabWidth, minHeight: 44)
        .foregroundStyle(selected ? OperonPalette.textStrong : OperonPalette.textMuted)
        .background(selected ? OperonPalette.rowSelected : .clear)
        .overlay(alignment: .bottom) {
            if selected { Rectangle().fill(OperonPalette.accent).frame(height: 2) }
        }
        .contentShape(Rectangle())
    }
}

/// Who said a message: the person, or the agent named.
private struct SpeakerLabel: View {
    let agent: String?

    var body: some View {
        Group {
            if let agent {
                HStack(spacing: 5) {
                    AgentMark(agent: agent, size: 16)
                    Text(agentLabel(agent))
                }
                .foregroundStyle(OperonPalette.text)
            } else {
                Label("あなた", systemImage: "person.fill")
                    .foregroundStyle(OperonPalette.accent)
            }
        }
        .font(.caption.weight(.bold))
    }
}

/// What the host reads from the session besides its screen: the last
/// exchange and the working tree's diff.
struct SessionDetailSheet: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(\.dismiss) private var dismiss
    @State private var copiedToast: String?
    let sessionId: String

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    let detail = manager.sessionDetail?.sessionId == sessionId ? manager.sessionDetail : nil
                    if let preview = detail?.preview {
                        if let user = preview.user, !user.isEmpty {
                            said(by: nil, user)
                        }
                        if let assistant = preview.assistant, !assistant.isEmpty {
                            said(by: manager.session(sessionId)?.agent ?? "agent", assistant)
                        }
                    }
                    if let diff = detail?.diffSummary, !diff.isEmpty {
                        Text("Git の差分")
                            .font(.headline)
                        ScrollView(.horizontal) {
                            SelectableInlineText(
                                text: diff,
                                font: .monospaced(.caption2),
                                color: UIColor(OperonPalette.fgTerminal),
                                wraps: false,
                                linkify: false,
                                onCopy: { copyExpiring($0) }
                            )
                        }
                        .padding(8)
                        .background(OperonPalette.bgTerminal)
                        .clipShape(RoundedRectangle(cornerRadius: OperonRadius.control))
                    } else if detail != nil {
                        Text("未コミットの変更はありません。")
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
            .overlay(alignment: .top) {
                if let copiedToast {
                    Label(copiedToast, systemImage: "checkmark")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(OperonPalette.control, in: Capsule())
                        .foregroundStyle(OperonPalette.text)
                        .padding(.top, 12)
                        .allowsHitTesting(false)
                        .transition(.opacity)
                        .task(id: copiedToast) {
                            try? await Task.sleep(nanoseconds: 2_200_000_000)
                            if !Task.isCancelled { self.copiedToast = nil }
                        }
                }
            }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        // Asked again once the Mac is back: a request made while it is away is lost.
        .task(id: manager.phase.isOnline) {
            if manager.phase.isOnline { manager.selectSession(sessionId) }
        }
    }

    private func said(by agent: String?, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            SpeakerLabel(agent: agent)
            SelectableInlineText(
                text: text,
                font: .preferredFont(forTextStyle: .callout),
                color: UIColor(OperonPalette.text),
                wraps: true,
                linkify: false,
                onCopy: { copyExpiring($0) }
            )
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func copyExpiring(_ text: String) {
        OperonClipboard.copyExpiring(text)
        copiedToast = String(localized: "コピーしました（60 秒後に自動消去）。")
    }
}

private struct SessionFilesSheet: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(\.dismiss) private var dismiss

    let sessionId: String
    let onSelect: (RemoteFileEntry) -> Void

    @State private var query = ""
    @State private var files: [RemoteFileEntry] = []
    @State private var truncated = false
    @State private var isLoading = true
    @State private var errorMessage: String?
    @State private var reloadTrigger = 0

    private var fetchKey: String {
        "\(reloadTrigger)|\(query)"
    }

    var body: some View {
        NavigationStack {
            Group {
                if isLoading && files.isEmpty {
                    VStack(spacing: 12) {
                        ProgressView()
                            .tint(OperonPalette.accent)
                        Text("ファイル一覧を読み込んでいます…")
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.textMuted)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let errorMessage, files.isEmpty {
                    VStack(spacing: 12) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .font(.title2)
                            .foregroundStyle(OperonPalette.danger)
                        Text(errorMessage)
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.textMuted)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 24)
                        Button("再試行") {
                            reloadTrigger &+= 1
                        }
                        .buttonStyle(.prominentTarget)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if files.isEmpty {
                    ContentUnavailableView(
                        "ファイルが見つかりません",
                        systemImage: "doc.text.magnifyingglass",
                        description: Text(query.isEmpty ? String(localized: "作業フォルダに表示可能なファイルがありません。") : String(localized: "検索条件に一致するファイルがありません。"))
                    )
                } else {
                    List {
                        if truncated {
                            Text("表示上限に達したため一部のファイルのみ表示しています。検索で絞り込んでください。")
                                .font(.caption)
                                .foregroundStyle(OperonPalette.textMuted)
                                .listRowBackground(OperonPalette.bgCard)
                        }
                        ForEach(files) { entry in
                            let kind = TerminalFileKind(wireKind: entry.fileKind, path: entry.path)
                            let baseName = (entry.path as NSString).lastPathComponent
                            let dirName = (entry.path as NSString).deletingLastPathComponent
                            Button {
                                onSelect(entry)
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: kind.systemImage)
                                        .font(.body)
                                        .foregroundStyle(OperonPalette.accent)
                                        .frame(width: 24)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(baseName.isEmpty ? entry.path : baseName)
                                            .font(.subheadline.weight(.medium))
                                            .foregroundStyle(OperonPalette.text)
                                            .lineLimit(1)
                                        if !dirName.isEmpty && dirName != "." {
                                            Text(dirName)
                                                .font(.caption.monospaced())
                                                .foregroundStyle(OperonPalette.textMuted)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer(minLength: 8)
                                    VStack(alignment: .trailing, spacing: 2) {
                                        RowBadge(verbatim: kind.displayBadge)
                                        if let size = entry.sizeBytes {
                                            Text(TerminalLinks.formatByteCount(size))
                                                .font(.caption2.monospacedDigit())
                                                .foregroundStyle(OperonPalette.textMuted)
                                        }
                                    }
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .listRowBackground(OperonPalette.bgCard)
                        }
                    }
                    .listStyle(.plain)
                    .scrollContentBackground(.hidden)
                }
            }
            .background(OperonPalette.bgWindow)
            .navigationTitle("ファイル")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "パスで絞り込み")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        reloadTrigger &+= 1
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .disabled(isLoading)
                    .accessibilityLabel("再読み込み")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .task(id: fetchKey) {
            if !query.isEmpty {
                try? await Task.sleep(nanoseconds: 250_000_000)
                if Task.isCancelled { return }
            }
            await loadFiles()
        }
        .onChange(of: manager.lockGeneration) { _, _ in
            dismiss()
        }
    }

    private func loadFiles() async {
        isLoading = true
        errorMessage = nil
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let payload = try await manager.listSessionFiles(
                sessionId: sessionId,
                query: trimmed.isEmpty ? nil : trimmed
            )
            guard !Task.isCancelled else { return }
            files = payload.files
            truncated = payload.truncated
            isLoading = false
        } catch is CancellationError {
            return
        } catch {
            guard !Task.isCancelled else { return }
            errorMessage = error.localizedDescription
            isLoading = false
        }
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
