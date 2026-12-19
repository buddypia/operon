import OperonRemoteKit
import SwiftUI

/// Where the phone can be, as Operon's own column arranges it (change 358):
/// group → project → session.
enum Route: Hashable {
    case group(String)
    case project(String)
    case session(String)
    case settings
}

@MainActor
final class AppRouter: ObservableObject {
    @Published var path: [Route] = []

    func open(_ route: Route) {
        path.append(route)
    }
}

// MARK: - Home: groups and projects

struct HomeView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    @State private var creating: CreateSheet?
    @State private var showingSwitcher = false
    @State private var sessionFilter: SessionFilter = .all

    var body: some View {
        List {
            Section {
                ConnectionBadge()
            }

            let waiting = manager.waitingSessions
            if !waiting.isEmpty {
                Section {
                    ForEach(waiting) { session in
                        WaitingInboxCard(
                            session: session,
                            inboxItem: manager.waitingInboxItem(for: session.id),
                            onOpen: { router.open(.session(session.id)) }
                        )
                    }
                } header: {
                    HStack {
                        Label("承認・入力待ち (\(waiting.count))", systemImage: "exclamationmark.triangle.fill")
                            .foregroundStyle(OperonPalette.warning)
                        Spacer()
                        Button("更新") {
                            manager.refreshWaitingInbox()
                        }
                        .font(.caption)
                    }
                }
            }

            let openSessions = filteredOpenSessions
            if !manager.openSessions.isEmpty {
                Section {
                    Picker("絞り込み", selection: $sessionFilter) {
                        ForEach(SessionFilter.allCases) { filter in
                            Text(filter.label).tag(filter)
                        }
                    }
                    .pickerStyle(.segmented)
                    .listRowInsets(EdgeInsets(top: 6, leading: 12, bottom: 6, trailing: 12))

                    if openSessions.isEmpty {
                        Text("該当するセッションはありません。")
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.textMuted)
                    } else {
                        ForEach(openSessions.prefix(8)) { session in
                            SessionLink(session: session, showProject: true)
                        }
                        if openSessions.count > 8 {
                            Button {
                                showingSwitcher = true
                            } label: {
                                Label("すべての開いているセッション (\(openSessions.count)) を表示", systemImage: "rectangle.stack")
                                    .font(.footnote.weight(.semibold))
                            }
                        }
                    }
                } header: {
                    HStack {
                        Label("開いているセッション (\(manager.openSessions.count))", systemImage: "terminal")
                        Spacer()
                        Button("一覧") {
                            showingSwitcher = true
                        }
                        .font(.caption)
                    }
                }
            }

            if let unsorted = manager.unsortedProject {
                Section {
                    NavigationLink(value: Route.project(unsorted.id)) {
                        ProjectRow(project: unsorted)
                    }
                }
            }

            if !manager.groups.isEmpty {
                Section("グループ") {
                    ForEach(manager.groups) { group in
                        NavigationLink(value: Route.group(group.id)) {
                            GroupRow(group: group)
                        }
                    }
                }
            }

            let ungrouped = manager.ungroupedProjects
            if !ungrouped.isEmpty {
                Section(manager.groups.isEmpty ? "プロジェクト" : "グループ外のプロジェクト") {
                    ForEach(ungrouped) { project in
                        NavigationLink(value: Route.project(project.id)) {
                            ProjectRow(project: project)
                        }
                    }
                }
            }

            if manager.projects.isEmpty && manager.phase.isOnline {
                Text("プロジェクトはまだありません。")
                    .foregroundStyle(OperonPalette.textMuted)
            }

            CommandErrorRow()
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.pairedHost?.hostName ?? "Operon")
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                NavigationLink(value: Route.settings) {
                    Image(systemName: "gearshape")
                }
            }
            ToolbarItem(placement: .topBarTrailing) {
                if manager.permissionMode.allowsFullControl {
                    Menu {
                        Button {
                            creating = .group
                        } label: {
                            Label("グループを作成", systemImage: "folder.badge.plus")
                        }
                        Button {
                            creating = .project(groupId: nil)
                        } label: {
                            Label("プロジェクトを追加", systemImage: "plus.rectangle.on.folder")
                        }
                    } label: {
                        Image(systemName: "plus")
                    }
                    .disabled(!manager.phase.isOnline)
                }
            }
        }
        .sheet(item: $creating) { sheet in
            CreateItemSheet(kind: sheet) { createdRoute in
                if let createdRoute { router.open(createdRoute) }
            }
        }
        .sheet(isPresented: $showingSwitcher) {
            QuickSessionSwitcherSheet(currentSessionId: nil) { sessionId in
                router.open(.session(sessionId))
            }
        }
    }

    private var filteredOpenSessions: [RemoteSessionEntry] {
        manager.openSessions.filter { sessionFilter.matches($0.state) }
    }
}

