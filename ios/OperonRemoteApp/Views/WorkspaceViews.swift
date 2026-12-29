import OperonRemoteKit
import SwiftUI

typealias Route = RemoteRoute

@MainActor
final class AppRouter: ObservableObject {
    @Published var path: [Route] = []
    // Keep the column intact when resizing an iPad replaces the split view
    // with a compact navigation stack.
    @Published var collapsedGroups: Set<String> = []
    @Published var expandedProjects: Set<String> = []
    @Published var inboxExpanded = true
    /// Unsent input lives only in memory and belongs to its own tab.
    var drafts: [String: String] = [:]

    var currentSessionId: String? {
        if case .session(let id) = path.last { return id }
        return nil
    }

    func open(_ route: Route) {
        path.append(route)
    }

    func leaveSession(_ sessionId: String) {
        drafts.removeValue(forKey: sessionId)
        path = SessionNavigation.pathAfterLeavingSession(sessionId, from: path)
    }

    func reset() {
        path = []
        collapsedGroups.removeAll()
        expandedProjects.removeAll()
        inboxExpanded = true
        drafts.removeAll()
    }
}

// MARK: - Home: groups and projects

struct HomeView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var creating: CreateSheet?
    @State private var showingSwitcher = false
    @State private var usageSheetTarget: UsageSheetTarget?
    @Environment(\.dynamicTypeSize) private var typeSize
    @Binding var filter: WorkspaceFilter

    var body: some View {
        let open = manager.openSessions
        let column = WorkspaceColumn(projects: manager.projects, groups: manager.groups,
                                     openSessions: open, filter: filter)
        List {
            if !manager.phase.isOnline {
                ConnectionBadge()
                    .listRowBackground(OperonPalette.bgWindow)
            }

            if !manager.accountUsage.isEmpty {
                AccountUsageStrip(entries: manager.accountUsage) { selectionId in
                    usageSheetTarget = UsageSheetTarget(selectionId: selectionId)
                }
                .listRowInsets(EdgeInsets(top: 8, leading: 14, bottom: 2, trailing: 14))
                .listRowSeparator(.hidden)
                .listRowBackground(OperonPalette.bgWindow)
            }

            if !open.isEmpty || filter.isActive {
                WorkspaceFilters(filter: $filter, column: column)
                    .listRowInsets(EdgeInsets(top: 10, leading: 14, bottom: 8, trailing: 14))
                    .listRowSeparator(.hidden)
                    .listRowBackground(OperonPalette.bgWindow)
            }

            let waiting = manager.waitingSessions.filter(filter.matches)
            if !waiting.isEmpty {
                inbox(waiting)
            }

            Section {
                if column.items.isEmpty && filter.isActive {
                    Text("該当するセッションはありません。")
                        .font(.subheadline)
                        .foregroundStyle(OperonPalette.textMuted)
                } else if column.items.isEmpty && manager.phase.isOnline {
                    Text("プロジェクトはまだありません。")
                        .foregroundStyle(OperonPalette.textMuted)
                }
                ForEach(column.items) { item in
                    switch item {
                    case .group(let group, let members):
                        let expanded = filter.isActive || !router.collapsedGroups.contains(group.id)
                        let sessions = members.flatMap { column.sessions[$0.id] ?? [] }
                        WorkspaceHeading(
                            name: group.name, appearance: group.appearance, fallback: "folder",
                            counts: SessionStatusCounts(states: sessions.map(\.state)),
                            caption: "\(members.count) プロジェクト", expanded: expanded,
                            canFold: !members.isEmpty && !filter.isActive,
                            selected: router.path.last == .group(group.id),
                            toggle: { self.toggle(group.id, in: $router.collapsedGroups) },
                            open: { router.path = [.group(group.id)] }
                        )
                        .listRowInsets(EdgeInsets(top: 2, leading: 12, bottom: 2, trailing: 12))
                        if expanded {
                            ForEach(members) { project in
                                projectRows(project, column: column, nested: true)
                            }
                        }
                    case .project(let project):
                        projectRows(project, column: column, nested: false)
                    }
                }
                CommandErrorRow()
            } header: {
                let layout = typeSize.isAccessibilitySize
                    ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
                    : AnyLayout(HStackLayout())
                layout {
                    Text("セッション一覧")
                        .font(.subheadline.weight(.semibold))
                    if !typeSize.isAccessibilitySize { Spacer() }
                    if !open.isEmpty {
                        Button {
                            showingSwitcher = true
                        } label: {
                            Label("切り替え (\(open.count))", systemImage: "rectangle.stack")
                                .font(.subheadline.weight(.medium))
                                .frame(minHeight: 44)
                        }
                        .foregroundStyle(OperonPalette.accent)
                    }
                }
                .textCase(nil)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .listRowBackground(OperonPalette.bgWindow)
        }
        .listStyle(.plain)
        .listSectionSpacing(4)
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.pairedHost?.hostName ?? "Operon")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Button { router.path = [.settings] } label: {
                    Label("設定", systemImage: "gearshape")
                }
            }
            ToolbarItem(placement: .principal) {
                VStack(spacing: 2) {
                    Text(manager.pairedHost?.hostName ?? "Operon")
                        .font(.headline)
                        .lineLimit(1)
                    if manager.phase.isOnline {
                        HStack(spacing: 4) {
                            Image(systemName: "lock.fill").foregroundStyle(OperonPalette.success)
                            Text("E2EE · \(manager.permissionMode.displayLabel)")
                                .foregroundStyle(OperonPalette.textMuted)
                        }
                        .font(.caption2)
                        .lineLimit(1)
                    }
                }
                .accessibilityElement(children: .combine)
            }
            ToolbarItem(placement: .topBarTrailing) {
                if manager.permissionMode.allowsFullControl {
                    Menu {
                        Button { creating = .group } label: {
                            Label("グループを作成", systemImage: "folder.badge.plus")
                        }
                        Button { creating = .project(groupId: nil) } label: {
                            Label("プロジェクトを追加", systemImage: "plus.rectangle.on.folder")
                        }
                    } label: {
                        Label("追加", systemImage: "plus")
                    }
                    .disabled(!manager.phase.isOnline)
                }
            }
        }
        .sheet(item: $creating) { sheet in
            CreateItemSheet(kind: sheet) { createdRoute in
                if let createdRoute { router.path = [createdRoute] }
            }
        }
        .sheet(isPresented: $showingSwitcher) {
            QuickSessionSwitcherSheet(currentSessionId: router.currentSessionId, filter: filter) { id in
                router.path = [.session(id)]
            }
        }
        .sheet(item: $usageSheetTarget) { target in
            AccountUsageSheet(initialSelectionId: target.selectionId)
        }
    }

    private func toggle(_ id: String, in ids: Binding<Set<String>>) {
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) {
            ids.wrappedValue.formSymmetricDifference([id])
        }
    }

    @ViewBuilder
    private func projectRows(_ project: RemoteProjectEntry, column: WorkspaceColumn, nested: Bool) -> some View {
        let sessions = column.sessions[project.id] ?? []
        let expanded = filter.isActive || router.expandedProjects.contains(project.id)
        let indent: CGFloat = nested ? 30 : 12
        WorkspaceHeading(
            name: project.name, appearance: project.appearance, fallback: project.fallbackIcon,
            counts: SessionStatusCounts(states: sessions.map(\.state)),
            caption: "\(sessions.count) セッション", expanded: expanded,
            canFold: !sessions.isEmpty && !filter.isActive,
            selected: router.path.last == .project(project.id)
                || sessions.contains(where: { $0.id == router.currentSessionId }),
            toggle: { toggle(project.id, in: $router.expandedProjects) },
            open: { router.path = [.project(project.id)] }
        )
        .listRowInsets(EdgeInsets(top: 2, leading: indent, bottom: 2, trailing: 12))
        if expanded {
            ForEach(sessions) { session in
                SessionLink(session: session, inColumn: true)
                    .listRowInsets(EdgeInsets(top: 3, leading: indent + 42, bottom: 3, trailing: 12))
                    .listRowSeparator(.hidden)
            }
        }
    }

    private func inbox(_ waiting: [RemoteSessionEntry]) -> some View {
        Section {
            if router.inboxExpanded {
                ForEach(waiting) { session in
                    WaitingInboxCard(
                        session: session,
                        inboxItem: manager.waitingInboxItem(for: session.id),
                        onOpen: { router.path = [.session(session.id)] }
                    )
                }
            }
        } header: {
            HStack {
                Button {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { router.inboxExpanded.toggle() }
                } label: {
                    HStack {
                        Image(systemName: "chevron.right")
                            .rotationEffect(.degrees(router.inboxExpanded ? 90 : 0))
                        Text("承認・入力待ち (\(waiting.count))")
                    }
                    .frame(minHeight: 44)
                }
                .foregroundStyle(OperonPalette.warning)
                Spacer()
                Button { manager.refreshWaitingInbox() } label: {
                    Image(systemName: "arrow.clockwise").frame(width: 44, height: 44)
                }
                .accessibilityLabel("承認・入力待ちを更新")
                .disabled(!manager.phase.isOnline)
            }
            .font(.subheadline.weight(.semibold))
        }
        .listRowBackground(OperonPalette.bgCard)
    }
}

