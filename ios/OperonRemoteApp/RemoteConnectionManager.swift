import Foundation
import Observation
import OperonRemoteKit
import UIKit

enum ConnectionPhase: Equatable {
    case offline
    case checkingAuth
    case connecting(HandshakeMode)
    case online
    /// The attempt, and why the last connection did not hold when that is known.
    case reconnecting(Int, String?)
    case revoked(String)
    case error(String)

    var label: String {
        switch self {
        case .offline:
            return String(localized: "未接続")
        case .checkingAuth:
            return String(localized: "認証を確認中…")
        case .connecting(let mode):
            return mode == .pair
                ? String(localized: "ペアリング中（E2EE）…")
                : String(localized: "接続中（E2EE）…")
        case .online:
            return String(localized: "E2EE 接続中")
        case .reconnecting(let attempt, let reason):
            let label = String(localized: "再接続中（\(attempt) 回目）…")
            if let reason {
                return String(localized: "\(reason)\(label)")
            }
            return label
        case .revoked:
            return String(localized: "アクセス取消")
        case .error(let msg):
            return msg
        }
    }

    var isOnline: Bool {
        if case .online = self { return true }
        return false
    }
}

struct SessionDetailState: Equatable {
    let sessionId: String
    let preview: ConversationPreview?
    let tail: String
    let diffSummary: String?
}

/// Why the host refused a workspace action or file request, in its words.
struct RemoteActionError: Error, Equatable, LocalizedError {
    let code: String?
    let message: String

    init(code: String? = nil, message: String) {
        self.code = code
        self.message = message
    }

    var errorDescription: String? { message }
}

struct AuthChallenge: Identifiable, Equatable {
    let id = UUID()
    let relayOrigin: String
    let locked: Bool
    let misconfigured: Bool
    let pendingPairingUri: String?
    let pendingDeviceName: String?
}

/// A view is drawn again only for the properties it reads, so what a session's
/// output changes several times a second is kept apart from the rest, and a
/// value that stays the same is not assigned (`set`).
/// One session, apart from the list it is in. A view that shows one is not
/// drawn again when another changes, nor for a part of it that it does not read.
@MainActor
@Observable
final class SessionSlot {
    private(set) var entry: RemoteSessionEntry?
    private(set) var name: String?
    private(set) var agent: String?
    private(set) var projectId: String?

    fileprivate init(_ entry: RemoteSessionEntry?) {
        fill(entry)
    }

    fileprivate func fill(_ next: RemoteSessionEntry?) {
        if entry != next { entry = next }
        if name != next?.name { name = next?.name }
        if agent != next?.agent { agent = next?.agent }
        if projectId != next?.project_id { projectId = next?.project_id }
    }
}