enum SessionFilter: String, CaseIterable, Identifiable {
    case all
    case waiting
    case working
    case idle

    var id: String { rawValue }

    var label: String {
        switch self {
        case .all: return "すべて"
        case .waiting: return "待ち"
        case .working: return "作業中"
        case .idle: return "待機"
        }
    }

    func matches(_ state: String) -> Bool {
        let lower = state.lowercased()
        switch self {
        case .all: return true
        case .waiting: return lower == "waiting" || lower == "blocked"
        case .working: return lower == "working" || lower == "running" || lower == "starting"
        case .idle: return lower == "idle" || lower == "ready" || lower == "not-started"
        }
    }
}

/// Actionable card in HomeView's Waiting Inbox: shows what the CLI agent is
/// asking for and lets the user approve/select in one tap without opening the
/// full terminal first.
struct WaitingInboxCard: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let session: RemoteSessionEntry
    let inboxItem: WaitingInboxItem?
    let onOpen: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(session.name)
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(1)
                    Text("\(manager.projectName(for: session.project_id)) · \(agentLabel(session.agent))")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                        .lineLimit(1)
                }
                Spacer()
                Button("開く", action: onOpen)
                    .font(.caption.weight(.semibold))
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .tint(OperonPalette.accent)
            }

            if let prompt = inboxItem?.pendingPrompt {
                Text(prompt.title)
                    .font(.footnote.weight(.medium))
                    .foregroundStyle(OperonPalette.warning)
                    .lineLimit(3)
                if let detail = prompt.detail, !detail.isEmpty {
                    Text(detail)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(OperonPalette.fgTerminal)
                        .lineLimit(4)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(8)
                        .background(OperonPalette.bgTerminal)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                }
                if manager.permissionMode.allowsChatAndApprove, !prompt.options.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(prompt.options) { option in
                                Button {
                                    manager.sendPromptOption(option, sessionId: session.id)
                                } label: {
                                    Text("\(option.index). \(option.label)")
                                        .font(.caption.weight(.semibold))
                                        .lineLimit(1)
                                }
                                .buttonStyle(.borderedProminent)
                                .controlSize(.small)
                                .tint(optionTint(option))
                            }
                        }
                    }
                }
            } else {
                if let summary = inboxItem?.summary, !summary.isEmpty {
                    Text(summary)
                        .font(.caption)
                        .foregroundStyle(OperonPalette.text)
                        .lineLimit(3)
                }
                if manager.permissionMode.allowsChatAndApprove {
                    HStack(spacing: 6) {
                        Button("承認 (y)") {
                            manager.sendApproval(.approve, sessionId: session.id)
                        }
                        .font(.caption.weight(.semibold))
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                        .tint(OperonPalette.success)

                        Button("拒否 (n)") {
                            manager.sendApproval(.deny, sessionId: session.id)
                        }
                        .font(.caption.weight(.semibold))
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .tint(OperonPalette.danger)

                        Button("Enter") {
                            manager.sendApproval(.enter, sessionId: session.id)
                        }
                        .font(.caption.weight(.semibold))
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .tint(OperonPalette.textMuted)
                    }
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func optionTint(_ option: PromptOption) -> Color {
        let lower = option.label.lowercased()
        if lower.hasPrefix("no") || lower.contains("拒否") || lower.contains("deny") || lower.contains("cancel") {
            return OperonPalette.danger
        }
        if option.index == 1 || option.selected {
            return OperonPalette.success
        }
        return OperonPalette.accent
    }
}

/// Fast 1-tap switcher across all open (non-archived) sessions of every project.
struct QuickSessionSwitcherSheet: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss
    let currentSessionId: String?
    let onSelect: (String) -> Void
    @State private var filter: SessionFilter = .all

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Picker("状態", selection: $filter) {
                        ForEach(SessionFilter.allCases) { item in
                            Text(item.label).tag(item)
                        }
                    }
                    .pickerStyle(.segmented)
                }

                let grouped = groupedSessions
                if grouped.isEmpty {
                    Text("該当するセッションはありません。")
                        .foregroundStyle(OperonPalette.textMuted)
                } else {
                    ForEach(grouped, id: \.project.id) { bucket in
                        Section(bucket.project.name) {
                            ForEach(bucket.sessions) { session in
                                Button {
                                    dismiss()
                                    if session.id != currentSessionId {
                                        onSelect(session.id)
                                    }
                                } label: {
                                    HStack(spacing: 10) {
                                        VStack(alignment: .leading, spacing: 3) {
                                            HStack(spacing: 6) {
                                                Text(session.name)
                                                    .font(.subheadline.weight(.semibold))
                                                    .foregroundStyle(OperonPalette.text)
                                                    .lineLimit(1)
                                                if session.id == currentSessionId {
                                                    Text("表示中")
                                                        .font(.caption2.weight(.bold))
                                                        .padding(.horizontal, 6)
                                                        .padding(.vertical, 2)
                                                        .background(OperonPalette.accent.opacity(0.2))
                                                        .foregroundStyle(OperonPalette.accent)
                                                        .clipShape(Capsule())
                                                }
                                            }
                                            Text(sessionSubtitle(session))
                                                .font(.caption)
                                                .foregroundStyle(OperonPalette.textMuted)
                                                .lineLimit(1)
                                            if let summary = manager.waitingInboxItem(for: session.id)?.summary,
                                               !summary.isEmpty {
                                                Text(summary)
                                                    .font(.caption2)
                                                    .foregroundStyle(OperonPalette.warning)
                                                    .lineLimit(2)
                                            }
                                        }
                                        Spacer()
                                        StateBadge(state: session.state)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .background(OperonPalette.bgWindow)
            .navigationTitle("開いているセッション")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private struct ProjectBucket {
        let project: RemoteProjectEntry
        let sessions: [RemoteSessionEntry]
    }

    private var groupedSessions: [ProjectBucket] {
        let visible = manager.openSessions.filter { filter.matches($0.state) }
        var buckets: [ProjectBucket] = []
        for project in manager.projects {
            let matching = visible.filter { $0.project_id == project.id }
            if !matching.isEmpty {
                buckets.append(ProjectBucket(project: project, sessions: matching))
            }
        }
        return buckets
    }

    private func sessionSubtitle(_ session: RemoteSessionEntry) -> String {
        var parts = [agentLabel(session.agent)]
        if let branch = session.branch { parts.append(branch) }
        if let pct = session.context_percent { parts.append("ctx \(pct)%") }
        return parts.joined(separator: " · ")
    }
}

// MARK: - Group: its projects

struct GroupView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    let groupId: String
    @State private var creating: CreateSheet?

    var body: some View {
        List {
            let projects = manager.projects(inGroup: groupId)
            if projects.isEmpty {
                Text("このグループにプロジェクトはありません。")
                    .foregroundStyle(OperonPalette.textMuted)
            }
            ForEach(projects) { project in
                NavigationLink(value: Route.project(project.id)) {
                    ProjectRow(project: project)
                }
            }
            CommandErrorRow()
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.group(groupId)?.name ?? "グループ")
        .toolbar {
            if manager.permissionMode.allowsFullControl {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        creating = .project(groupId: groupId)
                    } label: {
                        Image(systemName: "plus")
                    }
                    .disabled(!manager.phase.isOnline)
                }
            }
        }
        .sheet(item: $creating) { sheet in
            CreateItemSheet(kind: sheet) { createdRoute in
                if let createdRoute { router.open(createdRoute) }
            }
        }
    }
}

// MARK: - Project: its sessions, and starting a new one

struct ProjectView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    let projectId: String
    @State private var launching: String?
    @State private var launchError: String?
    @State private var pickingModelForAgent: LaunchAgentTarget?
    @State private var showingArchived = false

    var body: some View {
        List {
            let sessions = manager.sessions(inProject: projectId)
            let archived = manager.archivedSessions(inProject: projectId)
            if sessions.isEmpty {
                Text(archived.isEmpty ? "実行中のセッションはありません。" : "セッションはすべてアーカイブ済みです。")
                    .foregroundStyle(OperonPalette.textMuted)
            }
            ForEach(sessions) { session in
                SessionLink(session: session, showProject: false)
            }

            if manager.permissionMode.allowsFullControl {
                Section("新しいセッション") {
                    if manager.launchChoices.isEmpty {
                        Text("Mac 側で起動できるエージェントがありません（tmux を確認してください）。")
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.textMuted)
                    }
                    ForEach(manager.launchChoices, id: \.self) { choice in
                        Button {
                            if agentAcceptsModel(choice) {
                                pickingModelForAgent = LaunchAgentTarget(agent: choice)
                            } else {
                                launch(choice, model: nil)
                            }
                        } label: {
                            HStack {
                                Label(agentLabel(choice), systemImage: choice == "terminal" ? "terminal" : "sparkles")
                                Spacer()
                                if launching == choice {
                                    ProgressView()
                                } else if agentAcceptsModel(choice) {
                                    Image(systemName: "chevron.right")
                                        .font(.caption.weight(.semibold))
                                        .foregroundStyle(OperonPalette.textMuted)
                                }
                            }
                        }
                        .disabled(launching != nil || !manager.phase.isOnline)
                    }
                    if let launchError {
                        Text(launchError)
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.danger)
                    }
                }
            }

            if !archived.isEmpty {
                Section {
                    Button {
                        withAnimation { showingArchived.toggle() }
                    } label: {
                        HStack {
                            Label("アーカイブ済み", systemImage: "archivebox")
                            Spacer()
                            Text("\(archived.count)")
                                .foregroundStyle(OperonPalette.textMuted)
                            Image(systemName: "chevron.right")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(OperonPalette.textMuted)
                                .rotationEffect(.degrees(showingArchived ? 90 : 0))
                        }
                    }
                    .foregroundStyle(OperonPalette.text)
                    if showingArchived {
                        ForEach(archived) { session in
                            SessionLink(session: session, showProject: false)
                        }
                    }
                } footer: {
                    Text("アーカイブすると Mac 側のタブも閉じます。セッション自体は動き続け、左スワイプで一覧と Mac 側のタブに戻せます。")
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.project(projectId)?.name ?? "プロジェクト")
        .sheet(item: $pickingModelForAgent) { target in
            LaunchModelSheet(
                agent: target.agent,
                options: manager.launchModels[target.agent] ?? []
            ) { selectedModel in
                launch(target.agent, model: selectedModel)
            }
        }
    }

    private func launch(_ choice: String, model: String?) {
        launching = choice
        launchError = nil
        manager.createSession(projectId: projectId, agent: choice, model: model) { result in
            launching = nil
            switch result {
            case .success(let id):
                if let id { router.open(.session(id)) }
            case .failure(let error):
                launchError = error.message
            }
        }
    }
}

private struct LaunchAgentTarget: Identifiable, Hashable {
    let agent: String
    var id: String { agent }
}

private func agentAcceptsModel(_ agent: String) -> Bool {
    agent != "terminal" && agent != "opencode" && agent != "custom"
}

private struct LaunchModelSheet: View {
    @Environment(\.dismiss) private var dismiss
    let agent: String
    let options: [RemoteModelOption]
    let onLaunch: (String?) -> Void
    @State private var searchText = ""
    @State private var customModel = ""

    private var filteredOptions: [RemoteModelOption] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return options }
        return options.filter {
            $0.label.localizedCaseInsensitiveContains(query)
                || $0.id.localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Button {
                        dismiss()
                        onLaunch("")
                    } label: {
                        Label("既定（CLI に任せる）", systemImage: "sparkles")
                    }
                }

                if !options.isEmpty {
                    Section("モデルを選択") {
                        if options.count > 8 {
                            TextField("モデルを絞り込む", text: $searchText)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        ForEach(filteredOptions) { option in
                            Button {
                                dismiss()
                                onLaunch(option.id)
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(option.label)
                                        .foregroundStyle(OperonPalette.text)
                                    if option.label != option.id {
                                        Text(option.id)
                                            .font(.caption.monospaced())
                                            .foregroundStyle(OperonPalette.textMuted)
                                    }
                                }
                            }
                        }
                    }
                }

                Section("直接入力") {
                    TextField("モデル ID を入力", text: $customModel)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.body.monospaced())
                    Button("このモデルで起動") {
                        let trimmed = customModel.trimmingCharacters(in: .whitespacesAndNewlines)
                        dismiss()
                        onLaunch(trimmed)
                    }
                    .disabled(customModel.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .navigationTitle("\(agentLabel(agent)) のモデル")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("キャンセル") { dismiss() }
                }
            }
        }
    }
}

