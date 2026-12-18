import OperonRemoteKit
import SwiftUI

/// One session's live terminal (change 358): the pane as the Mac shows it, in
/// colour and following the newest line, with a keyboard that types into it.
struct SessionView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    let sessionId: String

    @AppStorage("operon.terminal_font_size") private var fontSize: Double = 11
    @AppStorage("operon.terminal_wrap") private var wrapLines: Bool = false
    @State private var follow = true
    @State private var keyboardActive = false
    @State private var ctrl = false
    @State private var alt = false
    @State private var composer = ""
    @State private var showingDetail = false
    @State private var pinchBase: Double?

    private var session: RemoteSessionEntry? { manager.session(sessionId) }
    private var lines: [[TerminalSpan]] {
        manager.terminalSessionId == sessionId ? manager.terminalLines : []
    }

    var body: some View {
        VStack(spacing: 0) {
            terminal
            controls
        }
        .background(OperonPalette.bgWindow)
        .navigationTitle(session?.name ?? "セッション")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { toolbar }
        .sheet(isPresented: $showingDetail) {
            SessionDetailSheet(sessionId: sessionId)
        }
        .onAppear(perform: subscribeIfKnown)
        .onChange(of: manager.sessions) { _, _ in
            if manager.subscribedSessionId != sessionId { subscribeIfKnown() }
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

    // MARK: Terminal output

    private var terminal: some View {
        Group {
            if wrapLines {
                followingLines
            } else {
                pannedLines
            }
        }
        .font(.system(size: fontSize, design: .monospaced))
        .background(OperonPalette.bgTerminal)
        .simultaneousGesture(
            DragGesture(minimumDistance: 12).onChanged { value in
                // Scrolling back through history stops following new output;
                // panning sideways to read a long line does not.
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
            if manager.permissionMode.allowsFullControl { keyboardActive = true }
        }
        .overlay(alignment: .bottomTrailing) {
            if !follow {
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

    /// Unwrapped lines pan sideways in a scroll view of their own, so that
    /// following the newest line moves the pane only up and down. One scroll
    /// view for both axes took its width from the capture's first line, which
    /// the host cuts at a different byte every frame, and following centred
    /// the pane on that width each time: it shook and could not be panned.
    private var pannedLines: some View {
        GeometryReader { viewport in
            ScrollView(.horizontal) {
                // Laid out but never drawn: the widest line gives the pane a
                // width that holds still while its lines come and go.
                Text(attributed(TerminalText.widestLine(lines)))
                    .lineLimit(1)
                    .fixedSize()
                    .padding(.horizontal, 8)
                    .hidden()
                    .frame(minWidth: viewport.size.width, maxHeight: .infinity, alignment: .topLeading)
                    .overlay { followingLines }
            }
        }
    }

    private var followingLines: some View {
        ScrollViewReader { proxy in
            ScrollView(.vertical) {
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
                    Color.clear.frame(height: 1).id("bottom")
                }
                .foregroundStyle(OperonPalette.fgTerminal)
                .textSelection(.enabled)
                .padding(8)
            }
            .onChange(of: manager.terminalLines) { _, _ in
                if follow { proxy.scrollTo("bottom", anchor: .bottom) }
            }
            .onChange(of: follow) { _, following in
                if following { withAnimation { proxy.scrollTo("bottom", anchor: .bottom) } }
            }
            .onAppear { proxy.scrollTo("bottom", anchor: .bottom) }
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

    // MARK: Input

    @ViewBuilder
    private var controls: some View {
        if manager.permissionMode.allowsFullControl {
            VStack(spacing: 6) {
                keyBar
                HStack(spacing: 8) {
                    Button {
                        keyboardActive.toggle()
                    } label: {
                        Image(systemName: keyboardActive ? "keyboard.chevron.compact.down" : "keyboard")
                            .frame(width: 34, height: 34)
                    }
                    .buttonStyle(.bordered)
                    .tint(keyboardActive ? OperonPalette.accent : OperonPalette.textMuted)
                    .accessibilityLabel("直接入力キーボード")

                    TextField("テキストを送信（日本語可）", text: $composer, axis: .vertical)
                        .lineLimit(1...4)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(8)
                        .background(OperonPalette.bgCard)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                        .onTapGesture { keyboardActive = false }

                    Button {
                        guard !composer.isEmpty else { return }
                        manager.sendRawInput(composer + TerminalKeys.enter, sessionId: sessionId)
                        composer = ""
                    } label: {
                        Image(systemName: "return")
                            .frame(width: 34, height: 34)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(OperonPalette.accent)
                    .disabled(composer.isEmpty)
                    .accessibilityLabel("送信して Enter")
                }
                // Holds the first responder that types straight into the pane.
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
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        approval("承認 (y)", .approve, OperonPalette.success)
                        approval("拒否 (n)", .deny, OperonPalette.danger)
                        approval("↑", .up, OperonPalette.textMuted)
                        approval("↓", .down, OperonPalette.textMuted)
                        approval("Enter", .enter, OperonPalette.textMuted)
                        approval("Tab", .tab, OperonPalette.textMuted)
                        approval("Esc", .escape, OperonPalette.textMuted)
                        approval("Ctrl+C", .ctrlC, OperonPalette.danger)
                    }
                }
                HStack(spacing: 8) {
                    TextField("エージェントへ指示を送信…", text: $composer, axis: .vertical)
                        .lineLimit(1...4)
                        .padding(8)
                        .background(OperonPalette.bgWindow)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                    Button {
                        manager.sendPrompt(composer, sessionId: sessionId)
                        composer = ""
                    } label: {
                        Image(systemName: "paperplane.fill").frame(width: 34, height: 34)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(OperonPalette.accent)
                    .disabled(composer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                Text("自由なキー入力には Mac 側で「フル操作」権限が必要です。")
                    .font(.caption2)
                    .foregroundStyle(OperonPalette.textMuted)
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

    private var keyBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                toggleKey("Ctrl", isOn: $ctrl)
                toggleKey("Alt", isOn: $alt)
                key("Esc", TerminalKeys.escape)
                key("Tab", TerminalKeys.tab)
                key("⇧Tab", TerminalKeys.backTab)
                key("←", TerminalKeys.left)
                key("↑", TerminalKeys.up)
                key("↓", TerminalKeys.down)
                key("→", TerminalKeys.right)
                key("⏎", TerminalKeys.enter)
                key("⌫", TerminalKeys.backspace)
                key("^C", "\u{03}", tint: OperonPalette.danger)
                key("^D", "\u{04}")
                key("^R", "\u{12}")
                key("Home", TerminalKeys.home)
                key("End", TerminalKeys.end)
                key("PgUp", TerminalKeys.pageUp)
                key("PgDn", TerminalKeys.pageDown)
                key("/", "/")
                key("|", "|")
                key("~", "~")
            }
        }
    }

    /// Sends what was typed, with any held modifier applied once.
    private func type(_ text: String) {
        let data = TerminalKeys.modified(text, ctrl: ctrl, alt: alt)
        ctrl = false
        alt = false
        follow = true
        manager.sendRawInput(data, sessionId: sessionId)
    }

    private func key(_ title: String, _ data: String, tint: Color = OperonPalette.textMuted) -> some View {
        Button(title) { type(data) }
            .font(.caption.monospaced().weight(.semibold))
            .buttonStyle(.bordered)
            .tint(tint)
    }

    private func toggleKey(_ title: String, isOn: Binding<Bool>) -> some View {
        Button(title) { isOn.wrappedValue.toggle() }
            .font(.caption.monospaced().weight(.semibold))
            .buttonStyle(.borderedProminent)
            .tint(isOn.wrappedValue ? OperonPalette.accent : OperonPalette.bgElevated)
    }

    private func approval(_ title: String, _ action: ApprovalAction, _ tint: Color) -> some View {
        Button(title) {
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
            VStack(spacing: 1) {
                Text(session?.name ?? "セッション")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                if let session {
                    Text("\(agentLabel(session.agent)) · \(session.state)")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.stateColor(for: session.state))
                }
            }
        }
        ToolbarItem(placement: .topBarTrailing) {
            Menu {
                if let session {
                    let siblings = manager.sessions(inProject: session.project_id).filter { $0.id != sessionId }
                    if !siblings.isEmpty {
                        Section("同じプロジェクトのセッション") {
                            ForEach(siblings) { other in
                                Button("\(other.name) (\(other.state))") {
                                    switchTo(other.id)
                                }
                            }
                        }
                    }
                }
                Button {
                    showingDetail = true
                } label: {
                    Label("会話と差分", systemImage: "doc.text.magnifyingglass")
                }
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
            } label: {
                Image(systemName: "ellipsis.circle")
            }
        }
    }

    private func switchTo(_ other: String) {
        if let last = router.path.indices.last, router.path[last] == .session(sessionId) {
            router.path[last] = .session(other)
        } else {
            router.open(.session(other))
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