/// Actionable card in HomeView's Waiting Inbox: shows what the CLI agent is
/// asking for and lets the user approve/select in one tap without opening the
/// full terminal first.
struct WaitingInboxCard: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dynamicTypeSize) private var typeSize
    let session: RemoteSessionEntry
    let inboxItem: WaitingInboxItem?
    let onOpen: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 12) {
                SessionMark(session: session)
                VStack(alignment: .leading, spacing: 2) {
                    Text(session.name)
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(typeSize.isAccessibilitySize ? nil : 2)
                    Text("\(manager.breadcrumb(for: session).locationText) · \(agentLabel(session.agent))")
                        .font(.caption)
                        .foregroundStyle(OperonPalette.textMuted)
                        .lineLimit(typeSize.isAccessibilitySize ? nil : 1)
                }
                Spacer()
                Button(action: onOpen) {
                    Text("開く").font(.subheadline.weight(.medium)).frame(minWidth: 44, minHeight: 44)
                }
                .buttonStyle(.borderless)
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
                                .controlSize(.large)
                                .foregroundStyle(OperonPalette.bgWindow)
                                .tint(optionTint(option))
                                .disabled(!manager.phase.isOnline || option.approvalAction == nil)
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
                    let layout = typeSize.isAccessibilitySize
                        ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
                        : AnyLayout(HStackLayout(spacing: 8))
                    layout {
                        Button("承認") {
                            manager.sendApproval(.approve, sessionId: session.id)
                        }
                        .buttonStyle(.borderedProminent)
                        .foregroundStyle(OperonPalette.bgWindow)
                        .tint(OperonPalette.success)

                        Button("拒否") {
                            manager.sendApproval(.deny, sessionId: session.id)
                        }
                        .buttonStyle(.bordered)
                        .tint(OperonPalette.danger)
                        .foregroundStyle(OperonPalette.text)

                        Button("Enter") {
                            manager.sendApproval(.enter, sessionId: session.id)
                        }
                        .buttonStyle(.bordered)
                        .tint(OperonPalette.textMuted)
                        .foregroundStyle(OperonPalette.text)
                    }
                    .font(.subheadline.weight(.semibold))
                    .controlSize(.large)
                    .disabled(!manager.phase.isOnline)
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
    @State private var filter: WorkspaceFilter
    @State private var search = ""

    init(currentSessionId: String?, filter: WorkspaceFilter = WorkspaceFilter(), onSelect: @escaping (String) -> Void) {
        self.currentSessionId = currentSessionId
        self.onSelect = onSelect
        _filter = State(initialValue: filter)
    }

    var body: some View {
        NavigationStack {
            SessionPickerList(currentSessionId: currentSessionId, filter: $filter, search: $search) { id in
                dismiss()
                if id != currentSessionId { onSelect(id) }
            }
            .navigationTitle("開いているセッション")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("閉じる") { dismiss() }
                }
            }
        }
        .presentationDetents([.large])
    }
}