@MainActor
@Observable
final class RemoteConnectionManager {
    private(set) var identity: DeviceIdentity?
    private(set) var pairedHost: PairedHostRecord?
    private(set) var phase: ConnectionPhase = .offline
    private(set) var permissionMode: RemotePermissionMode = .readOnly
    private(set) var projects: [RemoteProjectEntry] = []
    private(set) var sessions: [RemoteSessionEntry] = [] {
        didSet {
            set(\.listed, sessions.map(\.withoutMeters))
            let byId = Dictionary(sessions.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            for (id, slot) in slots { slot.fill(byId[id] ?? Self.find(id, in: sessions)) }
        }
    }
    /// `sessions` for the lists. A list draws every row again for any change in
    /// it, so the meters, which move all the while an agent works, are left to
    /// the row that shows them: `SessionRow` reads its own session.
    private var listed: [RemoteSessionEntry] = []
    @ObservationIgnored private var slots: [String: SessionSlot] = [:]
    var selectedSessionId: String?
    private(set) var sessionDetail: SessionDetailState?
    private(set) var groups: [RemoteGroupEntry] = []
    private(set) var launchChoices: [String] = []
    private(set) var launchModels: [String: [RemoteModelOption]] = [:]
    private(set) var isRefreshingModels: Bool = false
    private(set) var accountUsage: [RemoteAccountUsageEntry] = []
    private(set) var lastUsageUpdatedAt: Date?
    private(set) var isRefreshingUsage: Bool = false
    /// The subscribed session's screen, styled (change 358).
    private(set) var terminalFrame: TerminalFrame = .empty
    private(set) var terminalHasOutput: Bool = false
    /// What the agent's output says, as the host reads it.
    private(set) var terminalMessages: [AgentMessage] = []
    private(set) var terminalPrompt: PendingPrompt?
    private(set) var terminalActivityLine: String?
    private(set) var terminalAlternateScreen: Bool = false
    private(set) var terminalHasMoreHistory: Bool = false
    private(set) var terminalOmittedLines: Int = 0
    private(set) var isLoadingTerminalHistory: Bool = false
    private(set) var terminalHistoryPrependSerial: Int = 0
    private(set) var terminalSessionId: String?
    private(set) var subscribedSessionId: String?
    private(set) var waitingInbox: [WaitingInboxItem] = []
    private(set) var lastCommandError: String?
    /// Sessions whose workspace tab is archived (closed) on the Mac host.
    /// Driven by the host's snapshot, with optimistic overrides while a
    /// `set_session_archived` request is in flight.
    private(set) var archivedSessionIds: Set<String> = []
    @ObservationIgnored private var pendingArchiveOverrides: [String: Bool] = [:]
    private(set) var authRequired: Bool = false
    private(set) var biometricLockEnabled: Bool = false
    private(set) var lockGeneration: Int = 0
    var authChallenge: AuthChallenge?
    var showingScanner: Bool = false

    private let keychain = KeychainStore.shared
    private let authClient = RelayAuthClient()
    private let wsSession: URLSession = RelayAuthClient.makeHardenedSession(
        timeoutIntervalForRequest: 20,
        timeoutIntervalForResource: 0
    )
    private static let maxWebSocketFrameBytes = 65_536
    @ObservationIgnored private var wsTask: URLSessionWebSocketTask?
    /// The connection's one way out: frames leave in the order they were
    /// numbered, or the host drops the peer as a replay.
    @ObservationIgnored private var outbox: OrderedFrameSender?
    @ObservationIgnored private var receiveLoopTask: Task<Void, Never>?
    @ObservationIgnored private var reconnectTask: Task<Void, Never>?
    @ObservationIgnored private var e2eeSession: E2eeSession?
    @ObservationIgnored private var reqCounter: Int = 0
    @ObservationIgnored private var reconnectAttempt: Int = 0
    @ObservationIgnored private var watch: ConnectionWatch?
    @ObservationIgnored private var watchTask: Task<Void, Never>?
    @ObservationIgnored private var intentionalDisconnect = false
    /// Workspace actions waiting for the host's answer, by request id.
    @ObservationIgnored private var pendingResults: [String: (Result<String?, RemoteActionError>) -> Void] = [:]
    /// In-flight remote file chunk reads and directory listings, keyed by request id.
    @ObservationIgnored private var pendingFileReads: [String: CheckedContinuation<RemoteFileChunkPayload, Error>] = [:]
    @ObservationIgnored private var pendingFileLists: [String: CheckedContinuation<SessionFilesPayload, Error>] = [:]
    /// Best-effort requests (like usage refresh on older Macs) whose errors
    /// should not surface in the command error banner.
    @ObservationIgnored private var silentRequestIds: Set<String> = []
    /// Turns the subscribed session's frames into rows, off the main thread.
    private let terminalReader = TerminalScreenReader()
    @ObservationIgnored private var heldTerminalLines = 0
    @ObservationIgnored private var pendingHistoryRequestId: String?
    @ObservationIgnored private var refreshModelsClearTask: Task<Void, Never>?
    /// Keystrokes gathered for one frame, so fast typing and pastes go as a
    /// few ordered messages rather than one per key (change 358).
    @ObservationIgnored private var rawInputBuffer: (sessionId: String, data: String)?
    @ObservationIgnored private var rawInputFlushTask: Task<Void, Never>?

    init() {
        do {
            self.identity = try keychain.loadOrCreateDeviceIdentity()
        } catch {
            self.phase = .error(String(localized: "Keychain を初期化できませんでした。"))
        }
        self.pairedHost = keychain.loadPairedHost()
        self.biometricLockEnabled = keychain.loadBiometricLockEnabled()
    }

    @discardableResult
    func setBiometricLockEnabled(_ enabled: Bool) -> Bool {
        do {
            try keychain.saveBiometricLockEnabled(enabled)
            biometricLockEnabled = enabled
            return true
        } catch {
            lastCommandError = String(localized: "ロック設定を保存できませんでした。")
            return false
        }
    }

    func pauseForLock() {
        lockGeneration &+= 1
        RemoteFileTempStorage.purgeAll()
        cancelReconnect()
        closeCurrentSocket()
        phase = .offline
    }

    func startupIfNeeded() {
        RemoteFileTempStorage.purgeAll()
        // Appearing and becoming active both land here; one connect is enough.
        if let pairedHost, wsTask == nil, phase != .checkingAuth {
            connectPairedHost(host: pairedHost)
        } else if phase.isOnline {
            // The socket may have died while the app was away.
            askMac()
        }
    }

    func projectName(for projectId: String) -> String {
        projects.first(where: { $0.id == projectId })?.name ?? String(localized: "プロジェクト")
    }

    // MARK: - Workspace tree (change 358)

    func project(_ id: String) -> RemoteProjectEntry? {
        projects.first(where: { $0.id == id })
    }

    func group(_ id: String) -> RemoteGroupEntry? {
        groups.first(where: { $0.id == id })
    }

    func group(forProjectId projectId: String) -> RemoteGroupEntry? {
        groups.first(where: { $0.projects.contains(projectId) })
    }

    func breadcrumb(for session: RemoteSessionEntry) -> SessionBreadcrumb {
        SessionBreadcrumb.resolve(session: session, projects: projects, groups: groups)
    }

    func session(_ id: String) -> RemoteSessionEntry? {
        slot(id).entry
    }

    func slot(_ id: String) -> SessionSlot {
        if let slot = slots[id] { return slot }
        // `_sessions`, or the view that asks would depend on the whole list.
        let slot = SessionSlot(Self.find(id, in: _sessions))
        slots[id] = slot
        return slot
    }

    private static func find(_ id: String, in sessions: [RemoteSessionEntry]) -> RemoteSessionEntry? {
        sessions.first(where: { $0.id == id })
            ?? sessions.first(where: { $0.id.caseInsensitiveCompare(id) == .orderedSame })
    }

    /// The project's sessions this phone lists: every one not archived here.
    func sessions(inProject projectId: String) -> [RemoteSessionEntry] {
        listed.filter { $0.project_id == projectId && !archivedSessionIds.contains($0.id) }
    }

    func archivedSessions(inProject projectId: String) -> [RemoteSessionEntry] {
        listed.filter { $0.project_id == projectId && archivedSessionIds.contains($0.id) }
    }

    /// Sessions asking for an approval or an answer, archived ones left out.
    var waitingSessions: [RemoteSessionEntry] {
        listed.filter { $0.awaitsAnswer && !archivedSessionIds.contains($0.id) }
    }

    /// The snapshot is already in Mac tab order, including pinned tabs.
    /// Urgent sessions have a separate inbox and a status filter.
    var openSessions: [RemoteSessionEntry] {
        listed.filter { !archivedSessionIds.contains($0.id) }
    }

    func waitingInboxItem(for sessionId: String) -> WaitingInboxItem? {
        waitingInbox.first(where: { $0.sessionId.lowercased() == sessionId.lowercased() })
    }

    func isArchived(_ sessionId: String) -> Bool {
        archivedSessionIds.contains(sessionId)
    }

    /// Whether the Mac would take a session's rename, archive or stop now.
    var canManageSessions: Bool {
        phase.isOnline && permissionMode.allowsFullControl
    }

    func setArchived(
        _ archived: Bool,
        sessionId: String,
        completion: ((Result<Void, RemoteActionError>) -> Void)? = nil
    ) {
        pendingArchiveOverrides[sessionId] = archived
        recomputeArchivedSessionIds()
        sendWorkspaceCommand(completion: { [weak self] result in
            guard let self else { return }
            switch result {
            case .success:
                completion?(.success(()))
            case .failure(let error):
                self.pendingArchiveOverrides.removeValue(forKey: sessionId)
                self.recomputeArchivedSessionIds()
                self.lastCommandError = error.message
                completion?(.failure(error))
            }
        }) {
            .setSessionArchived(requestId: $0, sessionId: sessionId, archived: archived)
        }
    }

    private func set<Value: Equatable>(
        _ property: ReferenceWritableKeyPath<RemoteConnectionManager, Value>,
        _ value: Value
    ) {
        if self[keyPath: property] != value { self[keyPath: property] = value }
    }

    private func recomputeArchivedSessionIds() {
        var next = Set(sessions.filter(\.archived).map(\.id))
        let live = Set(sessions.map(\.id))
        for (sessionId, wanted) in pendingArchiveOverrides {
            guard live.contains(sessionId) else { continue }
            if wanted {
                next.insert(sessionId)
            } else {
                next.remove(sessionId)
            }
        }
        set(\.archivedSessionIds, next)
    }

    func projects(inGroup groupId: String) -> [RemoteProjectEntry] {
        guard let group = group(groupId) else { return [] }
        return group.projects.compactMap { project($0) }
    }

    func createSession(
        projectId: String,
        agent: String,
        model: String? = nil,
        completion: @escaping (Result<String?, RemoteActionError>) -> Void
    ) {
        sendWorkspaceCommand(completion: completion) {
            .createSession(requestId: $0, projectId: projectId, agent: agent, model: model)
        }
    }

    func createGroup(name: String, completion: @escaping (Result<String?, RemoteActionError>) -> Void) {
        sendWorkspaceCommand(completion: completion) {
            .createGroup(requestId: $0, name: name)
        }
    }

    func addProject(path: String, groupId: String?, completion: @escaping (Result<String?, RemoteActionError>) -> Void) {
        sendWorkspaceCommand(completion: completion) {
            .addProject(requestId: $0, path: path, groupId: groupId)
        }
    }

    func stopSession(
        _ sessionId: String,
        completion: ((Result<Void, RemoteActionError>) -> Void)? = nil
    ) {
        sendWorkspaceCommand(completion: { [weak self] result in
            switch result {
            case .success:
                completion?(.success(()))
            case .failure(let error):
                self?.lastCommandError = error.message
                completion?(.failure(error))
            }
        }) {
            .stopSession(requestId: $0, sessionId: sessionId)
        }
    }

    func restartSession(
        _ sessionId: String,
        completion: ((Result<Void, RemoteActionError>) -> Void)? = nil
    ) {
        sendWorkspaceCommand(completion: { [weak self] result in
            switch result {
            case .success:
                completion?(.success(()))
            case .failure(let error):
                self?.lastCommandError = error.message
                completion?(.failure(error))
            }
        }) {
            .restartSession(requestId: $0, sessionId: sessionId)
        }
    }

    /// An empty name is refused by the Mac, which keeps the previous one.
    func renameSession(_ sessionId: String, to name: String) {
        sendWorkspaceCommand(completion: { [weak self] result in
            if case .failure(let error) = result {
                self?.lastCommandError = error.message
            }
        }) {
            .renameSession(requestId: $0, sessionId: sessionId, name: name)
        }
    }

    private func sendWorkspaceCommand(
        completion: @escaping (Result<String?, RemoteActionError>) -> Void,
        _ make: (String) -> RemoteCommand
    ) {
        guard wsTask != nil, e2eeSession != nil else {
            completion(.failure(RemoteActionError(message: String(localized: "Mac に接続していません。"))))
            return
        }
        let requestId = nextReqId()
        pendingResults[requestId] = completion
        sendCommand(make(requestId))
    }

    func pairFromUri(_ uri: String, deviceName: String?) {
        do {
            let payload = try RemoteCrypto.parsePairingUri(uri)
            let code32 = try Data(base64UrlEncoded: payload.pc)
            let hp65 = try Data(base64UrlEncoded: payload.hp)
            let cleanName = String((deviceName ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(64))
            let effectiveName = cleanName.isEmpty ? UIDevice.current.name : cleanName

            let record = PairedHostRecord(
                relayOrigin: payload.relay,
                channelId: payload.ch,
                hostPubB64: hp65.base64UrlEncodedString(),
                hostId: nil,
                hostName: payload.hn.isEmpty ? "Operon Mac" : payload.hn,
                deviceName: effectiveName
            )
            cancelReconnect()
            Task {
                await authorizeAndConnect(
                    host: record,
                    mode: .pair,
                    pairingCode32: code32,
                    rawPairingUri: uri
                )
            }
        } catch {
            phase = .error(error.localizedDescription)
        }
    }

    func connectPairedHost(host: PairedHostRecord? = nil) {
        guard let target = host ?? pairedHost else { return }
        cancelReconnect()
        Task {
            await authorizeAndConnect(
                host: target,
                mode: .session,
                pairingCode32: nil,
                rawPairingUri: nil
            )
        }
    }

    func submitOwnerLogin(password: String) async throws {
        guard let challenge = authChallenge else { return }
        let res = try await authClient.login(relayOrigin: challenge.relayOrigin, password: password)
        if let token = res.sessionToken, !token.isEmpty {
            try keychain.saveOwnerSession(
                OwnerSessionRecord(token: token, expiresAt: res.expiresAt),
                for: challenge.relayOrigin
            )
        }
        let pendingUri = challenge.pendingPairingUri
        let pendingDevice = challenge.pendingDeviceName
        authChallenge = nil

        if let pendingUri {
            pairFromUri(pendingUri, deviceName: pendingDevice)
        } else if let pairedHost {
            connectPairedHost(host: pairedHost)
        }
    }

    func recheckLockStatus() {
        guard let challenge = authChallenge else { return }
        Task {
            let stored = keychain.loadOwnerSession(for: challenge.relayOrigin)
            if let status = try? await authClient.fetchStatus(
                relayOrigin: challenge.relayOrigin,
                bearerToken: stored?.token
            ) {
                if status.locked != true && status.misconfigured != true {
                    authChallenge = AuthChallenge(
                        relayOrigin: challenge.relayOrigin,
                        locked: false,
                        misconfigured: false,
                        pendingPairingUri: challenge.pendingPairingUri,
                        pendingDeviceName: challenge.pendingDeviceName
                    )
                }
            }
        }
    }

    func signOutOwner() {
        cancelReconnect()
        closeCurrentSocket()
        guard let relayOrigin = pairedHost?.relayOrigin ?? authChallenge?.relayOrigin else { return }
        let token = keychain.loadOwnerSession(for: relayOrigin)?.token
        keychain.clearOwnerSession(for: relayOrigin)
        Task {
            await authClient.logout(relayOrigin: relayOrigin, bearerToken: token)
        }
        if authRequired {
            authChallenge = AuthChallenge(
                relayOrigin: relayOrigin,
                locked: false,
                misconfigured: false,
                pendingPairingUri: nil,
                pendingDeviceName: nil
            )
        }
    }

    func usageEntries(forAgent agent: String) -> [RemoteAccountUsageEntry] {
        let target = AccountUsageFormat.canonicalAgentId(agent)
        return accountUsage.filter { $0.canonicalAgent == target }
    }

    func refreshUsage() {
        guard wsTask != nil, e2eeSession != nil else { return }
        isRefreshingUsage = true
        let requestId = nextReqId()
        silentRequestIds.insert(requestId)
        pendingResults[requestId] = { [weak self] _ in
            guard let self else { return }
            self.isRefreshingUsage = false
            if self.wsTask != nil, self.e2eeSession != nil {
                self.sendCommand(.getSnapshot(requestId: self.nextReqId()))
            }
        }
        sendCommand(.refreshUsage(requestId: requestId))
    }

    func refreshModels() {
        guard wsTask != nil, e2eeSession != nil else { return }
        isRefreshingModels = true
        refreshModelsClearTask?.cancel()
        let requestId = nextReqId()
        silentRequestIds.insert(requestId)
        pendingResults[requestId] = { [weak self] _ in
            guard let self else { return }
            self.refreshModelsClearTask = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                guard let self, !Task.isCancelled else { return }
                if self.wsTask != nil, self.e2eeSession != nil {
                    self.sendCommand(.getSnapshot(requestId: self.nextReqId()))
                }
                self.isRefreshingModels = false
            }
        }
        sendCommand(.refreshModels(requestId: requestId))
    }

    func loadOlderTerminalHistory(sessionId: String) {
        guard wsTask != nil,
              e2eeSession != nil,
              !isLoadingTerminalHistory,
              !terminalAlternateScreen,
              terminalHasMoreHistory,
              sessionId.lowercased() == subscribedSessionId?.lowercased()
        else { return }
        isLoadingTerminalHistory = true
        let requestId = nextReqId()
        pendingHistoryRequestId = requestId
        silentRequestIds.insert(requestId)
        sendCommand(
            .getTerminalHistory(
                requestId: requestId,
                sessionId: sessionId,
                beforeLine: heldTerminalLines
            )
        )
    }

    private func clearTerminal() {
        terminalReader.reset()
        heldTerminalLines = 0
        set(\.terminalFrame, .empty)
        set(\.terminalHasOutput, false)
        set(\.terminalAlternateScreen, false)
        set(\.terminalHasMoreHistory, false)
        set(\.terminalOmittedLines, 0)
        showDigest(nil)
        endTerminalHistory()
    }

    private func endTerminalHistory() {
        pendingHistoryRequestId = nil
        set(\.isLoadingTerminalHistory, false)
        set(\.terminalHistoryPrependSerial, 0)
    }

    private func showDigest(_ digest: AgentDigest?) {
        set(\.terminalMessages, digest?.messages ?? [])
        set(\.terminalPrompt, digest?.pendingPrompt)
        set(\.terminalActivityLine, digest?.activityLine)
    }

    private func showTerminal(_ screen: TerminalScreenUpdate) {
        heldTerminalLines = screen.heldLineCount
        set(\.terminalSessionId, subscribedSessionId)
        set(\.terminalFrame, screen.frame)
        set(\.terminalHasOutput, !screen.frame.rows.isEmpty)
        set(\.terminalAlternateScreen, screen.isAlternate)
        set(\.terminalHasMoreHistory, screen.hasMoreHistory)
        set(\.terminalOmittedLines, screen.omittedLines)
        if screen.isAlternate { endTerminalHistory() }
    }

    func forgetPairedHost() {
        cancelReconnect()
        closeCurrentSocket()
        keychain.clearPairedHost()
        pairedHost = nil
        projects = []
        sessions = []
        groups = []
        accountUsage = []
        lastUsageUpdatedAt = nil
        isRefreshingUsage = false
        isRefreshingModels = false
        refreshModelsClearTask?.cancel()
        refreshModelsClearTask = nil
        selectedSessionId = nil
        sessionDetail = nil
        clearTerminal()
        terminalReader.follow(nil)
        terminalSessionId = nil
        subscribedSessionId = nil
        waitingInbox = []
        pendingArchiveOverrides = [:]
        archivedSessionIds = []
        lockGeneration &+= 1
        RemoteFileTempStorage.purgeAll()
        phase = .offline
    }

    // MARK: - Encrypted Commands

    func refreshSnapshot() {
        sendCommand(.getSnapshot(requestId: nextReqId()))
        sendCommand(.getWaitingInbox(requestId: nextReqId()))
        if phase.isOnline {
            refreshUsage()
        }
    }

    func refreshWaitingInbox() {
        sendCommand(.getWaitingInbox(requestId: nextReqId()))
    }

    func selectSession(_ sessionId: String) {
        selectedSessionId = sessionId
        // Nothing is known yet: a state without a diff would say there is none.
        sessionDetail = nil
        sendCommand(.getSessionDetail(requestId: nextReqId(), sessionId: sessionId, tailLines: 120))
    }

    func subscribeTerminal(sessionId: String) {
        if let current = subscribedSessionId, current != sessionId {
            sendCommand(.unsubscribeTerminal(requestId: nextReqId(), sessionId: current))
        }
        if terminalSessionId != sessionId {
            clearTerminal()
            terminalSessionId = sessionId
        }
        subscribedSessionId = sessionId
        terminalReader.follow(sessionId)
        sendCommand(.subscribeTerminal(requestId: nextReqId(), sessionId: sessionId))
    }

    func unsubscribeTerminal(sessionId: String) {
        guard subscribedSessionId == sessionId else { return }
        subscribedSessionId = nil
        terminalReader.follow(nil)
        sendCommand(.unsubscribeTerminal(requestId: nextReqId(), sessionId: sessionId))
    }

    func sendApproval(_ action: ApprovalAction, sessionId: String) {
        sendCommand(.sendApproval(requestId: nextReqId(), sessionId: sessionId, action: action))
    }

    func sendPromptOption(_ option: PromptOption, sessionId: String) {
        guard let action = option.approvalAction else { return }
        sendApproval(action, sessionId: sessionId)
    }

    func sendPrompt(_ text: String, sessionId: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        sendCommand(.sendPrompt(requestId: nextReqId(), sessionId: sessionId, text: trimmed))
    }

    /// Types `data` into the session's pane as a terminal would. Keys typed
    /// within one short frame go together, in order.
    func sendRawInput(_ data: String, sessionId: String) {
        guard !data.isEmpty else { return }
        if let buffer = rawInputBuffer, buffer.sessionId != sessionId {
            flushRawInput()
        }
        rawInputBuffer = (sessionId, (rawInputBuffer?.data ?? "") + data)
        if rawInputFlushTask == nil {
            rawInputFlushTask = Task { [weak self] in
                try? await Task.sleep(nanoseconds: 25_000_000)
                guard !Task.isCancelled else { return }
                self?.flushRawInput()
            }
        }
    }

    private func flushRawInput() {
        rawInputFlushTask?.cancel()
        rawInputFlushTask = nil
        guard let buffer = rawInputBuffer else { return }
        rawInputBuffer = nil
        // The host takes up to 4096 bytes a message; split on characters.
        var chunk = ""
        for character in buffer.data {
            if chunk.utf8.count + String(character).utf8.count > 4000 {
                sendCommand(.sendRawInput(requestId: nextReqId(), sessionId: buffer.sessionId, data: chunk))
                chunk = ""
            }
            chunk.append(character)
        }
        if !chunk.isEmpty {
            sendCommand(.sendRawInput(requestId: nextReqId(), sessionId: buffer.sessionId, data: chunk))
        }
    }

    /// Sends clipboard text as bracketed paste chunks so multi-line text does
    /// not trigger Enter on every line break.
    func sendPaste(_ text: String, sessionId: String) {
        let chunks = TerminalKeys.pasteChunks(text)
        guard !chunks.isEmpty else { return }
        flushRawInput()
        for chunk in chunks {
            sendCommand(.sendRawInput(requestId: nextReqId(), sessionId: sessionId, data: chunk, paste: true))
        }
    }

    func resizeTerminal(cols: UInt16, rows: UInt16, sessionId: String) {
        sendCommand(.resizeTerminal(requestId: nextReqId(), sessionId: sessionId, cols: cols, rows: rows))
    }

    func scrollTerminal(lines: Int16, sessionId: String) {
        guard lines != 0 else { return }
        sendCommand(.scrollTerminal(requestId: nextReqId(), sessionId: sessionId, lines: lines))
    }

    func readRemoteFile(
        sessionId: String,
        path: String,
        offset: UInt64 = 0,
        maxBytes: UInt32? = nil
    ) async throws -> RemoteFileChunkPayload {
        try Task.checkCancellation()
        guard wsTask != nil, e2eeSession != nil, phase.isOnline else {
            throw RemoteActionError(code: "OFFLINE", message: String(localized: "Mac に接続していません。"))
        }
        let requestId = nextReqId()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                if Task.isCancelled {
                    continuation.resume(throwing: CancellationError())
                    return
                }
                guard wsTask != nil, e2eeSession != nil, phase.isOnline else {
                    continuation.resume(throwing: RemoteActionError(code: "OFFLINE", message: String(localized: "Mac に接続していません。")))
                    return
                }
                pendingFileReads[requestId] = continuation
                sendCommand(
                    .readRemoteFile(
                        requestId: requestId,
                        sessionId: sessionId,
                        path: path,
                        offset: offset,
                        maxBytes: maxBytes
                    )
                )
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                if let continuation = self?.pendingFileReads.removeValue(forKey: requestId) {
                    continuation.resume(throwing: CancellationError())
                }
            }
        }
    }

    func readRemoteFile(
        sessionId: UUID,
        path: String,
        offset: UInt64 = 0,
        maxBytes: UInt32? = nil
    ) async throws -> RemoteFileChunkPayload {
        try await readRemoteFile(
            sessionId: sessionId.uuidString.lowercased(),
            path: path,
            offset: offset,
            maxBytes: maxBytes
        )
    }

    func listSessionFiles(
        sessionId: String,
        query: String? = nil
    ) async throws -> SessionFilesPayload {
        try Task.checkCancellation()
        guard wsTask != nil, e2eeSession != nil, phase.isOnline else {
            throw RemoteActionError(code: "OFFLINE", message: String(localized: "Mac に接続していません。"))
        }
        let requestId = nextReqId()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                if Task.isCancelled {
                    continuation.resume(throwing: CancellationError())
                    return
                }
                guard wsTask != nil, e2eeSession != nil, phase.isOnline else {
                    continuation.resume(throwing: RemoteActionError(code: "OFFLINE", message: String(localized: "Mac に接続していません。")))
                    return
                }
                pendingFileLists[requestId] = continuation
                sendCommand(
                    .listSessionFiles(
                        requestId: requestId,
                        sessionId: sessionId,
                        query: query
                    )
                )
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                if let continuation = self?.pendingFileLists.removeValue(forKey: requestId) {
                    continuation.resume(throwing: CancellationError())
                }
            }
        }
    }

    func listSessionFiles(
        sessionId: UUID,
        query: String? = nil
    ) async throws -> SessionFilesPayload {
        try await listSessionFiles(
            sessionId: sessionId.uuidString.lowercased(),
            query: query
        )
    }

    // MARK: - Internal Networking & E2EE

    private func nextReqId() -> String {
        reqCounter += 1
        return "ios-\(reqCounter)"
    }

    private func authorizeAndConnect(
        host: PairedHostRecord,
        mode: HandshakeMode,
        pairingCode32: Data?,
        rawPairingUri: String?
    ) async {
        phase = .checkingAuth
        lastCommandError = nil

        let ownerRecord = keychain.loadOwnerSession(for: host.relayOrigin)
        var bearerToken = ownerRecord?.token

        do {
            let status = try await authClient.fetchStatus(relayOrigin: host.relayOrigin, bearerToken: bearerToken)
            authRequired = status.authRequired
            if status.locked == true || status.misconfigured == true {
                phase = .offline
                authChallenge = AuthChallenge(
                    relayOrigin: host.relayOrigin,
                    locked: status.locked == true,
                    misconfigured: status.misconfigured == true,
                    pendingPairingUri: rawPairingUri,
                    pendingDeviceName: host.deviceName
                )
                return
            }
            if status.authRequired && !status.authenticated {
                keychain.clearOwnerSession(for: host.relayOrigin)
                bearerToken = nil
                phase = .offline
                authChallenge = AuthChallenge(
                    relayOrigin: host.relayOrigin,
                    locked: false,
                    misconfigured: false,
                    pendingPairingUri: rawPairingUri,
                    pendingDeviceName: host.deviceName
                )
                return
            }
        } catch {
            // Check failures during session reconnect fall back to backoff unless offline.
            if mode == .pair {
                phase = .error(String(localized: "リレーへの認証確認に失敗しました: \(error.localizedDescription)"))
                return
            }
        }

        await openWebSocket(host: host, mode: mode, pairingCode32: pairingCode32, bearerToken: bearerToken)
    }

    private func openWebSocket(
        host: PairedHostRecord,
        mode: HandshakeMode,
        pairingCode32: Data?,
        bearerToken: String?
    ) async {
        guard let identity else {
            phase = .error(String(localized: "この端末の鍵がありません。"))
            return
        }

        closeCurrentSocket()
        intentionalDisconnect = false
        e2eeSession = nil
        phase = .connecting(mode)

        let wsOrigin = host.relayOrigin
            .replacingOccurrences(of: "^https://", with: "wss://", options: .regularExpression)
            .replacingOccurrences(of: "^http://", with: "ws://", options: .regularExpression)

        let query: String
        if mode == .pair, let code = pairingCode32 {
            query = "gate=\(RemoteCrypto.pairingGateHash(code))"
        } else {
            query = "allow=\(identity.allowHash)"
        }

        guard let url = URL(string: "\(wsOrigin)/ws/client/\(host.channelId)?\(query)") else {
            phase = .error(String(localized: "リレー URL が正しくありません。"))
            return
        }

        var request = URLRequest(url: url)
        if let bearerToken, !bearerToken.isEmpty {
            request.setValue("Bearer \(bearerToken)", forHTTPHeaderField: "Authorization")
        }

        let hostPub65: Data
        let handshake: ClientHandshake
        do {
            hostPub65 = try Data(base64UrlEncoded: host.hostPubB64)
            handshake = try ClientHandshake.start(
                channelId: host.channelId,
                hostPub65: hostPub65,
                clientId: identity.clientId,
                clientPrivateKey: identity.signingKey,
                mode: mode,
                pairingCode32: pairingCode32,
                resumeSecret32: try host.resumeSecretB64.map { try Data(base64UrlEncoded: $0) },
                deviceName: host.deviceName
            )
        } catch {
            phase = .error(error.localizedDescription)
            return
        }

        guard let helloData = try? JSONEncoder().encode(handshake.hello),
              let helloText = String(data: helloData, encoding: .utf8)
        else {
            phase = .error(RemoteCryptoError.invalidCiphertext.localizedDescription)
            return
        }

        let task = wsSession.webSocketTask(with: request)
        task.maximumMessageSize = Self.maxWebSocketFrameBytes
        let outbox = OrderedFrameSender(
            transport: { text in try await task.send(.string(text)) },
            onFailure: { [weak self] error in
                Task { @MainActor in
                    guard let self, self.wsTask === task else { return }
                    self.lastCommandError = error.localizedDescription
                }
            }
        )
        self.wsTask = task
        self.outbox = outbox
        startWatch(task: task, host: host)
        task.resume()
        // A send that fails ends the socket, and the receive loop reports it.
        outbox.enqueue(helloText)

        receiveLoopTask = Task.detached(priority: .userInitiated) { [weak self] in
            await self?.runReceiveLoop(task: task, host: host, mode: mode, handshake: handshake)
        }
    }

    /// Decrypts and reads frames off the main thread, which only takes what
    /// came of them. The next one waits until the last was taken.
    private nonisolated func runReceiveLoop(
        task: URLSessionWebSocketTask,
        host: PairedHostRecord,
        mode: HandshakeMode,
        handshake: ClientHandshake
    ) async {
        var workingHost = host
        var session: E2eeSession?
        while !Task.isCancelled {
            do {
                let text: String
                switch try await task.receive() {
                case .string(let s):
                    text = s
                case .data(let d):
                    text = String(data: d, encoding: .utf8) ?? ""
                @unknown default:
                    continue
                }
                let frame = try RemoteFrame.read(text, session: session, screen: terminalReader)
                if case .serverHello(let hello) = frame {
                    guard let opened = try await finishHandshake(handshake, hello, task: task, host: workingHost, mode: mode)
                    else { continue }
                    (session, workingHost) = opened
                } else {
                    workingHost = await handleFrame(frame, task: task, host: workingHost)
                }
            } catch {
                await receiveFailed(error, task: task, host: workingHost)
                break
            }
        }
    }

    /// Returns the host's record with the secret a pairing left: what later
    /// frames say about the host is saved on top of it.
    private func finishHandshake(
        _ handshake: ClientHandshake,
        _ serverHello: ServerHelloMsg,
        task: URLSessionWebSocketTask,
        host: PairedHostRecord,
        mode: HandshakeMode
    ) throws -> (E2eeSession, PairedHostRecord)? {
        // A newer connection took over while this one was waiting.
        guard wsTask === task else { return nil }
        let (finishEnv, session, resumeSecret) = try handshake.finish(serverHello)
        e2eeSession = session
        var host = host
        if mode == .pair {
            host.resumeSecretB64 = resumeSecret?.base64UrlEncodedString()
            try keychain.savePairedHost(host)
            pairedHost = host
        }
        let finishData = try JSONEncoder().encode(finishEnv)
        if let finishText = String(data: finishData, encoding: .utf8) {
            outbox?.enqueue(finishText)
        }
        return (session, host)
    }

    /// Returns the host's record with what the frame said about it.
    private func handleFrame(
        _ frame: RemoteFrame,
        task: URLSessionWebSocketTask,
        host: PairedHostRecord
    ) -> PairedHostRecord {
        guard wsTask === task else { return host }
        var host = host
        switch frame {
        case .ignored, .serverHello:
            return host
        case .relayError(let error):
            phase = .error(Self.relayErrorText(code: error.code))
            return host
        case .event(let event):
            handleRemoteEvent(event, hostRecord: &host)
        case .terminal(let digest, let screen):
            if let screen, terminalReader.isCurrent(screen) {
                showDigest(digest)
                showTerminal(screen)
            }
        case .terminalHistory(let requestId, let screen):
            if pendingHistoryRequestId == requestId {
                pendingHistoryRequestId = nil
            }
            silentRequestIds.remove(requestId)
            set(\.isLoadingTerminalHistory, false)
            if let screen, terminalReader.isCurrent(screen) {
                showTerminal(screen)
                terminalHistoryPrependSerial += 1
            }
        }
        watch?.heardFromMac(at: Date())
        return host
    }

    private func receiveFailed(_ error: Error, task: URLSessionWebSocketTask, host: PairedHostRecord) {
        guard !Task.isCancelled, wsTask === task else { return }
        let status = (task.response as? HTTPURLResponse)?.statusCode
        handleSocketEnded(
            host: host,
            task: task,
            reason: status.flatMap { RelayRefusal.message(status: $0) },
            error: error
        )
    }

    private func handleRemoteEvent(_ event: RemoteEvent, hostRecord: inout PairedHostRecord) {
        switch event {
        case .welcome(let hostId, let hostName, let mode, _):
            reconnectAttempt = 0
            hostRecord.hostId = hostId
            hostRecord.hostName = hostName
            try? keychain.savePairedHost(hostRecord)
            self.pairedHost = hostRecord
            set(\.permissionMode, mode)
            set(\.phase, .online)
            // A new connection starts with no subscriptions on the host: the
            // terminal on screen asks again, or it would freeze (change 358).
            if let sessionId = subscribedSessionId {
                sendCommand(.subscribeTerminal(requestId: nextReqId(), sessionId: sessionId))
            }

        case .snapshot(_, let mode, let projects, let sessions, let groups, let launchChoices, let launchModels, let accountUsage):
            set(\.permissionMode, mode)
            set(\.projects, projects)
            set(\.sessions, sessions)
            set(\.groups, groups)
            set(\.launchChoices, launchChoices)
            let modelsChanged = self.launchModels != launchModels
            set(\.launchModels, launchModels)
            if modelsChanged {
                self.refreshModelsClearTask?.cancel()
                self.refreshModelsClearTask = nil
                self.isRefreshingModels = false
            }
            set(\.accountUsage, accountUsage)
            self.lastUsageUpdatedAt = Date()
            set(\.isRefreshingUsage, false)
            let liveById = Dictionary(uniqueKeysWithValues: sessions.map { ($0.id, $0.archived) })
            pendingArchiveOverrides = pendingArchiveOverrides.filter { sessionId, wanted in
                guard let hostArchived = liveById[sessionId] else { return false }
                return hostArchived != wanted
            }
            recomputeArchivedSessionIds()
            if let termId = terminalSessionId,
               !sessions.contains(where: { $0.id.caseInsensitiveCompare(termId) == .orderedSame }) {
                terminalSessionId = nil
                clearTerminal()
            }

        case .sessionDetail(_, let sessionId, let preview, let tail, let diffSummary):
            guard sessionId == selectedSessionId else { return }
            self.sessionDetail = SessionDetailState(
                sessionId: sessionId,
                preview: preview,
                tail: stripAnsiEscapeCodes(tail),
                diffSummary: diffSummary
            )

        case .terminalFrame, .terminalHistory:
            break // read into rows before it gets here: `RemoteFrame`

        case .waitingInbox(_, let items):
            set(\.waitingInbox, items)

        case .remoteFileChunk(let payload):
            if let continuation = pendingFileReads.removeValue(forKey: payload.requestId) {
                continuation.resume(returning: payload)
            }

        case .sessionFiles(let payload):
            if let continuation = pendingFileLists.removeValue(forKey: payload.requestId) {
                continuation.resume(returning: payload)
            }

        case .commandResult(let requestId, let ok, let code, let message, let createdId):
            let isFile = pendingFileReads[requestId] != nil || pendingFileLists[requestId] != nil
            let failure = Self.refusalText(code: code, isFile: isFile) ?? message ?? code ?? String(localized: "コマンドが拒否されました。")
            let silent = silentRequestIds.remove(requestId) != nil
            if let continuation = pendingFileReads.removeValue(forKey: requestId) {
                if ok {
                    continuation.resume(throwing: RemoteActionError(code: "UNEXPECTED_OK", message: String(localized: "ファイルを読み込めませんでした。")))
                } else {
                    continuation.resume(throwing: RemoteActionError(code: code, message: failure))
                }
                return
            }
            if let continuation = pendingFileLists.removeValue(forKey: requestId) {
                if ok {
                    continuation.resume(throwing: RemoteActionError(code: "UNEXPECTED_OK", message: String(localized: "ファイル一覧を読み込めませんでした。")))
                } else {
                    continuation.resume(throwing: RemoteActionError(code: code, message: failure))
                }
                return
            }
            if pendingHistoryRequestId == requestId {
                pendingHistoryRequestId = nil
                isLoadingTerminalHistory = false
                if !ok {
                    terminalHasMoreHistory = false
                }
            }
            if let completion = pendingResults.removeValue(forKey: requestId) {
                completion(ok ? .success(createdId) : .failure(RemoteActionError(code: code, message: failure)))
            }
            if !silent {
                set(\.lastCommandError, ok ? nil : failure)
            }

        case .pong:
            break

        case .revoked(let reason):
            // The host says this when it quits or remote access is switched
            // off, too. Only a revoked device loses its pairing; for the rest
            // the relay closes the socket and the phone reconnects.
            guard RemoteDisconnect.eventEndsPairing(reason: reason) else { break }
            intentionalDisconnect = true
            closeCurrentSocket()
            keychain.clearPairedHost()
            pairedHost = nil
            e2eeSession = nil
            sessions = []
            projects = []
            groups = []
            accountUsage = []
            lastUsageUpdatedAt = nil
            isRefreshingUsage = false
            isRefreshingModels = false
            refreshModelsClearTask?.cancel()
            refreshModelsClearTask = nil
            waitingInbox = []
            clearTerminal()
            pendingArchiveOverrides = [:]
            archivedSessionIds = []
            phase = .revoked(reason)
        }
    }

    private func sendCommand(_ command: RemoteCommand) {
        guard let outbox, let session = e2eeSession else {
            lastCommandError = String(localized: "Mac に接続していません。")
            return
        }
        do {
            let envelope = try session.encryptJSON(command)
            let data = try JSONEncoder().encode(envelope)
            guard let text = String(data: data, encoding: .utf8) else { return }
            outbox.enqueue(text)
        } catch {
            lastCommandError = error.localizedDescription
        }
    }

    // MARK: - Watching the connection (change 404)

    private func startWatch(task: URLSessionWebSocketTask, host: PairedHostRecord) {
        watch = ConnectionWatch(openedAt: Date())
        watchTask?.cancel()
        watchTask = Task { [weak self] in
            while true {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard !Task.isCancelled, let self, self.wsTask === task else { return }
                switch self.watch?.check(at: Date()) {
                case .ask:
                    self.sendPing()
                case .lost:
                    // Not the socket's own close: a dead one may take minutes.
                    task.cancel(with: .goingAway, reason: nil)
                    self.handleSocketEnded(
                        host: self.pairedHost ?? host,
                        task: task,
                        reason: String(localized: "Mac からの応答がありません。")
                    )
                    return
                case .fine, nil:
                    break
                }
            }
        }
    }

    private func askMac() {
        guard watch?.ask(at: Date()) == .ask else { return }
        sendPing()
    }

    private func sendPing() {
        sendCommand(.ping(ts: UInt64(Date().timeIntervalSince1970)))
    }

    private func failPendingResults() {
        let pending = pendingResults
        pendingResults = [:]
        let fileReads = pendingFileReads
        pendingFileReads = [:]
        let fileLists = pendingFileLists
        pendingFileLists = [:]
        silentRequestIds.removeAll()
        isRefreshingUsage = false
        isRefreshingModels = false
        refreshModelsClearTask?.cancel()
        refreshModelsClearTask = nil
        pendingHistoryRequestId = nil
        isLoadingTerminalHistory = false
        for completion in pending.values {
            completion(.failure(RemoteActionError(code: "DISCONNECTED", message: String(localized: "接続が切れました。"))))
        }
        for continuation in fileReads.values {
            continuation.resume(throwing: RemoteActionError(code: "DISCONNECTED", message: String(localized: "接続が切れました。")))
        }
        for continuation in fileLists.values {
            continuation.resume(throwing: RemoteActionError(code: "DISCONNECTED", message: String(localized: "接続が切れました。")))
        }
    }

    /// The host words its refusals in English: the code picks the sentence.
    /// A file request shares some codes with a command, so it has its own.
    private static func refusalText(code: String?, isFile: Bool) -> String? {
        if isFile {
            switch code {
            case "NOT_FOUND": return String(localized: "ファイルが見つかりません。")
            case "FORBIDDEN_PATH": return String(localized: "このファイルは表示できません（作業フォルダの外にあるか、認証情報を含むファイルです）。")
            case "FILE_TOO_LARGE": return String(localized: "ファイルが大きすぎてプレビューできません。")
            case "INVALID_INPUT", "EXECUTION_FAILED": return String(localized: "ファイルを読み込めませんでした。")
            default: break
            }
        }
        switch code {
        case "PERMISSION_DENIED": return String(localized: "Mac 側の操作権限では、この操作はできません。")
        case "SESSION_NOT_FOUND": return String(localized: "セッションが見つかりません。")
        case "RATE_LIMITED": return String(localized: "操作が多すぎます。少し待ってからやり直してください。")
        case "INVALID_INPUT": return String(localized: "入力が空か、長すぎます。")
        case "UNSUPPORTED": return String(localized: "この操作には対応していません。")
        default: return nil
        }
    }

    private static func relayErrorText(code: String?) -> String {
        switch code {
        case "HOST_OFFLINE": return String(localized: "Mac がリレーに接続していません。")
        case "FRAME_TOO_LARGE": return String(localized: "送信したデータが大きすぎます。")
        default: return String(localized: "リレーでエラーが発生しました。")
        }
    }

    private func handleSocketEnded(
        host: PairedHostRecord,
        task: URLSessionWebSocketTask,
        reason: String?,
        error: Error? = nil
    ) {
        wsTask = nil
        watch = nil
        watchTask?.cancel()
        watchTask = nil
        outbox?.cancel()
        outbox = nil
        e2eeSession = nil
        failPendingResults()
        receiveLoopTask?.cancel()
        receiveLoopTask = nil

        guard !intentionalDisconnect else { return }

        // The relay closes with 4001 whenever the host drops a peer; only its
        // revocation reason means the pairing is gone.
        if RemoteDisconnect.closeEndsPairing(code: task.closeCode.rawValue, reason: task.closeReason) {
            keychain.clearPairedHost()
            pairedHost = nil
            phase = .revoked("revoked")
            return
        }

        guard let activeHost = pairedHost ?? (host.hostId != nil ? host : nil) else {
            phase = .error(reason ?? error?.localizedDescription ?? String(localized: "接続が切れました。"))
            return
        }

        Task {
            let stored = keychain.loadOwnerSession(for: activeHost.relayOrigin)
            if let status = try? await authClient.fetchStatus(
                relayOrigin: activeHost.relayOrigin,
                bearerToken: stored?.token
            ), status.authRequired && (!status.authenticated || status.locked == true) {
                keychain.clearOwnerSession(for: activeHost.relayOrigin)
                phase = .offline
                authChallenge = AuthChallenge(
                    relayOrigin: activeHost.relayOrigin,
                    locked: status.locked == true,
                    misconfigured: status.misconfigured == true,
                    pendingPairingUri: nil,
                    pendingDeviceName: activeHost.deviceName
                )
                return
            }
            scheduleReconnect(host: activeHost, reason: reason)
        }
    }

    private func scheduleReconnect(host: PairedHostRecord, reason: String?) {
        reconnectAttempt += 1
        let delaySec = min(15, reconnectAttempt <= 1 ? 2 : (reconnectAttempt == 2 ? 5 : 10))
        phase = .reconnecting(reconnectAttempt, reason)
        reconnectTask?.cancel()
        reconnectTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(delaySec) * 1_000_000_000)
            guard !Task.isCancelled, let self else { return }
            self.connectPairedHost(host: host)
        }
    }

    private func cancelReconnect() {
        reconnectTask?.cancel()
        reconnectTask = nil
    }

    private func closeCurrentSocket() {
        intentionalDisconnect = true
        failPendingResults()
        receiveLoopTask?.cancel()
        receiveLoopTask = nil
        wsTask?.cancel(with: .normalClosure, reason: nil)
        wsTask = nil
        watch = nil
        watchTask?.cancel()
        watchTask = nil
        outbox?.cancel()
        outbox = nil
        e2eeSession = nil
    }
}
