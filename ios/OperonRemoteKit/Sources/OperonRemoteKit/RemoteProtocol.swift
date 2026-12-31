import Foundation

public enum RemotePermissionMode: String, Codable, CaseIterable, Sendable {
    case readOnly = "read_only"
    case chatAndApprove = "chat_and_approve"
    case fullControl = "full_control"

    public var displayLabel: String {
        displayLabel(locale: .current)
    }

    public func displayLabel(locale: Locale = .current) -> String {
        switch self {
        case .readOnly:
            return KitL10n.string("読み取り専用", locale: locale)
        case .chatAndApprove:
            return KitL10n.string("対話と承認", locale: locale)
        case .fullControl:
            return KitL10n.string("フル操作", locale: locale)
        }
    }

    public var allowsChatAndApprove: Bool {
        self == .chatAndApprove || self == .fullControl
    }

    public var allowsFullControl: Bool {
        self == .fullControl
    }
}

public enum ApprovalAction: String, Codable, Sendable {
    case approve
    case deny
    case enter
    case escape
    case ctrlC = "ctrl_c"
    case up
    case down
    case tab
    case backTab = "back_tab"
    case space
    case digit1 = "digit_1"
    case digit2 = "digit_2"
    case digit3 = "digit_3"
    case digit4 = "digit_4"
}

public enum RemoteCommand: Codable, Equatable, Sendable {
    case getSnapshot(requestId: String)
    case getSessionDetail(requestId: String, sessionId: String, tailLines: Int = 120)
    case subscribeTerminal(requestId: String, sessionId: String)
    case unsubscribeTerminal(requestId: String, sessionId: String)
    case getTerminalHistory(requestId: String, sessionId: String, beforeLine: Int)
    case sendPrompt(requestId: String, sessionId: String, text: String)
    case sendApproval(requestId: String, sessionId: String, action: ApprovalAction)
    case sendRawInput(requestId: String, sessionId: String, data: String, paste: Bool = false)
    case resizeTerminal(requestId: String, sessionId: String, cols: UInt16, rows: UInt16)
    case scrollTerminal(requestId: String, sessionId: String, lines: Int16)
    /// Change 358: start `agent` (a launch choice) in the project's own folder,
    /// optionally overriding its `--model`.
    case createSession(requestId: String, projectId: String, agent: String, model: String? = nil)
    /// Change 358: a new, empty project group.
    case createGroup(requestId: String, name: String)
    /// Change 358: register a Mac folder as a project, inside a group when one is named.
    case addProject(requestId: String, path: String, groupId: String?)
    /// Archive (close the Mac tab) or unarchive (reopen it) for a live session.
    case setSessionArchived(requestId: String, sessionId: String, archived: Bool)
    /// Stop a running session's tmux process.
    case stopSession(requestId: String, sessionId: String)
    /// Restart (relaunch) a stopped/failed/lost session on the Mac host.
    case restartSession(requestId: String, sessionId: String)
    /// Name a session, as the rename on its Mac tab does (change 434).
    case renameSession(requestId: String, sessionId: String, name: String)
    /// Request the structured waiting/approval inbox across all open projects.
    case getWaitingInbox(requestId: String)
    /// Trigger a local refresh of plan usage and token meters on the Mac host.
    case refreshUsage(requestId: String)
    /// Trigger a local refresh of discovered CLI agent models on the Mac host.
    case refreshModels(requestId: String)
    /// Read a chunk of a file within a session's workspace folder.
    case readRemoteFile(requestId: String, sessionId: String, path: String, offset: UInt64 = 0, maxBytes: UInt32? = nil)
    /// List non-sensitive files within a session's workspace folder.
    case listSessionFiles(requestId: String, sessionId: String, query: String? = nil)
    case ping(ts: UInt64)