struct SessionPickerList: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let currentSessionId: String?
    @Binding var filter: WorkspaceFilter
    @Binding var search: String
    var showFilters = true
    let onSelect: (String) -> Void

    var body: some View {
        let column = WorkspaceColumn(projects: manager.projects, groups: manager.groups,
                                     openSessions: matches, filter: filter)
        List {
            if showFilters {
                WorkspaceFilters(filter: $filter, column: column)
                    .listRowBackground(OperonPalette.bgWindow)
                    .listRowInsets(EdgeInsets(top: 6, leading: 14, bottom: 6, trailing: 14))
            }
            if column.matchCount == 0 {
                Text("該当するセッションはありません。")
                    .foregroundStyle(OperonPalette.textMuted)
            }
            ForEach(column.orderedProjects) { project in
                if let sessions = column.sessions[project.id] {
                    Section {
                        ForEach(sessions) { session in
                            Button { onSelect(session.id) } label: {
                                SessionRow(session: session, selected: session.id == currentSessionId,
                                           summary: manager.waitingInboxItem(for: session.id)?.summary)
                            }
                            .buttonStyle(.plain)
                        }
                    } header: {
                        let groupName = SessionBreadcrumb.groupName(forProjectId: project.id, groups: manager.groups)
                        VStack(alignment: .leading, spacing: 2) {
                            if let groupName {
                                Text(groupName)
                                    .font(.caption2.weight(.medium))
                                    .foregroundStyle(OperonPalette.textMuted)
                            }
                            WorkspaceTitle(name: project.name, appearance: project.appearance,
                                           fallback: project.fallbackIcon)
                        }
                        .textCase(nil)
                        .foregroundStyle(OperonPalette.text)
                    }
                    .listRowBackground(OperonPalette.bgWindow)
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .searchable(text: $search, prompt: "名前・グループ・プロジェクト・CLI")
        .autocorrectionDisabled()
        .textInputAutocapitalization(.never)
    }

    private var matches: [RemoteSessionEntry] {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return manager.openSessions }
        return manager.openSessions.filter { session in
            let groupName = SessionBreadcrumb.groupName(forProjectId: session.project_id, groups: manager.groups) ?? ""
            return [session.name, agentLabel(session.agent), session.branch ?? "",
                    manager.projectName(for: session.project_id), groupName]
                .contains { $0.localizedCaseInsensitiveContains(query) }
        }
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
                Button { router.open(.project(project.id)) } label: {
                    let counts = manager.statusCounts(inProject: project.id)
                    FolderStatusRow(name: project.name, appearance: project.appearance, fallback: project.fallbackIcon,
                                    counts: counts, caption: "\(counts.total) セッション")
                }
                .buttonStyle(.plain)
            }
            CommandErrorRow()
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.group(groupId)?.name ?? "グループ")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let group = manager.group(groupId) {
                ToolbarItem(placement: .principal) {
                    WorkspaceTitle(name: group.name, appearance: group.appearance, fallback: "folder")
                }
            }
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
    @State private var usageSheetTarget: UsageSheetTarget?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        List {
            let sessions = manager.sessions(inProject: projectId)
            let archived = manager.archivedSessions(inProject: projectId)
            if sessions.isEmpty {
                Text(archived.isEmpty ? "実行中のセッションはありません。" : "セッションはすべてアーカイブ済みです。")
                    .foregroundStyle(OperonPalette.textMuted)
            }
            ForEach(sessions) { session in
                SessionLink(session: session)
            }

            if !archived.isEmpty {
                Section {
                    Button {
                        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { showingArchived.toggle() }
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
                            SessionLink(session: session)
                        }
                    }
                } footer: {
                    if showingArchived && manager.permissionMode.allowsFullControl {
                        Text("行を左にスワイプすると、一覧と Mac 側のタブに戻せます。")
                    }
                }
            }

            if manager.permissionMode.allowsFullControl {
                Section {
                    if manager.launchChoices.isEmpty {
                        Text("Mac 側で起動できるエージェントがありません（tmux を確認してください）。")
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.textMuted)
                    }
                    ForEach(manager.launchChoices, id: \.self) { choice in
                        let usage = manager.usageEntries(forAgent: choice)
                        Button {
                            if agentAcceptsModel(choice) {
                                pickingModelForAgent = LaunchAgentTarget(agent: choice)
                            } else {
                                launch(choice, model: nil)
                            }
                        } label: {
                            HStack(spacing: 10) {
                                AgentMark(agent: choice, size: 28)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(agentLabel(choice))
                                        .foregroundStyle(OperonPalette.text)
                                    if !usage.isEmpty {
                                        AgentLaunchUsageSubtitle(entries: usage)
                                    }
                                }
                                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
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
                } header: {
                    HStack {
                        Text("新しいセッション")
                        Spacer()
                        if !manager.accountUsage.isEmpty {
                            Button {
                                usageSheetTarget = UsageSheetTarget(selectionId: nil)
                            } label: {
                                Label("プラン・使用量", systemImage: "gauge.with.dots.needle.67percent")
                                    .font(.caption.weight(.medium))
                                    .textCase(nil)
                            }
                            .foregroundStyle(OperonPalette.accent)
                        }
                    }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(OperonPalette.bgWindow)
        .refreshable { manager.refreshSnapshot() }
        .navigationTitle(manager.project(projectId)?.name ?? "プロジェクト")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let project = manager.project(projectId) {
                ToolbarItem(placement: .principal) {
                    let groupName = SessionBreadcrumb.groupName(forProjectId: project.id, groups: manager.groups)
                    VStack(spacing: 1) {
                        if let groupName {
                            Text(groupName)
                                .font(.caption2)
                                .foregroundStyle(OperonPalette.textMuted)
                                .lineLimit(1)
                        }
                        WorkspaceTitle(name: project.name, appearance: project.appearance, fallback: project.fallbackIcon)
                    }
                }
            }
        }
        .sheet(item: $pickingModelForAgent) { target in
            LaunchModelSheet(agent: target.agent) { selectedModel in
                launch(target.agent, model: selectedModel)
            }
        }
        .sheet(item: $usageSheetTarget) { target in
            AccountUsageSheet(initialSelectionId: target.selectionId)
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
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss
    let agent: String
    let onLaunch: (String?) -> Void
    @State private var searchText = ""
    @State private var customModel = ""
    @State private var showingManualInput = false

    private var options: [RemoteModelOption] {
        manager.launchModels[agent] ?? []
    }

    private var defaultOption: RemoteModelOption? {
        options.first(where: \.cliDefault)
    }

    private var sections: [ModelOptionSection] {
        ModelOptionSection.sections(from: options, query: searchText)
    }

    private var typedCandidate: String? {
        ModelOptionSection.typedEntry(for: searchText, existing: options)
    }

    var body: some View {
        let usage = manager.usageEntries(forAgent: agent)
        let listView = List {
            if !usage.isEmpty {
                Section("プラン・使用量") {
                    ForEach(usage) { entry in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack(spacing: 6) {
                                Image(systemName: AccountBadgeSymbol.systemName(for: entry.badge))
                                    .font(.caption)
                                    .foregroundStyle(entry.accentColor)
                                Text(entry.name)
                                    .font(.caption.weight(.semibold))
                                    .foregroundStyle(OperonPalette.text)
                                if entry.isApi {
                                    Text("API")
                                        .font(.caption2.weight(.semibold))
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1)
                                        .background(OperonPalette.bgElevated, in: RoundedRectangle(cornerRadius: 4))
                                } else if let plan = entry.plan {
                                    Text(plan)
                                        .font(.caption2.weight(.semibold))
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1)
                                        .background(OperonPalette.bgElevated, in: RoundedRectangle(cornerRadius: 4))
                                }
                            }
                            AgentLaunchUsageSubtitle(entries: [entry])
                        }
                        .padding(.vertical, 2)
                    }
                }
            }

            Section {
                Button {
                    dismiss()
                    onLaunch("")
                } label: {
                    HStack(spacing: 10) {
                        AgentMark(agent: agent, size: 22)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("既定（CLI に任せる）")
                                .foregroundStyle(OperonPalette.text)
                            if let defaultOption {
                                Text("現在: \(defaultOption.label)")
                                    .font(.caption)
                                    .foregroundStyle(OperonPalette.textMuted)
                            }
                        }
                        Spacer()
                        Image(systemName: "play.fill")
                            .font(.caption)
                            .foregroundStyle(OperonPalette.accent)
                    }
                }
            }

            if options.isEmpty {
                Section {
                    HStack(spacing: 12) {
                        if manager.isRefreshingModels {
                            ProgressView()
                            Text("Mac からモデル一覧を取得中…")
                                .font(.subheadline)
                                .foregroundStyle(OperonPalette.textMuted)
                        } else {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("モデル一覧がまだ取得されていません。")
                                    .font(.subheadline)
                                    .foregroundStyle(OperonPalette.textMuted)
                                Button {
                                    manager.refreshModels()
                                } label: {
                                    Label("Mac から再取得", systemImage: "arrow.clockwise")
                                        .font(.subheadline.weight(.medium))
                                }
                                .buttonStyle(.bordered)
                                .tint(OperonPalette.accent)
                                .disabled(!manager.phase.isOnline)
                            }
                        }
                    }
                    .padding(.vertical, 4)
                }
            } else {
                ForEach(sections) { section in
                    Section(section.title) {
                        ForEach(section.options) { option in
                            Button {
                                dismiss()
                                onLaunch(option.id)
                            } label: {
                                HStack(alignment: .center, spacing: 8) {
                                    VStack(alignment: .leading, spacing: 2) {
                                        HStack(spacing: 6) {
                                            Text(option.label)
                                                .foregroundStyle(OperonPalette.text)
                                            if option.cliDefault {
                                                Text("既定")
                                                    .font(.caption2.weight(.semibold))
                                                    .foregroundStyle(OperonPalette.accent)
                                                    .padding(.horizontal, 5)
                                                    .padding(.vertical, 1)
                                                    .background(
                                                        OperonPalette.accent.opacity(0.16),
                                                        in: Capsule()
                                                    )
                                            }
                                        }
                                        if let detail = option.detail, !detail.isEmpty {
                                            Text(detail)
                                                .font(.caption)
                                                .foregroundStyle(OperonPalette.textMuted)
                                                .lineLimit(2)
                                        }
                                        if option.label != option.id {
                                            Text(option.id)
                                                .font(.caption2.monospaced())
                                                .foregroundStyle(OperonPalette.textMuted)
                                        }
                                    }
                                    Spacer()
                                }
                                .contentShape(Rectangle())
                            }
                        }
                    }
                }
            }

            if let typedCandidate {
                Section {
                    Button {
                        dismiss()
                        onLaunch(typedCandidate)
                    } label: {
                        Label("「\(typedCandidate)」で起動", systemImage: "arrow.up.right.circle.fill")
                            .foregroundStyle(OperonPalette.accent)
                    }
                }
            }

            Section {
                DisclosureGroup("モデル ID を直接指定", isExpanded: $showingManualInput) {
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
        }

        NavigationStack {
            Group {
                if options.count > 5 {
                    listView
                        .searchable(text: $searchText, prompt: "モデルを検索・絞り込み")
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                } else {
                    listView
                }
            }
            .navigationTitle("\(agentLabel(agent)) のモデル")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    HStack(spacing: 8) {
                        AgentMark(agent: agent, size: 22)
                        Text("\(agentLabel(agent)) のモデル")
                            .font(.headline)
                            .lineLimit(1)
                    }
                }
                ToolbarItem(placement: .cancellationAction) {
                    Button("キャンセル") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        manager.refreshModels()
                    } label: {
                        if manager.isRefreshingModels {
                            ProgressView()
                        } else {
                            Image(systemName: "arrow.clockwise")
                        }
                    }
                    .accessibilityLabel("モデル一覧を更新")
                    .disabled(!manager.phase.isOnline || manager.isRefreshingModels)
                }
            }
            .onAppear {
                if options.isEmpty && manager.phase.isOnline && !manager.isRefreshingModels {
                    manager.refreshModels()
                }
            }
        }
    }
}

func agentLabel(_ agent: String) -> String {
    switch agent {
    case "terminal", "existing terminal": return "ターミナル"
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