func agentLabel(_ agent: String) -> String {
    switch agent {
    case "terminal": return "ターミナル"
    case "claude": return "Claude Code"
    case "codex": return "Codex"
    case "gemini": return "Antigravity CLI"
    case "opencode": return "OpenCode"
    case "grok": return "Grok"
    default: return agent
    }
}

// MARK: - Creating a group or a project

enum CreateSheet: Identifiable, Hashable {
    case group
    case project(groupId: String?)

    var id: String {
        switch self {
        case .group: return "group"
        case .project(let groupId): return "project-\(groupId ?? "")"
        }
    }
}

struct CreateItemSheet: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss
    let kind: CreateSheet
    let onCreated: (Route?) -> Void
    @State private var text = ""
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        NavigationStack {
            Form {
                switch kind {
                case .group:
                    TextField("グループ名", text: $text)
                case .project:
                    Section {
                        TextField("~/dev/my-app", text: $text)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .font(.body.monospaced())
                    } footer: {
                        Text("Mac 上の既存フォルダを絶対パスか ~/ から始まるパスで入力します。")
                    }
                }
                if let error {
                    Text(error)
                        .foregroundStyle(OperonPalette.danger)
                }
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("キャンセル") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    if busy {
                        ProgressView()
                    } else {
                        Button("作成", action: submit)
                            .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                }
            }
        }
        .presentationDetents([.medium])
    }

    private var title: String {
        switch kind {
        case .group: return "グループを作成"
        case .project: return "プロジェクトを追加"
        }
    }

    private func submit() {
        busy = true
        error = nil
        let value = text.trimmingCharacters(in: .whitespaces)
        let done: (Result<String?, RemoteActionError>) -> Void = { result in
            busy = false
            switch result {
            case .success(let id):
                dismiss()
                switch kind {
                case .group: onCreated(id.map(Route.group))
                case .project: onCreated(id.map(Route.project))
                }
            case .failure(let failure):
                error = failure.message
            }
        }
        switch kind {
        case .group:
            manager.createGroup(name: value, completion: done)
        case .project(let groupId):
            manager.addProject(path: value, groupId: groupId, completion: done)
        }
    }
}

