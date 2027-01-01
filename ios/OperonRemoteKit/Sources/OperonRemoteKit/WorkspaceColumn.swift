import Foundation

/// Matches the Mac's three status tiles. An unread answer can need attention
/// even when the agent has already become idle or resumed work.
public enum WorkspaceStatus: CaseIterable, Sendable {
    case needsYou, busy, idle

    public func includes(_ session: RemoteSessionEntry) -> Bool {
        let bucket = SessionStatusBucket(state: session.state)
        switch self {
        case .needsYou: return session.unread || bucket == .waiting || bucket == .error
        case .busy: return bucket == .working
        case .idle: return bucket == .done || bucket == .notStarted
        }
    }

    /// How many of `sessions` are in each status. The tiles and the project
    /// and group headings all count with this.
    public static func counts(of sessions: [RemoteSessionEntry]) -> [WorkspaceStatus: Int] {
        Dictionary(uniqueKeysWithValues: allCases.map { status in
            (status, sessions.filter(status.includes).count)
        })
    }
}

public enum WorkspaceAgent: String, CaseIterable, Sendable {
    case claude, codex, gemini, opencode, grok, other

    public init(_ agent: String) {
        self = Self(rawValue: agent) ?? .other
    }
}

public struct WorkspaceFilter: Equatable, Sendable {
    public var statuses: Set<WorkspaceStatus> = []
    public var agents: Set<WorkspaceAgent> = []

    public init() {}

    public var isActive: Bool { !statuses.isEmpty || !agents.isEmpty }

    public func includesAgent(_ session: RemoteSessionEntry) -> Bool {
        agents.isEmpty || agents.contains(WorkspaceAgent(session.agent))
    }

    public func matches(_ session: RemoteSessionEntry) -> Bool {
        includesAgent(session) && (statuses.isEmpty || statuses.contains { $0.includes(session) })
    }
}

/// The hosts before change 407 sent group membership and a flat project
/// order. New hosts also place empty groups among standalone projects.
public enum WorkspaceItem: Identifiable, Equatable, Sendable {
    case group(RemoteGroupEntry, [RemoteProjectEntry])
    case project(RemoteProjectEntry)

    public var id: String {
        switch self {
        case .group(let group, _): return group.id
        case .project(let project): return project.id
        }
    }
}

/// Build the tree before applying filters. Filtering must never change the
/// stored fold state or move an empty group's neighbours.
public struct WorkspaceColumn: Sendable {
    public let items: [WorkspaceItem]
    public let sessions: [String: [RemoteSessionEntry]]
    public let counts: [WorkspaceStatus: Int]
    public let matchCount: Int

    /// The quick switcher uses the same order as the expanded sidebar.
    public var orderedProjects: [RemoteProjectEntry] {
        items.flatMap { item in
            switch item {
            case .group(_, let members): return members
            case .project(let project): return [project]
            }
        }
    }

    public init(projects: [RemoteProjectEntry], groups: [RemoteGroupEntry],
                openSessions: [RemoteSessionEntry], filter: WorkspaceFilter) {
        let chosen = openSessions.filter(filter.includesAgent)
        counts = WorkspaceStatus.counts(of: chosen)
        let matches = chosen.filter(filter.matches)
        let byProject = Dictionary(grouping: matches, by: \.project_id)
        sessions = byProject
        matchCount = matches.count

        let grouped = Set(groups.flatMap(\.projects))
        let registered = projects.filter { !$0.unsorted }
        let byId = Dictionary(registered.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        var ordered = registered.filter { !grouped.contains($0.id) }.map(WorkspaceItem.project)
        for (index, group) in groups.enumerated() {
            let position = min(max(group.position ?? index, 0), ordered.count)
            ordered.insert(.group(group, group.projects.compactMap { byId[$0] }), at: position)
        }
        if let unsorted = projects.first(where: \.unsorted) {
            ordered.insert(.project(unsorted), at: 0)
        }
        items = !filter.isActive ? ordered : ordered.compactMap { item in
            switch item {
            case .project(let project):
                return byProject[project.id] == nil ? nil : item
            case .group(let group, let members):
                let visible = members.filter { byProject[$0.id] != nil }
                return visible.isEmpty ? nil : .group(group, visible)
            }
        }
    }
}

public extension RemoteSessionEntry {
    /// Without the context used and the time worked: equal for as long as the
    /// session only goes on working.
    var withoutMeters: RemoteSessionEntry {
        RemoteSessionEntry(
            id: id, project_id: project_id, name: name, agent: agent, branch: branch, state: state,
            archived: archived, pinned: pinned, unread: unread
        )
    }

