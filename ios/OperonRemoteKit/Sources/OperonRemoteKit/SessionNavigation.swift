import Foundation

/// Where the phone can be, as Operon's own column arranges it (change 358):
/// group → project → session.
public enum RemoteRoute: Hashable, Sendable {
    case group(String)
    case project(String)
    case session(String)
    case settings
}

/// Pure navigation rules for leaving a session screen when the session ends on
/// the Mac host (change 418).
public enum SessionNavigation {
    /// Returns `true` only after the session has already appeared in a host
    /// snapshot and then disappears while connected. Sessions that are merely
    /// archived, stopping, failed, or lost stay in the snapshot and remain open.
    public static func sessionEnded(
        sessionId: String,
        wasObservedInSnapshot: Bool,
        isOnline: Bool,
        sessions: [RemoteSessionEntry]
    ) -> Bool {
        guard wasObservedInSnapshot, isOnline else { return false }
        return !sessions.contains(where: { $0.id.caseInsensitiveCompare(sessionId) == .orderedSame })
    }

    /// Removes the ended session and anything pushed on top of it from `path`.
    /// If the user already navigated to another screen, `path` is left intact.
    public static func pathAfterLeavingSession(_ sessionId: String, from path: [RemoteRoute]) -> [RemoteRoute] {
        guard let index = path.lastIndex(of: .session(sessionId)) else { return path }
        return Array(path[..<index])
    }
}