// MARK: - Rows

struct ConnectionBadge: View {
    @EnvironmentObject private var manager: RemoteConnectionManager

    var body: some View {
        HStack {
            Circle()
                .fill(dotColor)
                .frame(width: 9, height: 9)
            VStack(alignment: .leading, spacing: 2) {
                Text(manager.phase.label)
                    .font(.subheadline.weight(.medium))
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
    }

    private var dotColor: Color {
        switch manager.phase {
        case .online: return OperonPalette.success
        case .checkingAuth, .connecting, .reconnecting: return OperonPalette.warning
        case .error, .revoked: return OperonPalette.danger
        case .offline: return OperonPalette.textMuted
        }
    }
}

struct GroupRow: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let group: RemoteGroupEntry

    var body: some View {
        FolderStatusRow(
            name: group.name,
            systemImage: "folder.fill",
            counts: manager.statusCounts(inGroup: group),
            caption: "\(group.projects.count) プロジェクト"
        )
    }
}

struct ProjectRow: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let project: RemoteProjectEntry

    var body: some View {
        FolderStatusRow(
            name: project.name,
            systemImage: project.unsorted ? "tray.fill" : "shippingbox.fill",
            counts: manager.statusCounts(inProject: project.id),
            caption: nil
        )
    }
}

/// A group or project row: the icon takes the colour of the most urgent
/// status inside it (approval waiting first), and the chips below the name
/// count sessions per status so the folder can be read without opening it.
struct FolderStatusRow: View {
    let name: String
    let systemImage: String
    let counts: SessionStatusCounts
    let caption: String?