    /// Like working_time_label on Mac, use whole minutes and then hours.
    /// The timestamp is fixed during a turn. No polling of the host is needed.
    func workingTime(at date: Date, locale: Locale = .current) -> String? {
        guard state == "working", let start = working_since else { return nil }
        let elapsed = date.timeIntervalSince1970 - Double(start)
        guard elapsed >= 60 else { return nil }
        let minutes = Int64(elapsed / 60)
        if minutes < 60 {
            return KitL10n.format("%lld 分", locale: locale, minutes)
        }
        let hours = minutes / 60
        return KitL10n.format("%lld 時間", locale: locale, hours)
    }
}

/// Human-readable hierarchy label (`Group › Project` + session name) so every
/// session row and header identifies which project and task it belongs to.
public struct SessionBreadcrumb: Equatable, Sendable {
    public let groupName: String?
    public let projectName: String
    public let sessionName: String

    public init(groupName: String?, projectName: String, sessionName: String) {
        let trimmedGroup = groupName?.trimmingCharacters(in: .whitespacesAndNewlines)
        self.groupName = (trimmedGroup?.isEmpty == false) ? trimmedGroup : nil
        self.projectName = projectName
        self.sessionName = sessionName
    }

    public var locationText: String {
        if let groupName {
            return "\(groupName) › \(projectName)"
        }
        return projectName
    }

    public static func groupName(forProjectId projectId: String, groups: [RemoteGroupEntry]) -> String? {
        guard let name = groups.first(where: { $0.projects.contains(projectId) })?.name
            .trimmingCharacters(in: .whitespacesAndNewlines),
              !name.isEmpty else {
            return nil
        }
        return name
    }

    public static func resolve(
        session: RemoteSessionEntry,
        projects: [RemoteProjectEntry],
        groups: [RemoteGroupEntry]
    ) -> SessionBreadcrumb {
        let projectName = projects.first(where: { $0.id == session.project_id })?.name ?? "Workspace"
        let groupName = groupName(forProjectId: session.project_id, groups: groups)
        return SessionBreadcrumb(
            groupName: groupName,
            projectName: projectName,
            sessionName: session.name
        )
    }
}

/// Groups and filters discovered CLI models to match the Mac model picker order.
public struct ModelOptionSection: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let options: [RemoteModelOption]

    public init(id: String, title: String, options: [RemoteModelOption]) {
        self.id = id
        self.title = title
        self.options = options
    }

    public static func title(for group: String, locale: Locale = .current) -> String {
        switch group {
        case "latest":
            return KitL10n.string("最新", locale: locale)
        case "earlier":
            return KitL10n.string("以前のバージョン", locale: locale)
        case "typed":
            return KitL10n.string("入力したモデル", locale: locale)
        case "":
            return KitL10n.string("モデル", locale: locale)
        default:
            return group
        }
    }

    public static func sections(
        from options: [RemoteModelOption],
        query: String = "",
        locale: Locale = .current
    ) -> [ModelOptionSection] {
        let tokens = query
            .lowercased()
            .split(whereSeparator: { $0.isWhitespace })
            .map(String.init)
        let matched = tokens.isEmpty ? options : options.filter { option in
            let haystack = [
                option.id,
                option.label,
                option.detail ?? "",
                option.group ?? "",
            ].joined(separator: " ").lowercased()
            return tokens.allSatisfy { haystack.contains($0) }
        }
        guard !matched.isEmpty else { return [] }

        var groupKeys: [String] = []
        for option in matched {
            let key = option.group ?? ""
            if !groupKeys.contains(key) {
                groupKeys.append(key)
            }
        }
        func rank(_ key: String) -> Int {
            switch key {
            case "typed": return 2
            case "": return 1
            default: return 0
            }
        }
        let orderedKeys = groupKeys.enumerated().sorted { lhs, rhs in
            let lr = rank(lhs.element)
            let rr = rank(rhs.element)
            if lr != rr { return lr < rr }
            return lhs.offset < rhs.offset
        }.map(\.element)

        return orderedKeys.map { key in
            ModelOptionSection(
                id: key.isEmpty ? "__default__" : key,
                title: title(for: key, locale: locale),
                options: matched.filter { ($0.group ?? "") == key }
            )
        }
    }

    /// Safe single-word custom model entry matching Mac's `model_picker_typed_entry`.
    public static func typedEntry(for query: String, existing options: [RemoteModelOption]) -> String? {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              trimmed.count <= 128,
              !trimmed.contains(where: \.isWhitespace),
              !trimmed.hasPrefix("-"),
              options.allSatisfy({ $0.id != trimmed }),
              trimmed.unicodeScalars.allSatisfy({
                  let v = $0.value
                  return (0x30...0x39).contains(v)
                      || (0x41...0x5A).contains(v)
                      || (0x61...0x7A).contains(v)
                      || [0x2D, 0x2E, 0x2F, 0x3A, 0x40, 0x5F].contains(v)
              })
        else { return nil }
        return trimmed
    }
}
