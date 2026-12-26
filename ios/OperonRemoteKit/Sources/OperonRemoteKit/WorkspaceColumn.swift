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
}

public enum WorkspaceAgent: String, CaseIterable, Sendable {
    case codex, claude, gemini, opencode, grok, other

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
        counts = Dictionary(uniqueKeysWithValues: WorkspaceStatus.allCases.map { status in
            (status, chosen.filter(status.includes).count)
        })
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
    /// Like working_time_label on Mac, use whole minutes and then hours.
    /// The timestamp is fixed during a turn. No polling of the host is needed.
    func workingTime(at date: Date) -> String? {
        guard state == "working", let start = working_since else { return nil }
        let elapsed = date.timeIntervalSince1970 - Double(start)
        guard elapsed >= 60 else { return nil }
        let minutes = Int(elapsed / 60)
        return minutes < 60 ? "\(minutes)分" : "\(minutes / 60)時間"
    }
}
