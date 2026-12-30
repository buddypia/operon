import Foundation

/// What a session's own menu offers under full control (change 434): the
/// rename and close of its Mac tab, and starting or ending the session.
public enum SessionAction: Hashable, Sendable {
    case rename
    case archive
    case unarchive
    case restart
    case stop

    /// Only what the Mac would carry out now, so that the menu stays short: a
    /// pinned tab does not close, and a session is either stopped or restarted.
    public static func available(for session: RemoteSessionEntry, archived: Bool) -> [SessionAction] {
        var actions: [SessionAction] = [.rename]
        if archived {
            actions.append(.unarchive)
        } else if !session.pinned {
            actions.append(.archive)
        }
        switch session.state.lowercased() {
        case "failed", "lost":
            actions.append(.restart)
        case "starting", "stopping", "checking", "queued", "ready", "blocked":
            break // No terminal of its own that could be stopped now.
        default:
            actions.append(.stop)
        }
        return actions
    }
}