    private enum CodingKeys: String, CodingKey {
        case type
        case request_id
        case session_id
        case tail_lines
        case before_line
        case text
        case action
        case data
        case paste
        case cols
        case rows
        case lines
        case ts
        case project_id
        case agent
        case model
        case name
        case path
        case group_id
        case archived
        case offset
        case max_bytes
        case query
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .getSnapshot(let requestId):
            try c.encode("get_snapshot", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
        case .getSessionDetail(let requestId, let sessionId, let tailLines):
            try c.encode("get_session_detail", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(tailLines, forKey: .tail_lines)
        case .subscribeTerminal(let requestId, let sessionId):
            try c.encode("subscribe_terminal", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
        case .unsubscribeTerminal(let requestId, let sessionId):
            try c.encode("unsubscribe_terminal", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
        case .getTerminalHistory(let requestId, let sessionId, let beforeLine):
            try c.encode("get_terminal_history", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(max(0, beforeLine), forKey: .before_line)
        case .sendPrompt(let requestId, let sessionId, let text):
            try c.encode("send_prompt", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(text, forKey: .text)
        case .sendApproval(let requestId, let sessionId, let action):
            try c.encode("send_approval", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(action, forKey: .action)
        case .sendRawInput(let requestId, let sessionId, let data, let paste):
            try c.encode("send_raw_input", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(data, forKey: .data)
            if paste {
                try c.encode(true, forKey: .paste)
            }
        case .resizeTerminal(let requestId, let sessionId, let cols, let rows):
            try c.encode("resize_terminal", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(cols, forKey: .cols)
            try c.encode(rows, forKey: .rows)
        case .scrollTerminal(let requestId, let sessionId, let lines):
            try c.encode("scroll_terminal", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(lines, forKey: .lines)
        case .createSession(let requestId, let projectId, let agent, let model):
            try c.encode("create_session", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(projectId.lowercased(), forKey: .project_id)
            try c.encode(agent, forKey: .agent)
            try c.encodeIfPresent(model, forKey: .model)
        case .createGroup(let requestId, let name):
            try c.encode("create_group", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(name, forKey: .name)
        case .addProject(let requestId, let path, let groupId):
            try c.encode("add_project", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(path, forKey: .path)
            try c.encodeIfPresent(groupId?.lowercased(), forKey: .group_id)
        case .setSessionArchived(let requestId, let sessionId, let archived):
            try c.encode("set_session_archived", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(archived, forKey: .archived)
        case .stopSession(let requestId, let sessionId):
            try c.encode("stop_session", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
        case .restartSession(let requestId, let sessionId):
            try c.encode("restart_session", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
        case .renameSession(let requestId, let sessionId, let name):
            try c.encode("rename_session", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(name, forKey: .name)
        case .getWaitingInbox(let requestId):
            try c.encode("get_waiting_inbox", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
        case .refreshUsage(let requestId):
            try c.encode("refresh_usage", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
        case .refreshModels(let requestId):
            try c.encode("refresh_models", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
        case .readRemoteFile(let requestId, let sessionId, let path, let offset, let maxBytes):
            try c.encode("read_remote_file", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encode(path, forKey: .path)
            try c.encode(offset, forKey: .offset)
            try c.encodeIfPresent(maxBytes, forKey: .max_bytes)
        case .listSessionFiles(let requestId, let sessionId, let query):
            try c.encode("list_session_files", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId.lowercased(), forKey: .session_id)
            try c.encodeIfPresent(query, forKey: .query)
        case .ping(let ts):
            try c.encode("ping", forKey: .type)
            try c.encode(ts, forKey: .ts)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "get_snapshot":
            self = .getSnapshot(requestId: try c.decode(String.self, forKey: .request_id))
        case "get_session_detail":
            self = .getSessionDetail(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                tailLines: try c.decodeIfPresent(Int.self, forKey: .tail_lines) ?? 120
            )
        case "subscribe_terminal":
            self = .subscribeTerminal(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id)
            )
        case "unsubscribe_terminal":
            self = .unsubscribeTerminal(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id)
            )
        case "get_terminal_history":
            self = .getTerminalHistory(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                beforeLine: try c.decode(Int.self, forKey: .before_line)
            )
        case "send_prompt":
            self = .sendPrompt(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                text: try c.decode(String.self, forKey: .text)
            )
        case "send_approval":
            self = .sendApproval(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                action: try c.decode(ApprovalAction.self, forKey: .action)
            )
        case "send_raw_input":
            self = .sendRawInput(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                data: try c.decode(String.self, forKey: .data),
                paste: try c.decodeIfPresent(Bool.self, forKey: .paste) ?? false
            )
        case "resize_terminal":
            self = .resizeTerminal(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                cols: try c.decode(UInt16.self, forKey: .cols),
                rows: try c.decode(UInt16.self, forKey: .rows)
            )
        case "scroll_terminal":
            self = .scrollTerminal(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                lines: try c.decode(Int16.self, forKey: .lines)
            )
        case "create_session":
            self = .createSession(
                requestId: try c.decode(String.self, forKey: .request_id),
                projectId: try c.decode(String.self, forKey: .project_id),
                agent: try c.decode(String.self, forKey: .agent),
                model: try c.decodeIfPresent(String.self, forKey: .model)
            )
        case "create_group":
            self = .createGroup(
                requestId: try c.decode(String.self, forKey: .request_id),
                name: try c.decode(String.self, forKey: .name)
            )
        case "add_project":
            self = .addProject(
                requestId: try c.decode(String.self, forKey: .request_id),
                path: try c.decode(String.self, forKey: .path),
                groupId: try c.decodeIfPresent(String.self, forKey: .group_id)
            )
        case "set_session_archived":
            self = .setSessionArchived(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                archived: try c.decode(Bool.self, forKey: .archived)
            )
        case "stop_session":
            self = .stopSession(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id)
            )
        case "restart_session":
            self = .restartSession(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id)
            )
        case "rename_session":
            self = .renameSession(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                name: try c.decode(String.self, forKey: .name)
            )
        case "get_waiting_inbox":
            self = .getWaitingInbox(
                requestId: try c.decode(String.self, forKey: .request_id)
            )
        case "refresh_usage":
            self = .refreshUsage(
                requestId: try c.decode(String.self, forKey: .request_id)
            )
        case "refresh_models":
            self = .refreshModels(
                requestId: try c.decode(String.self, forKey: .request_id)
            )
        case "read_remote_file":
            self = .readRemoteFile(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                path: try c.decode(String.self, forKey: .path),
                offset: try c.decodeIfPresent(UInt64.self, forKey: .offset) ?? 0,
                maxBytes: try c.decodeIfPresent(UInt32.self, forKey: .max_bytes)
            )
        case "list_session_files":
            self = .listSessionFiles(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                query: try c.decodeIfPresent(String.self, forKey: .query)
            )
        case "ping":
            self = .ping(ts: try c.decode(UInt64.self, forKey: .ts))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: c,
                debugDescription: "Unknown remote command type: \(type)"
            )
        }
    }
}

/// Optional display hints. Ignore unsupported hints independently, so an
/// unfamiliar icon cannot make the whole workspace disappear.
public struct RemoteAppearance: Codable, Equatable, Sendable {
    public let art: String?
    public let glyph: String?
    public let rgb: [UInt8]?
    public let thumbnail: String?

    private enum CodingKeys: CodingKey { case art, glyph, rgb, thumbnail }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let key = try? c.decode(String.self, forKey: .art)
        art = key.flatMap { name in
            // This will be looked up only in the app's project-icons folder.
            guard (1...64).contains(name.utf8.count),
                  name.utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 95 })
            else { return nil }
            return name
        }
        let mark = try? c.decode(String.self, forKey: .glyph)
        glyph = mark.flatMap { text in
            guard text.unicodeScalars.count == 1, let scalar = text.unicodeScalars.first,
                  (0xE000...0xF8FF).contains(scalar.value) else { return nil }
            return text
        }
        let color = try? c.decode([UInt8].self, forKey: .rgb)
        rgb = color?.count == 3 ? color : nil
        let png = try? c.decode(String.self, forKey: .thumbnail)
        thumbnail = png.flatMap { $0.utf8.count <= 8192 ? $0 : nil }
    }
}

public struct RemoteProjectEntry: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    /// The host's 「未分類」 project (change 358).
    public let unsorted: Bool
    public let appearance: RemoteAppearance?

    public init(id: String, name: String, unsorted: Bool = false, appearance: RemoteAppearance? = nil) {
        self.id = id
        self.name = name
        self.unsorted = unsorted
        self.appearance = unsorted ? nil : appearance
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, unsorted, appearance
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        unsorted = try c.decodeIfPresent(Bool.self, forKey: .unsorted) ?? false
        appearance = unsorted ? nil : try? c.decode(RemoteAppearance.self, forKey: .appearance)
    }
}

/// A project group of the host's session column, members in order (change 358).
public struct RemoteGroupEntry: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let projects: [String]
    public let position: Int?
    public let appearance: RemoteAppearance?

    public init(id: String, name: String, projects: [String], position: Int? = nil, appearance: RemoteAppearance? = nil) {
        self.id = id
        self.name = name
        self.projects = projects
        self.position = position
        self.appearance = appearance
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, projects, position, appearance
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        projects = try c.decodeIfPresent([String].self, forKey: .projects) ?? []
        position = try? c.decode(Int.self, forKey: .position)
        appearance = try? c.decode(RemoteAppearance.self, forKey: .appearance)
    }
}

public struct RemoteSessionEntry: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let project_id: String
    public let name: String
    public let agent: String
    public let branch: String?
    public let state: String
    public let working_since: UInt64?
    public let context_percent: UInt8?
    public let archived: Bool
    public let pinned: Bool
    public let unread: Bool

    public init(
        id: String,
        project_id: String,
        name: String,
        agent: String,
        branch: String?,
        state: String,
        working_since: UInt64? = nil,
        context_percent: UInt8? = nil,
        archived: Bool = false,
        pinned: Bool = false,
        unread: Bool = false
    ) {
        self.id = id
        self.project_id = project_id
        self.name = name
        self.agent = agent
        self.branch = branch
        self.state = state
        self.working_since = working_since
        self.context_percent = context_percent
        self.archived = archived
        self.pinned = pinned
        self.unread = unread
    }

    private enum CodingKeys: String, CodingKey {
        case id, project_id, name, agent, branch, state, working_since, context_percent, archived, pinned, unread
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        project_id = try c.decode(String.self, forKey: .project_id)
        name = try c.decode(String.self, forKey: .name)
        agent = try c.decode(String.self, forKey: .agent)
        branch = try c.decodeIfPresent(String.self, forKey: .branch)
        state = try c.decode(String.self, forKey: .state)
        working_since = try c.decodeIfPresent(UInt64.self, forKey: .working_since)
        context_percent = try c.decodeIfPresent(UInt8.self, forKey: .context_percent)
        archived = try c.decodeIfPresent(Bool.self, forKey: .archived) ?? false
        pinned = (try? c.decode(Bool.self, forKey: .pinned)) ?? false
        unread = (try? c.decode(Bool.self, forKey: .unread)) ?? false
    }
}

public struct RemoteModelOption: Codable, Equatable, Identifiable, Hashable, Sendable {
    public let id: String
    public let label: String
    public let detail: String?
    public let group: String?
    public let cliDefault: Bool

    public init(
        id: String,
        label: String,
        detail: String? = nil,
        group: String? = nil,
        cliDefault: Bool = false
    ) {
        self.id = id
        self.label = label
        self.detail = detail
        self.group = group
        self.cliDefault = cliDefault
    }

    private enum CodingKeys: String, CodingKey {
        case id
        case label
        case detail
        case group
        case cliDefault = "cli_default"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = try c.decode(String.self, forKey: .label)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        group = try c.decodeIfPresent(String.self, forKey: .group)
        cliDefault = try c.decodeIfPresent(Bool.self, forKey: .cliDefault) ?? false
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(label, forKey: .label)
        try c.encodeIfPresent(detail, forKey: .detail)
        try c.encodeIfPresent(group, forKey: .group)
        if cliDefault {
            try c.encode(true, forKey: .cliDefault)
        }
    }
}

public struct RemoteUsageWindow: Codable, Equatable, Sendable {
    public let usedTenths: UInt16
    public let resetsAt: UInt64?

    public init(usedTenths: UInt16, resetsAt: UInt64? = nil) {
        self.usedTenths = usedTenths
        self.resetsAt = resetsAt
    }

    private enum CodingKeys: String, CodingKey {
        case usedTenths = "used_tenths"
        case resetsAt = "resets_at"
    }
}

public struct RemoteQuotaBucket: Codable, Equatable, Identifiable, Sendable {
    public let key: String
    public let label: String
    public let pool: String?
    public let window: RemoteUsageWindow

    public var id: String { key }

    public init(key: String, label: String, pool: String? = nil, window: RemoteUsageWindow) {
        self.key = key
        self.label = label
        self.pool = pool
        self.window = window
    }
}

public struct RemoteTokenWindow: Codable, Equatable, Sendable {
    public let calls: UInt64
    public let inputTokens: UInt64
    public let cachedTokens: UInt64
    public let outputTokens: UInt64
    public let costMilliUsd: UInt64

    public static let empty = RemoteTokenWindow()

    public init(
        calls: UInt64 = 0,
        inputTokens: UInt64 = 0,
        cachedTokens: UInt64 = 0,
        outputTokens: UInt64 = 0,
        costMilliUsd: UInt64 = 0
    ) {
        self.calls = calls
        self.inputTokens = inputTokens
        self.cachedTokens = cachedTokens
        self.outputTokens = outputTokens
        self.costMilliUsd = costMilliUsd
    }

    private enum CodingKeys: String, CodingKey {
        case calls
        case inputTokens = "input_tokens"
        case cachedTokens = "cached_tokens"
        case outputTokens = "output_tokens"
        case costMilliUsd = "cost_milli_usd"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        calls = try c.decodeIfPresent(UInt64.self, forKey: .calls) ?? 0
        inputTokens = try c.decodeIfPresent(UInt64.self, forKey: .inputTokens) ?? 0
        cachedTokens = try c.decodeIfPresent(UInt64.self, forKey: .cachedTokens) ?? 0
        outputTokens = try c.decodeIfPresent(UInt64.self, forKey: .outputTokens) ?? 0
        costMilliUsd = try c.decodeIfPresent(UInt64.self, forKey: .costMilliUsd) ?? 0
    }
}

public struct RemoteProviderTokens: Codable, Equatable, Sendable {
    public let last5h: RemoteTokenWindow
    public let last24h: RemoteTokenWindow
    public let last7d: RemoteTokenWindow

    public init(
        last5h: RemoteTokenWindow = .empty,
        last24h: RemoteTokenWindow = .empty,
        last7d: RemoteTokenWindow = .empty
    ) {
        self.last5h = last5h
        self.last24h = last24h
        self.last7d = last7d
    }

    private enum CodingKeys: String, CodingKey {
        case last5h = "last_5h"
        case last24h = "last_24h"
        case last7d = "last_7d"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        last5h = try c.decodeIfPresent(RemoteTokenWindow.self, forKey: .last5h) ?? .empty
        last24h = try c.decodeIfPresent(RemoteTokenWindow.self, forKey: .last24h) ?? .empty
        last7d = try c.decodeIfPresent(RemoteTokenWindow.self, forKey: .last7d) ?? .empty
    }
}

public enum RemoteCodexCredits: Codable, Equatable, Sendable {
    case unlimited
    case balance(milliUsd: Int64)
    case available

    private enum CodingKeys: String, CodingKey {
        case kind
        case milliUsd = "milli_usd"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .unlimited:
            try c.encode("unlimited", forKey: .kind)
        case .balance(let milliUsd):
            try c.encode("balance", forKey: .kind)
            try c.encode(milliUsd, forKey: .milliUsd)
        case .available:
            try c.encode("available", forKey: .kind)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "unlimited":
            self = .unlimited
        case "balance":
            self = .balance(milliUsd: try c.decode(Int64.self, forKey: .milliUsd))
        case "available":
            self = .available
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .kind,
                in: c,
                debugDescription: "Unknown credits kind: \(kind)"
            )
        }
    }
}

public struct RemoteAccountUsageEntry: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let agent: String
    public let name: String
    public let badge: String?
    public let accentRgb: [UInt8]?
    public let isApi: Bool
    public let plan: String?
    public let source: String?
    public let recordedAt: UInt64?
    public let fiveHour: RemoteUsageWindow?
    public let sevenDay: RemoteUsageWindow?
    public let buckets: [RemoteQuotaBucket]
    public let limitReached: Bool
    public let extraUsage: Bool?
    public let credits: RemoteCodexCredits?
    public let apiCostMilliUsd: UInt64?
    public let activeSessions: Int
    public let activeTokens: UInt64
    public let activeCostMilliUsd: UInt64
    public let providerTokens: RemoteProviderTokens?
    public let reportsUsage: Bool
    public let hasAlternative: Bool
    public let telemetryHint: String?

    public init(
        id: String,
        agent: String,
        name: String,
        badge: String? = nil,
        accentRgb: [UInt8]? = nil,
        isApi: Bool = false,
        plan: String? = nil,
        source: String? = nil,
        recordedAt: UInt64? = nil,
        fiveHour: RemoteUsageWindow? = nil,
        sevenDay: RemoteUsageWindow? = nil,
        buckets: [RemoteQuotaBucket] = [],
        limitReached: Bool = false,
        extraUsage: Bool? = nil,
        credits: RemoteCodexCredits? = nil,
        apiCostMilliUsd: UInt64? = nil,
        activeSessions: Int = 0,
        activeTokens: UInt64 = 0,
        activeCostMilliUsd: UInt64 = 0,
        providerTokens: RemoteProviderTokens? = nil,
        reportsUsage: Bool = false,
        hasAlternative: Bool = false,
        telemetryHint: String? = nil
    ) {
        self.id = id
        self.agent = agent
        self.name = name
        self.badge = badge
        self.accentRgb = accentRgb
        self.isApi = isApi
        self.plan = plan
        self.source = source
        self.recordedAt = recordedAt
        self.fiveHour = fiveHour
        self.sevenDay = sevenDay
        self.buckets = buckets
        self.limitReached = limitReached
        self.extraUsage = extraUsage
        self.credits = credits
        self.apiCostMilliUsd = apiCostMilliUsd
        self.activeSessions = activeSessions
        self.activeTokens = activeTokens
        self.activeCostMilliUsd = activeCostMilliUsd
        self.providerTokens = providerTokens
        self.reportsUsage = reportsUsage
        self.hasAlternative = hasAlternative
        self.telemetryHint = telemetryHint
    }

    private enum CodingKeys: String, CodingKey {
        case id, agent, name, badge, plan, source, buckets, credits
        case accentRgb = "accent_rgb"
        case isApi = "is_api"
        case recordedAt = "recorded_at"
        case fiveHour = "five_hour"
        case sevenDay = "seven_day"
        case limitReached = "limit_reached"
        case extraUsage = "extra_usage"
        case apiCostMilliUsd = "api_cost_milli_usd"
        case activeSessions = "active_sessions"
        case activeTokens = "active_tokens"
        case activeCostMilliUsd = "active_cost_milli_usd"
        case providerTokens = "provider_tokens"
        case reportsUsage = "reports_usage"
        case hasAlternative = "has_alternative"
        case telemetryHint = "telemetry_hint"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        agent = try c.decode(String.self, forKey: .agent)
        name = try c.decode(String.self, forKey: .name)
        badge = try? c.decode(String.self, forKey: .badge)
        let color = try? c.decode([UInt8].self, forKey: .accentRgb)
        accentRgb = color?.count == 3 ? color : nil
        isApi = try c.decodeIfPresent(Bool.self, forKey: .isApi) ?? false
        plan = try? c.decode(String.self, forKey: .plan)
        source = try? c.decode(String.self, forKey: .source)
        recordedAt = try? c.decode(UInt64.self, forKey: .recordedAt)
        fiveHour = try? c.decode(RemoteUsageWindow.self, forKey: .fiveHour)
        sevenDay = try? c.decode(RemoteUsageWindow.self, forKey: .sevenDay)
        buckets = (try? c.decode([RemoteQuotaBucket].self, forKey: .buckets)) ?? []
        limitReached = try c.decodeIfPresent(Bool.self, forKey: .limitReached) ?? false
        extraUsage = try? c.decode(Bool.self, forKey: .extraUsage)
        credits = try? c.decode(RemoteCodexCredits.self, forKey: .credits)
        apiCostMilliUsd = try? c.decode(UInt64.self, forKey: .apiCostMilliUsd)
        activeSessions = try c.decodeIfPresent(Int.self, forKey: .activeSessions) ?? 0
        activeTokens = try c.decodeIfPresent(UInt64.self, forKey: .activeTokens) ?? 0
        activeCostMilliUsd = try c.decodeIfPresent(UInt64.self, forKey: .activeCostMilliUsd) ?? 0
        providerTokens = try? c.decode(RemoteProviderTokens.self, forKey: .providerTokens)
        reportsUsage = try c.decodeIfPresent(Bool.self, forKey: .reportsUsage) ?? false
        hasAlternative = try c.decodeIfPresent(Bool.self, forKey: .hasAlternative) ?? false
        telemetryHint = try? c.decode(String.self, forKey: .telemetryHint)
    }
}

public struct ConversationPreview: Codable, Equatable, Sendable {
    public let user: String?
    public let assistant: String?

    public init(user: String?, assistant: String?) {
        self.user = user
        self.assistant = assistant
    }
}

public struct AgentMessage: Codable, Equatable, Sendable {
    public let role: String
    public let text: String

    public init(role: String, text: String) {
        self.role = role
        self.text = text
    }
}

public struct PromptOption: Codable, Equatable, Identifiable, Sendable {
    public let index: UInt8
    public let label: String
    public let selected: Bool
    public let action: String

    public var id: UInt8 { index }
    public var approvalAction: ApprovalAction? { ApprovalAction(rawValue: action) }

    public init(index: UInt8, label: String, selected: Bool = false, action: String) {
        self.index = index
        self.label = label
        self.selected = selected
        self.action = action
    }

    private enum CodingKeys: String, CodingKey {
        case index, label, selected, action
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        index = try c.decode(UInt8.self, forKey: .index)
        label = try c.decode(String.self, forKey: .label)
        selected = try c.decodeIfPresent(Bool.self, forKey: .selected) ?? false
        action = try c.decode(String.self, forKey: .action)
    }
}

public struct PendingPrompt: Codable, Equatable, Sendable {
    public let title: String
    public let detail: String?
    public let options: [PromptOption]

    public init(title: String, detail: String? = nil, options: [PromptOption] = []) {
        self.title = title
        self.detail = detail
        self.options = options
    }

    private enum CodingKeys: String, CodingKey {
        case title, detail, options
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        title = try c.decode(String.self, forKey: .title)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        options = try c.decodeIfPresent([PromptOption].self, forKey: .options) ?? []
    }
}

public struct AgentDigest: Codable, Equatable, Sendable {
    public let messages: [AgentMessage]
    public let pendingPrompt: PendingPrompt?
    public let activityLine: String?
    public let waitingSummary: String?

    public init(
        messages: [AgentMessage] = [],
        pendingPrompt: PendingPrompt? = nil,
        activityLine: String? = nil,
        waitingSummary: String? = nil
    ) {
        self.messages = messages
        self.pendingPrompt = pendingPrompt
        self.activityLine = activityLine
        self.waitingSummary = waitingSummary
    }

    private enum CodingKeys: String, CodingKey {
        case messages
        case pendingPrompt = "pending_prompt"
        case activityLine = "activity_line"
        case waitingSummary = "waiting_summary"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        messages = try c.decodeIfPresent([AgentMessage].self, forKey: .messages) ?? []
        pendingPrompt = try c.decodeIfPresent(PendingPrompt.self, forKey: .pendingPrompt)
        activityLine = try c.decodeIfPresent(String.self, forKey: .activityLine)
        waitingSummary = try c.decodeIfPresent(String.self, forKey: .waitingSummary)
    }
}

public struct WaitingInboxItem: Codable, Equatable, Identifiable, Sendable {
    public let sessionId: String
    public let projectId: String
    public let projectName: String
    public let sessionName: String
    public let agent: String
    public let state: String
    public let summary: String?
    public let pendingPrompt: PendingPrompt?

    public var id: String { sessionId }

    public init(
        sessionId: String,
        projectId: String,
        projectName: String,
        sessionName: String,
        agent: String,
        state: String,
        summary: String? = nil,
        pendingPrompt: PendingPrompt? = nil
    ) {
        self.sessionId = sessionId
        self.projectId = projectId
        self.projectName = projectName
        self.sessionName = sessionName
        self.agent = agent
        self.state = state
        self.summary = summary
        self.pendingPrompt = pendingPrompt
    }

    private enum CodingKeys: String, CodingKey {
        case sessionId = "session_id"
        case projectId = "project_id"
        case projectName = "project_name"
        case sessionName = "session_name"
        case agent
        case state
        case summary
        case pendingPrompt = "pending_prompt"
    }
}

public struct RemoteFileEntry: Codable, Equatable, Identifiable, Sendable {
    public let path: String
    public let fileKind: String
    public let sizeBytes: UInt64?

    public var id: String { path }

    public init(path: String, fileKind: String, sizeBytes: UInt64? = nil) {
        self.path = path
        self.fileKind = fileKind
        self.sizeBytes = sizeBytes
    }

    private enum CodingKeys: String, CodingKey {
        case path
        case fileKind = "file_kind"
        case sizeBytes = "size_bytes"
    }
}

public struct RemoteFileChunkPayload: Codable, Equatable, Sendable {
    public let requestId: String
    public let sessionId: String
    public let path: String
    public let name: String
    public let fileKind: String
    public let mimeType: String
    public let totalBytes: UInt64
    public let offset: UInt64
    public let nextOffset: UInt64?
    public let isText: Bool
    public let text: String?
    public let dataB64: String?
    public let truncated: Bool

    public init(
        requestId: String,
        sessionId: String,
        path: String,
        name: String,
        fileKind: String,
        mimeType: String,
        totalBytes: UInt64,
        offset: UInt64,
        nextOffset: UInt64? = nil,
        isText: Bool,
        text: String? = nil,
        dataB64: String? = nil,
        truncated: Bool = false
    ) {
        self.requestId = requestId
        self.sessionId = sessionId
        self.path = path
        self.name = name
        self.fileKind = fileKind
        self.mimeType = mimeType
        self.totalBytes = totalBytes
        self.offset = offset
        self.nextOffset = nextOffset
        self.isText = isText
        self.text = text
        self.dataB64 = dataB64
        self.truncated = truncated
    }

    private enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case sessionId = "session_id"
        case path
        case name
        case fileKind = "file_kind"
        case mimeType = "mime_type"
        case totalBytes = "total_bytes"
        case offset
        case nextOffset = "next_offset"
        case isText = "is_text"
        case text
        case dataB64 = "data_b64"
        case truncated
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decode(String.self, forKey: .requestId)
        sessionId = try c.decode(String.self, forKey: .sessionId)
        path = try c.decode(String.self, forKey: .path)
        name = try c.decode(String.self, forKey: .name)
        fileKind = try c.decode(String.self, forKey: .fileKind)
        mimeType = try c.decode(String.self, forKey: .mimeType)
        totalBytes = try c.decode(UInt64.self, forKey: .totalBytes)
        offset = try c.decode(UInt64.self, forKey: .offset)
        nextOffset = try c.decodeIfPresent(UInt64.self, forKey: .nextOffset)
        isText = try c.decode(Bool.self, forKey: .isText)
        text = try c.decodeIfPresent(String.self, forKey: .text)
        dataB64 = try c.decodeIfPresent(String.self, forKey: .dataB64)
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(requestId, forKey: .requestId)
        try c.encode(sessionId, forKey: .sessionId)
        try c.encode(path, forKey: .path)
        try c.encode(name, forKey: .name)
        try c.encode(fileKind, forKey: .fileKind)
        try c.encode(mimeType, forKey: .mimeType)
        try c.encode(totalBytes, forKey: .totalBytes)
        try c.encode(offset, forKey: .offset)
        try c.encodeIfPresent(nextOffset, forKey: .nextOffset)
        try c.encode(isText, forKey: .isText)
        try c.encodeIfPresent(text, forKey: .text)
        try c.encodeIfPresent(dataB64, forKey: .dataB64)
        if truncated {
            try c.encode(true, forKey: .truncated)
        }
    }
}

public struct SessionFilesPayload: Codable, Equatable, Sendable {
    public let requestId: String
    public let sessionId: String
    public let files: [RemoteFileEntry]
    public let truncated: Bool

    public init(requestId: String, sessionId: String, files: [RemoteFileEntry], truncated: Bool = false) {
        self.requestId = requestId
        self.sessionId = sessionId
        self.files = files
        self.truncated = truncated
    }

    private enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case sessionId = "session_id"
        case files
        case truncated
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decode(String.self, forKey: .requestId)
        sessionId = try c.decode(String.self, forKey: .sessionId)
        files = try c.decodeIfPresent([RemoteFileEntry].self, forKey: .files) ?? []
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(requestId, forKey: .requestId)
        try c.encode(sessionId, forKey: .sessionId)
        try c.encode(files, forKey: .files)
        if truncated {
            try c.encode(true, forKey: .truncated)
        }
    }
}

public enum RemoteEvent: Codable, Equatable, Sendable {
    case welcome(hostId: String, hostName: String, permissionMode: RemotePermissionMode, protocolVersion: UInt32)
    case snapshot(
        requestId: String?,
        permissionMode: RemotePermissionMode,
        projects: [RemoteProjectEntry],
        sessions: [RemoteSessionEntry],
        groups: [RemoteGroupEntry] = [],
        launchChoices: [String] = [],
        launchModels: [String: [RemoteModelOption]] = [:],
        accountUsage: [RemoteAccountUsageEntry] = []
    )
    case sessionDetail(
        requestId: String,
        sessionId: String,
        preview: ConversationPreview?,
        tail: String,
        diffSummary: String?
    )
    case terminalFrame(
        sessionId: String,
        fingerprint: UInt64,
        output: String,
        cursor: [UInt16]?,
        digest: AgentDigest? = nil,
        alternateScreen: Bool = false,
        hasMoreHistory: Bool = false,
        omittedLines: Int = 0,
        totalLines: Int? = nil
    )
    case terminalHistory(
        requestId: String,
        sessionId: String,
        output: String,
        hasMore: Bool,
        omittedLines: Int,
        totalLines: Int
    )
    case waitingInbox(requestId: String?, items: [WaitingInboxItem])
    case remoteFileChunk(RemoteFileChunkPayload)
    case sessionFiles(SessionFilesPayload)
    case commandResult(requestId: String, ok: Bool, code: String?, message: String?, createdId: String? = nil)
    case pong(ts: UInt64)
    case revoked(reason: String)

    private enum CodingKeys: String, CodingKey {
        case type
        case host_id
        case host_name
        case permission_mode
        case protocol_version
        case request_id
        case projects
        case sessions
        case session_id
        case preview
        case tail
        case diff_summary
        case fingerprint
        case output
        case cursor
        case ok
        case code
        case message
        case ts
        case reason
        case groups
        case launch_choices
        case launch_models
        case account_usage
        case created_id
        case digest
        case items
        case alternate_screen
        case has_more_history
        case omitted_lines
        case total_lines
        case has_more
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .welcome(let hostId, let hostName, let permissionMode, let protocolVersion):
            try c.encode("welcome", forKey: .type)
            try c.encode(hostId, forKey: .host_id)
            try c.encode(hostName, forKey: .host_name)
            try c.encode(permissionMode, forKey: .permission_mode)
            try c.encode(protocolVersion, forKey: .protocol_version)
        case .snapshot(let requestId, let permissionMode, let projects, let sessions, let groups, let launchChoices, let launchModels, let accountUsage):
            try c.encode("snapshot", forKey: .type)
            try c.encodeIfPresent(requestId, forKey: .request_id)
            try c.encode(permissionMode, forKey: .permission_mode)
            try c.encode(projects, forKey: .projects)
            try c.encode(sessions, forKey: .sessions)
            try c.encode(groups, forKey: .groups)
            try c.encode(launchChoices, forKey: .launch_choices)
            if !launchModels.isEmpty {
                try c.encode(launchModels, forKey: .launch_models)
            }
            if !accountUsage.isEmpty {
                try c.encode(accountUsage, forKey: .account_usage)
            }
        case .sessionDetail(let requestId, let sessionId, let preview, let tail, let diffSummary):
            try c.encode("session_detail", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId, forKey: .session_id)
            try c.encodeIfPresent(preview, forKey: .preview)
            try c.encode(tail, forKey: .tail)
            try c.encodeIfPresent(diffSummary, forKey: .diff_summary)
        case .terminalFrame(let sessionId, let fingerprint, let output, let cursor, let digest, let alternateScreen, let hasMoreHistory, let omittedLines, let totalLines):
            try c.encode("terminal_frame", forKey: .type)
            try c.encode(sessionId, forKey: .session_id)
            try c.encode(fingerprint, forKey: .fingerprint)
            try c.encode(output, forKey: .output)
            try c.encodeIfPresent(cursor, forKey: .cursor)
            try c.encodeIfPresent(digest, forKey: .digest)
            if alternateScreen {
                try c.encode(true, forKey: .alternate_screen)
            }
            if hasMoreHistory {
                try c.encode(true, forKey: .has_more_history)
            }
            if omittedLines > 0 {
                try c.encode(omittedLines, forKey: .omitted_lines)
            }
            try c.encodeIfPresent(totalLines, forKey: .total_lines)
        case .terminalHistory(let requestId, let sessionId, let output, let hasMore, let omittedLines, let totalLines):
            try c.encode("terminal_history", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(sessionId, forKey: .session_id)
            try c.encode(output, forKey: .output)
            try c.encode(hasMore, forKey: .has_more)
            try c.encode(omittedLines, forKey: .omitted_lines)
            try c.encode(totalLines, forKey: .total_lines)
        case .waitingInbox(let requestId, let items):
            try c.encode("waiting_inbox", forKey: .type)
            try c.encodeIfPresent(requestId, forKey: .request_id)
            try c.encode(items, forKey: .items)
        case .remoteFileChunk(let payload):
            try c.encode("remote_file_chunk", forKey: .type)
            try payload.encode(to: encoder)
        case .sessionFiles(let payload):
            try c.encode("session_files", forKey: .type)
            try payload.encode(to: encoder)
        case .commandResult(let requestId, let ok, let code, let message, let createdId):
            try c.encode("command_result", forKey: .type)
            try c.encode(requestId, forKey: .request_id)
            try c.encode(ok, forKey: .ok)
            try c.encodeIfPresent(code, forKey: .code)
            try c.encodeIfPresent(message, forKey: .message)
            try c.encodeIfPresent(createdId, forKey: .created_id)
        case .pong(let ts):
            try c.encode("pong", forKey: .type)
            try c.encode(ts, forKey: .ts)
        case .revoked(let reason):
            try c.encode("revoked", forKey: .type)
            try c.encode(reason, forKey: .reason)
        }
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "welcome":
            self = .welcome(
                hostId: try c.decode(String.self, forKey: .host_id),
                hostName: try c.decode(String.self, forKey: .host_name),
                permissionMode: try c.decode(RemotePermissionMode.self, forKey: .permission_mode),
                protocolVersion: try c.decode(UInt32.self, forKey: .protocol_version)
            )
        case "snapshot":
            self = .snapshot(
                requestId: try c.decodeIfPresent(String.self, forKey: .request_id),
                permissionMode: try c.decode(RemotePermissionMode.self, forKey: .permission_mode),
                projects: try c.decode([RemoteProjectEntry].self, forKey: .projects),
                sessions: try c.decode([RemoteSessionEntry].self, forKey: .sessions),
                groups: try c.decodeIfPresent([RemoteGroupEntry].self, forKey: .groups) ?? [],
                launchChoices: try c.decodeIfPresent([String].self, forKey: .launch_choices) ?? [],
                launchModels: try c.decodeIfPresent([String: [RemoteModelOption]].self, forKey: .launch_models) ?? [:],
                accountUsage: (try? c.decode([RemoteAccountUsageEntry].self, forKey: .account_usage)) ?? []
            )
        case "session_detail":
            self = .sessionDetail(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                preview: try c.decodeIfPresent(ConversationPreview.self, forKey: .preview),
                tail: try c.decode(String.self, forKey: .tail),
                diffSummary: try c.decodeIfPresent(String.self, forKey: .diff_summary)
            )
        case "terminal_frame":
            self = .terminalFrame(
                sessionId: try c.decode(String.self, forKey: .session_id),
                fingerprint: try c.decode(UInt64.self, forKey: .fingerprint),
                output: try c.decode(String.self, forKey: .output),
                cursor: try c.decodeIfPresent([UInt16].self, forKey: .cursor),
                digest: try c.decodeIfPresent(AgentDigest.self, forKey: .digest),
                alternateScreen: try c.decodeIfPresent(Bool.self, forKey: .alternate_screen) ?? false,
                hasMoreHistory: try c.decodeIfPresent(Bool.self, forKey: .has_more_history) ?? false,
                omittedLines: try c.decodeIfPresent(Int.self, forKey: .omitted_lines) ?? 0,
                totalLines: try c.decodeIfPresent(Int.self, forKey: .total_lines)
            )
        case "terminal_history":
            self = .terminalHistory(
                requestId: try c.decode(String.self, forKey: .request_id),
                sessionId: try c.decode(String.self, forKey: .session_id),
                output: try c.decode(String.self, forKey: .output),
                hasMore: try c.decode(Bool.self, forKey: .has_more),
                omittedLines: try c.decode(Int.self, forKey: .omitted_lines),
                totalLines: try c.decode(Int.self, forKey: .total_lines)
            )
        case "waiting_inbox":
            self = .waitingInbox(
                requestId: try c.decodeIfPresent(String.self, forKey: .request_id),
                items: try c.decodeIfPresent([WaitingInboxItem].self, forKey: .items) ?? []
            )
        case "remote_file_chunk":
            self = .remoteFileChunk(try RemoteFileChunkPayload(from: decoder))
        case "session_files":
            self = .sessionFiles(try SessionFilesPayload(from: decoder))
        case "command_result":
            self = .commandResult(
                requestId: try c.decode(String.self, forKey: .request_id),
                ok: try c.decode(Bool.self, forKey: .ok),
                code: try c.decodeIfPresent(String.self, forKey: .code),
                message: try c.decodeIfPresent(String.self, forKey: .message),
                createdId: try c.decodeIfPresent(String.self, forKey: .created_id)
            )
        case "pong":
            self = .pong(ts: try c.decode(UInt64.self, forKey: .ts))
        case "revoked":
            self = .revoked(reason: try c.decode(String.self, forKey: .reason))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: c,
                debugDescription: "Unknown remote event type: \(type)"
            )
        }
    }
}

public struct RelayErrorFrame: Codable, Equatable, Sendable {
    public let type: String
    public let code: String?
    public let message: String?
}

/// Strip ANSI CSI and OSC escape codes for readable monospace rendering on iOS.
public func stripAnsiEscapeCodes(_ text: String) -> String {
    let withoutCsi = text.replacingOccurrences(
        of: #"\u{001B}\[[0-9;?]*[ -/]*[@-~]"#,
        with: "",
        options: .regularExpression
    )
    return withoutCsi.replacingOccurrences(
        of: #"\u{001B}\][^\u{0007}\u{001B}]*(?:\u{0007}|\u{001B}\\)"#,
        with: "",
        options: .regularExpression
    )
}