    var body: some View {
        let dominant = counts.dominant
        HStack(spacing: 12) {
            Image(systemName: systemImage)
                .font(.title3)
                .foregroundStyle(dominant.map(OperonPalette.bucketColor) ?? OperonPalette.textMuted)
                .frame(width: 28)
                .overlay(alignment: .topTrailing) {
                    if dominant == .waiting {
                        Circle()
                            .fill(OperonPalette.warning)
                            .frame(width: 9, height: 9)
                            .overlay(Circle().stroke(OperonPalette.bgWindow, lineWidth: 1.5))
                            .offset(x: 3, y: -3)
                    }
                }
            VStack(alignment: .leading, spacing: 5) {
                HStack {
                    Text(name)
                        .font(.body.weight(dominant == .waiting ? .semibold : .regular))
                        .lineLimit(1)
                    Spacer(minLength: 6)
                    Text(caption ?? "\(counts.total) セッション")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                }
                if counts.total > 0 {
                    // Narrow rows drop the words and keep icon + count.
                    ViewThatFits(in: .horizontal) {
                        chips(compact: false)
                        chips(compact: true)
                    }
                } else {
                    Text("セッションなし")
                        .font(.caption2)
                        .foregroundStyle(OperonPalette.textMuted)
                }
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private func chips(compact: Bool) -> some View {
        HStack(spacing: 5) {
            ForEach(counts.nonEmpty, id: \.bucket) { entry in
                StatusCountChip(bucket: entry.bucket, count: entry.count, compact: compact)
            }
        }
    }
}

struct StatusCountChip: View {
    let bucket: SessionStatusBucket
    let count: Int
    var compact = false

    var body: some View {
        let color = OperonPalette.bucketColor(bucket)
        HStack(spacing: 3) {
            Image(systemName: bucket.symbol)
                .font(.system(size: 9, weight: .bold))
            Text(compact ? "\(count)" : "\(bucket.label) \(count)")
                .font(.caption2.weight(.bold))
                .monospacedDigit()
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(color.opacity(bucket == .waiting ? 0.28 : 0.16))
        .foregroundStyle(color)
        .clipShape(Capsule())
        .lineLimit(1)
        .fixedSize()
        .accessibilityLabel("\(bucket.label) \(count)")
    }
}

extension SessionStatusBucket {
    var label: String {
        switch self {
        case .waiting: return "承認待ち"
        case .error: return "エラー"
        case .working: return "作業中"
        case .done: return "完了"
        case .notStarted: return "未開始"
        }
    }

    var symbol: String {
        switch self {
        case .waiting: return "exclamationmark.triangle.fill"
        case .error: return "xmark.octagon.fill"
        case .working: return "arrow.triangle.2.circlepath"
        case .done: return "checkmark.circle.fill"
        case .notStarted: return "circle.dashed"
        }
    }
}

/// A session's row, opening its terminal. In Full Control, swiping it left
/// archives the session (closing its Mac tab too) or restores it to the list.
struct SessionLink: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let session: RemoteSessionEntry
    let showProject: Bool

    var body: some View {
        let archived = manager.isArchived(session.id)
        NavigationLink(value: Route.session(session.id)) {
            SessionRow(session: session, showProject: showProject)
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
            if manager.permissionMode.allowsFullControl {
                Button {
                    withAnimation { manager.setArchived(!archived, sessionId: session.id) }
                } label: {
                    if archived {
                        Label("一覧に戻す", systemImage: "tray.and.arrow.up")
                    } else {
                        Label("アーカイブ", systemImage: "archivebox")
                    }
                }
                .tint(archived ? .blue : .indigo)
            }
        }
    }
}

struct SessionRow: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let session: RemoteSessionEntry
    let showProject: Bool

    var body: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                Text(session.name)
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                    .lineLimit(1)
            }
            Spacer()
            StateBadge(state: session.state)
        }
    }

    private var subtitle: String {
        var parts: [String] = []
        if showProject { parts.append(manager.projectName(for: session.project_id)) }
        parts.append(agentLabel(session.agent))
        if let branch = session.branch { parts.append(branch) }
        if let pct = session.context_percent { parts.append("ctx \(pct)%") }
        return parts.joined(separator: " · ")
    }
}

struct StateBadge: View {
    let state: String

    var body: some View {
        let bucket = SessionStatusBucket(state: state)
        let color = OperonPalette.bucketColor(bucket)
        Label(bucket.label, systemImage: bucket.symbol)
            .font(.caption2.weight(.bold))
            .labelStyle(.titleAndIcon)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(color.opacity(0.18))
            .foregroundStyle(color)
            .clipShape(Capsule())
            .fixedSize()
    }
}

struct CommandErrorRow: View {
    @EnvironmentObject private var manager: RemoteConnectionManager

    var body: some View {
        if let error = manager.lastCommandError {
            Text(error)
                .font(.footnote)
                .foregroundStyle(OperonPalette.danger)
        }
    }
}
